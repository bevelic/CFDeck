use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::{Method, Url};
use ring::digest::{SHA256, digest};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

use super::{
    cloudflare::{Cloudflare, validate_id},
    redirect_rules::{self, RuleChange},
};
use crate::core::{
    error::{AppError, Result},
    transport::{self, CursorPage},
};

#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct RedirectList {
    id: String,
    name: String,
    kind: String,
    description: Option<String>,
    num_items: u64,
    num_referencing_filters: u64,
}

#[derive(Deserialize, Serialize)]
pub struct RedirectItem {
    id: String,
    redirect: Redirect,
    comment: Option<String>,
    #[serde(skip_serializing)]
    modified_on: Option<String>,
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
pub struct Redirect {
    source_url: String,
    target_url: String,
    #[serde(default = "default_code")]
    status_code: u16,
    #[serde(default)]
    include_subdomains: bool,
    #[serde(default)]
    subpath_matching: bool,
    #[serde(default = "default_preserve_suffix")]
    preserve_path_suffix: bool,
    #[serde(default)]
    preserve_query_string: bool,
    #[serde(flatten, skip_serializing)]
    unknown: serde_json::Map<String, Value>,
}

fn default_code() -> u16 {
    301
}
fn default_preserve_suffix() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
pub struct Operation {
    status: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", tag = "operation")]
pub enum Change {
    CreateList {
        name: String,
        description: String,
    },
    Describe {
        list: String,
        expected: Option<String>,
        description: String,
    },
    DetachRule {
        list: String,
        id: String,
        revision: String,
    },
    Add {
        list: String,
        redirect: Redirect,
        comment: Option<String>,
    },
    Remove {
        list: String,
        item: String,
    },
    PreviewEdit {
        list: String,
        item: String,
        previous: Redirect,
        #[serde(rename = "previousComment")]
        previous_comment: Option<String>,
        redirect: Redirect,
        comment: Option<String>,
    },
    CommitEdit {
        list: String,
        item: String,
        revision: String,
        redirect: Redirect,
        comment: Option<String>,
    },
    AttachRule {
        list: String,
    },
    RuleAccess {
        list: String,
        id: String,
        revision: String,
        enabled: bool,
    },
    DeleteList {
        list: String,
        name: String,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase", tag = "state", content = "result")]
pub enum ChangeResult {
    Created(RedirectList),
    Deleted,
    Updated,
    RulesUpdated,
    Queued(String),
    EditPreview(EditPreview),
    EditQueued(EditQueued),
}

#[derive(Serialize)]
pub struct EditPreview {
    revision: String,
    count: usize,
}

#[derive(Serialize)]
pub struct EditQueued {
    operation: String,
    verification: EditVerification,
}

#[derive(Serialize, Deserialize)]
pub struct EditVerification {
    list: String,
    hash: String,
}

const MAX_EDIT_LIST: u64 = 500;
static EDIT_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub async fn lists(client: &Cloudflare<'_>) -> Result<Vec<RedirectList>> {
    let all: Vec<RedirectList> = transport::cloudflare(client.request(
        Method::GET,
        &["accounts", client.account_id(), "rules", "lists"],
    )?)
    .await?;
    Ok(all
        .into_iter()
        .filter(|list| list.kind == "redirect")
        .collect())
}

async fn redirect_list(client: &Cloudflare<'_>, id: &str) -> Result<RedirectList> {
    validate_id(id)?;
    let list: RedirectList = transport::cloudflare(client.request(
        Method::GET,
        &["accounts", client.account_id(), "rules", "lists", id],
    )?)
    .await?;
    if list.id != id || list.kind != "redirect" {
        return Err(AppError::new("validation", "Select a Bulk Redirect list."));
    }
    Ok(list)
}

pub async fn items(
    client: &Cloudflare<'_>,
    id: &str,
    cursor: Option<&str>,
) -> Result<CursorPage<RedirectItem>> {
    redirect_list(client, id).await?;
    items_page(client, id, cursor).await
}

async fn items_page(
    client: &Cloudflare<'_>,
    id: &str,
    cursor: Option<&str>,
) -> Result<CursorPage<RedirectItem>> {
    let mut request = client
        .request(
            Method::GET,
            &[
                "accounts",
                client.account_id(),
                "rules",
                "lists",
                id,
                "items",
            ],
        )?
        .query(&[("per_page", 50)]);
    if let Some(cursor) = cursor {
        if cursor.len() > 16384 || cursor.chars().any(char::is_control) {
            return Err(AppError::new(
                "validation",
                "The pagination cursor is invalid.",
            ));
        }
        request = request.query(&[("cursor", cursor)]);
    }
    transport::cloudflare_cursor(request).await
}

pub async fn operation(
    client: &Cloudflare<'_>,
    id: &str,
    verification: Option<EditVerification>,
) -> Result<Operation> {
    validate_operation(id)?;
    let outcome: Operation = transport::cloudflare(client.request(
        Method::GET,
        &[
            "accounts",
            client.account_id(),
            "rules",
            "lists",
            "bulk_operations",
            id,
        ],
    )?)
    .await?;
    if let Some(expected) = verification
        && outcome.status == "completed"
    {
        let actual = full_list(client, &expected.list).await?;
        if content_hash(payload_from_rows(&actual))? != expected.hash {
            return Err(unconfirmed_edit());
        }
    }
    Ok(outcome)
}

pub async fn change(client: &Cloudflare<'_>, action: Change) -> Result<ChangeResult> {
    client.require_write()?;
    let _guard = EDIT_LOCK
        .try_lock()
        .map_err(|_| AppError::new("busy", "Another redirect edit is in progress."))?;
    let base = &["accounts", client.account_id(), "rules", "lists"];
    let request = match action {
        Change::CreateList { name, description } => {
            if name.is_empty()
                || name.len() > 50
                || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                || description.len() > 500
            {
                return Err(AppError::new(
                    "validation",
                    "Use 1–50 letters, numbers or underscores for the list name.",
                ));
            }
            return transport::cloudflare(
                client
                    .request(Method::POST, base)?
                    .json(&json!({ "name": name, "description": description, "kind": "redirect" })),
            )
            .await
            .map(ChangeResult::Created);
        }
        Change::Describe {
            list,
            expected,
            description,
        } => {
            if description.len() > 500 || description.chars().any(char::is_control) {
                return Err(AppError::new(
                    "validation",
                    "Enter a list description of up to 500 bytes.",
                ));
            }
            let current = redirect_list(client, &list).await?;
            if current.description != expected {
                return Err(AppError::http(409, None));
            }
            let _: RedirectList = transport::cloudflare(
                client
                    .request(Method::PUT, &[base[0], base[1], base[2], base[3], &list])?
                    .json(&json!({"description":description})),
            )
            .await?;
            if redirect_list(client, &list)
                .await
                .is_ok_and(|item| item.description.as_deref().unwrap_or_default() == description)
            {
                return Ok(ChangeResult::Updated);
            }
            return Err(AppError::new(
                "unknown_outcome",
                "Cloudflare did not confirm the list change. Refresh before trying again.",
            ));
        }
        Change::DetachRule { list, id, revision } => {
            let current = redirect_list(client, &list).await?;
            redirect_rules::change(
                client,
                &list,
                &current.name,
                RuleChange::Detach { id, revision },
            )
            .await?;
            return Ok(ChangeResult::RulesUpdated);
        }
        Change::Add {
            list,
            redirect,
            comment,
        } => {
            redirect.validate()?;
            redirect_list(client, &list).await?;
            client
                .request(
                    Method::POST,
                    &[base[0], base[1], base[2], base[3], &list, "items"],
                )?
                .json(&json!([{ "redirect": redirect, "comment": comment.unwrap_or_default() }]))
        }
        Change::Remove { list, item } => {
            validate_id(&item)?;
            redirect_list(client, &list).await?;
            client
                .request(
                    Method::DELETE,
                    &[base[0], base[1], base[2], base[3], &list, "items"],
                )?
                .json(&json!({ "items": [{ "id": item }] }))
        }
        Change::PreviewEdit {
            list,
            item,
            previous,
            previous_comment,
            redirect,
            comment,
        } => {
            let rows = full_list(client, &list).await?;
            let existing = find_item(&rows, &item)?;
            if existing.redirect != previous
                || existing.comment.as_deref().unwrap_or_default()
                    != previous_comment.as_deref().unwrap_or_default()
            {
                return Err(conflict_edit());
            }
            let _ = replace_item(&rows, &item, &redirect, comment.as_deref())?;
            let revision = edit_revision(&rows, &list, &item, &redirect, comment.as_deref())?;
            return Ok(ChangeResult::EditPreview(EditPreview {
                revision,
                count: rows.len(),
            }));
        }
        Change::CommitEdit {
            list,
            item,
            revision,
            redirect,
            comment,
        } => {
            let rows = full_list(client, &list).await?;
            if edit_revision(&rows, &list, &item, &redirect, comment.as_deref())? != revision {
                return Err(conflict_edit());
            }
            let body = replace_item(&rows, &item, &redirect, comment.as_deref())?;
            let hash = content_hash(body.clone())?;
            let request = client
                .request(
                    Method::PUT,
                    &[base[0], base[1], base[2], base[3], &list, "items"],
                )?
                .json(&body);
            return match transport::cloudflare::<Queued>(request).await {
                Ok(queued) => {
                    validate_operation(&queued.operation_id)?;
                    Ok(ChangeResult::EditQueued(EditQueued {
                        operation: queued.operation_id,
                        verification: EditVerification { list, hash },
                    }))
                }
                Err(error)
                    if error
                        .status
                        .is_some_and(|status| (400..500).contains(&status) && status != 408) =>
                {
                    Err(error)
                }
                Err(_) => Err(unconfirmed_edit()),
            };
        }
        Change::AttachRule { list } => {
            let current = redirect_list(client, &list).await?;
            redirect_rules::change(client, &list, &current.name, RuleChange::Attach).await?;
            return Ok(ChangeResult::RulesUpdated);
        }
        Change::RuleAccess {
            list,
            id,
            revision,
            enabled,
        } => {
            let current = redirect_list(client, &list).await?;
            redirect_rules::change(
                client,
                &list,
                &current.name,
                RuleChange::Access {
                    id,
                    revision,
                    enabled,
                },
            )
            .await?;
            return Ok(ChangeResult::RulesUpdated);
        }
        Change::DeleteList { list, name } => {
            let current = redirect_list(client, &list).await?;
            if current.name != name
                || current.num_items != 0
                || current.num_referencing_filters != 0
            {
                return Err(AppError::new(
                    "validation",
                    "Only empty, unused redirect lists can be deleted here.",
                ));
            }
            let _: serde_json::Value = transport::cloudflare(
                client.request(Method::DELETE, &[base[0], base[1], base[2], base[3], &list])?,
            )
            .await?;
            return Ok(ChangeResult::Deleted);
        }
    };
    #[derive(Deserialize)]
    struct Queued {
        operation_id: String,
    }
    let outcome: Queued = transport::cloudflare(request).await?;
    validate_operation(&outcome.operation_id)?;
    // 排队后只读取状态，不重放可能已经提交的写操作。
    Ok(ChangeResult::Queued(outcome.operation_id))
}

fn conflict_edit() -> AppError {
    AppError::new(
        "conflict",
        "The redirect list changed. Refresh it and review the edit again.",
    )
}

fn unconfirmed_edit() -> AppError {
    AppError::new(
        "unknown_outcome",
        "Cloudflare did not confirm the replacement rows. Refresh the list before trying again.",
    )
}

async fn full_list(client: &Cloudflare<'_>, id: &str) -> Result<Vec<RedirectItem>> {
    let current = redirect_list(client, id).await?;
    if current.num_items > MAX_EDIT_LIST {
        return Err(AppError::new(
            "validation",
            "CFDeck edits redirect lists with up to 500 entries.",
        ));
    }
    let mut rows = Vec::new();
    let mut cursor = None;
    let mut seen = BTreeSet::new();
    for _ in 0..=MAX_EDIT_LIST.div_ceil(50) {
        let page = items_page(client, id, cursor.as_deref()).await?;
        rows.extend(page.items);
        if rows.len() as u64 > current.num_items {
            return Err(conflict_edit());
        }
        let Some(next) = page.cursor.filter(|s| !s.is_empty()) else {
            if rows.len() as u64 != current.num_items
                || rows
                    .iter()
                    .map(|row| row.id.as_str())
                    .collect::<BTreeSet<_>>()
                    .len()
                    != rows.len()
            {
                return Err(conflict_edit());
            }
            if rows.iter().any(|row| !row.redirect.unknown.is_empty()) {
                return Err(AppError::new(
                    "unsupported",
                    "The list uses redirect options that CFDeck cannot safely replace.",
                ));
            }
            return Ok(rows);
        };
        if !seen.insert(next.clone()) {
            return Err(conflict_edit());
        }
        cursor = Some(next);
    }
    Err(conflict_edit())
}

fn find_item<'a>(rows: &'a [RedirectItem], item: &str) -> Result<&'a RedirectItem> {
    validate_id(item)?;
    rows.iter()
        .find(|row| row.id == item)
        .ok_or_else(conflict_edit)
}

fn entry(redirect: &Redirect, comment: Option<&str>) -> Value {
    match comment.filter(|s| !s.is_empty()) {
        Some(comment) => json!({"redirect":redirect,"comment":comment}),
        None => json!({"redirect":redirect}),
    }
}

fn payload_from_rows(rows: &[RedirectItem]) -> Vec<Value> {
    rows.iter()
        .map(|row| entry(&row.redirect, row.comment.as_deref()))
        .collect()
}

fn replace_item(
    rows: &[RedirectItem],
    item: &str,
    redirect: &Redirect,
    comment: Option<&str>,
) -> Result<Vec<Value>> {
    let existing = find_item(rows, item)?;
    redirect.validate()?;
    if !redirect.unknown.is_empty()
        || comment.is_some_and(|s| s.len() > 500 || s.chars().any(char::is_control))
    {
        return Err(AppError::new(
            "validation",
            "Enter a redirect comment of up to 500 bytes.",
        ));
    }
    if rows
        .iter()
        .any(|row| row.id != item && row.redirect.source_url == redirect.source_url)
    {
        return Err(AppError::new(
            "conflict",
            "Another redirect already has that source URL.",
        ));
    }
    if entry(&existing.redirect, existing.comment.as_deref()) == entry(redirect, comment) {
        return Err(AppError::new(
            "validation",
            "Change at least one redirect field.",
        ));
    }
    // Cloudflare 只提供替换整表。保持原顺序及其它记录的字段，不把列表项 ID 当成可写字段。
    Ok(rows
        .iter()
        .map(|row| {
            if row.id == item {
                entry(redirect, comment)
            } else {
                entry(&row.redirect, row.comment.as_deref())
            }
        })
        .collect())
}

fn json_hash(value: &Value) -> Result<String> {
    let bytes = serde_json::to_vec(value)
        .map_err(|_| AppError::new("validation", "Could not compare the redirect list."))?;
    Ok(URL_SAFE_NO_PAD.encode(digest(&SHA256, &bytes).as_ref()))
}

fn edit_revision(
    rows: &[RedirectItem],
    list: &str,
    item: &str,
    redirect: &Redirect,
    comment: Option<&str>,
) -> Result<String> {
    let mut snapshot: Vec<_> = rows.iter().collect();
    snapshot.sort_unstable_by(|x, y| x.id.cmp(&y.id));
    let snapshot: Vec<_> = snapshot
        .iter()
        .map(|row| {
            json!([
                row.id,
                row.modified_on,
                entry(&row.redirect, row.comment.as_deref())
            ])
        })
        .collect();
    json_hash(&json!([list, item, snapshot, entry(redirect, comment)]))
}

fn content_hash(mut rows: Vec<Value>) -> Result<String> {
    rows.sort_by_cached_key(Value::to_string);
    json_hash(&json!(rows))
}

fn validate_operation(id: &str) -> Result<()> {
    if id.is_empty()
        || id.len() > 1024
        || matches!(id, "." | "..")
        || id.chars().any(char::is_control)
    {
        return Err(AppError::new(
            "validation",
            "An identifier is empty or invalid.",
        ));
    }
    Ok(())
}

impl Redirect {
    fn validate(&self) -> Result<()> {
        let parse = |value: &str, source: bool| -> Option<Url> {
            if value.len() > 4096
                || value.chars().any(|c| c.is_control() || c.is_whitespace())
                || value.contains('\\')
            {
                return None;
            }
            let url = if source && !value.contains("://") {
                Url::parse(&format!("https://{value}")).ok()?
            } else {
                Url::parse(value).ok()?
            };
            (matches!(url.scheme(), "http" | "https")
                && url.host().is_some()
                && url.username().is_empty()
                && url.password().is_none()
                && (!source || (url.query().is_none() && url.fragment().is_none())))
            .then_some(url)
        };
        if !matches!(self.status_code, 301 | 302 | 307 | 308)
            || parse(&self.source_url, true).is_none()
            || parse(&self.target_url, false).is_none()
        {
            return Err(AppError::new(
                "validation",
                "Enter a source host and path and an absolute HTTP or HTTPS destination.",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_edit_keeps_other_rows_and_invalidates_review_on_concurrent_changes() {
        let item_id = "a".repeat(32);
        let mut rows:Vec<RedirectItem>=serde_json::from_value(json!([
            {"id":item_id,"redirect":{"source_url":"old.example/one","target_url":"https://new.example/one"}},
            {"id":"b".repeat(32),"redirect":{"source_url":"old.example/two","target_url":"https://new.example/two","preserve_query_string":true},"comment":"keep me"}
        ])).unwrap();
        let mut next = rows[0].redirect.clone();
        next.target_url = "https://update.example/one".into();
        let revision = edit_revision(&rows, "list", &item_id, &next, Some("updated")).unwrap();
        let replaced = replace_item(&rows, &item_id, &next, Some("updated")).unwrap();
        assert_eq!(replaced[0]["redirect"]["target_url"], next.target_url);
        assert_eq!(replaced[1], entry(&rows[1].redirect, Some("keep me")));
        assert!(replaced[0].get("id").is_none());
        let mut reordered = replaced.clone();
        reordered.reverse();
        assert_eq!(
            content_hash(replaced).unwrap(),
            content_hash(reordered).unwrap()
        );
        rows[1].comment = Some("changed while reviewing".into());
        assert_ne!(
            revision,
            edit_revision(&rows, "list", &item_id, &next, Some("updated")).unwrap()
        );
        next.source_url = rows[1].redirect.source_url.clone();
        assert!(replace_item(&rows, &item_id, &next, None).is_err());
    }

    #[test]
    fn validates_bulk_redirects_and_keeps_provider_flags() {
        let mut item: Redirect = serde_json::from_str(r#"{"source_url":"old.example/path","target_url":"https://new.example/path","status_code":308,"preserve_query_string":true}"#).unwrap();
        assert!(item.validate().is_ok());
        assert!(item.preserve_query_string);
        item.source_url = "old.example/path?unexpected=value".into();
        assert!(item.validate().is_err());
        item.source_url = "old.example/path".into();
        item.target_url = "https://user:password@new.example".into();
        assert!(item.validate().is_err());
    }
}
