use reqwest::{Method, Url};
use serde::{Deserialize, Serialize};
use serde_json::json;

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
}

#[derive(Deserialize, Serialize)]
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
}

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

pub async fn operation(client: &Cloudflare<'_>, id: &str) -> Result<Operation> {
    validate_operation(id)?;
    transport::cloudflare(client.request(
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
    .await
}

pub async fn change(client: &Cloudflare<'_>, action: Change) -> Result<ChangeResult> {
    client.require_write()?;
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
