use reqwest::{Method, RequestBuilder};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{cloudflare::Cloudflare, r2::validate_bucket};
use crate::core::{
    error::{AppError, Result},
    transport::{self, CursorPage},
};

#[derive(Deserialize, Serialize, Clone, PartialEq, Eq, Debug)]
pub enum StorageClass {
    Standard,
    InfrequentAccess,
}

impl StorageClass {
    fn header(&self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::InfrequentAccess => "InfrequentAccess",
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Bucket {
    name: String,
    pub(super) creation_date: Option<String>,
    location: Option<String>,
    jurisdiction: Option<String>,
    storage_class: Option<StorageClass>,
}

#[derive(Deserialize)]
struct Buckets {
    buckets: Vec<Bucket>,
}

#[derive(Deserialize)]
#[serde(
    tag = "operation",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BucketChange {
    Create {
        name: String,
        storage_class: StorageClass,
    },
    SetClass {
        name: String,
        created_at: String,
        previous: StorageClass,
        storage_class: StorageClass,
    },
    Remove {
        name: String,
        created_at: String,
        confirmed_name: String,
    },
}

pub(super) fn request(
    client: &Cloudflare<'_>,
    method: Method,
    bucket: Option<&str>,
    tail: Option<&str>,
) -> Result<RequestBuilder> {
    let mut point = vec!["accounts", client.account_id(), "r2", "buckets"];
    if let Some(bucket) = bucket {
        validate_bucket(bucket)?;
        point.push(bucket);
    }
    point.extend(tail);
    Ok(client
        .request(method, &point)?
        .header("cf-r2-jurisdiction", "default"))
}

fn is_default(item: &Bucket) -> bool {
    item.jurisdiction
        .as_deref()
        .is_none_or(|value| value == "default")
}

fn stale() -> AppError {
    AppError::new(
        "conflict",
        "The R2 bucket changed. Refresh the bucket list before trying again.",
    )
}

fn unknown() -> AppError {
    AppError::new(
        "unknown_outcome",
        "Cloudflare did not confirm the R2 bucket change. Refresh before trying again.",
    )
}

pub(super) async fn bucket(client: &Cloudflare<'_>, name: &str) -> Result<Bucket> {
    let item: Bucket =
        transport::cloudflare(request(client, Method::GET, Some(name), None)?).await?;
    if item.name != name || !is_default(&item) {
        return Err(stale());
    }
    Ok(item)
}

pub async fn list(
    client: &Cloudflare<'_>,
    cursor: Option<&str>,
    filter: Option<&str>,
) -> Result<CursorPage<Bucket>> {
    let mut query = request(client, Method::GET, None, None)?.query(&[
        ("per_page", "25"),
        ("order", "name"),
        ("direction", "asc"),
    ]);
    if let Some(cursor) = cursor {
        if cursor.len() > 2048 || cursor.chars().any(char::is_control) {
            return Err(AppError::new(
                "validation",
                "The pagination cursor is invalid.",
            ));
        }
        query = query.query(&[("cursor", cursor)]);
    }
    if let Some(filter) = filter.map(str::trim).filter(|value| !value.is_empty()) {
        if filter.len() > 63
            || !filter
                .bytes()
                .all(|v| v.is_ascii_lowercase() || v.is_ascii_digit() || v == b'-')
        {
            return Err(AppError::new("validation", "Enter a valid R2 bucket name."));
        }
        query = query.query(&[("name_contains", filter)]);
    }
    let (wrapper, next): (Buckets, Option<String>) =
        transport::cloudflare_cursor_result(query).await?;
    if wrapper.buckets.iter().any(|row| !is_default(row)) {
        return Err(AppError::new(
            "response",
            "Cloudflare returned buckets from a different jurisdiction.",
        ));
    }
    Ok(CursorPage {
        items: wrapper.buckets,
        cursor: next.filter(|next| Some(next.as_str()) != cursor),
    })
}

pub(super) fn written(result: Result<Value>, missing: bool) -> Result<()> {
    match result {
        Err(e)
            if e.status
                .is_some_and(|v| (400..500).contains(&v) && (!missing || v != 404)) =>
        {
            Err(e)
        }
        _ => Ok(()),
    }
}

pub(super) static MUTATION: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub async fn change(client: &Cloudflare<'_>, change: BucketChange) -> Result<()> {
    client.require_write()?;
    let _guard = MUTATION.lock().await;
    match change {
        BucketChange::Create {
            name,
            storage_class,
        } => {
            match bucket(client, &name).await {
                Ok(_) => return Err(stale()),
                Err(e) if e.status == Some(404) => (),
                Err(e) => return Err(e),
            }
            let result = transport::cloudflare(
                request(client, Method::POST, None, None)?
                    .json(&json!({"name":name,"storageClass":storage_class})),
            )
            .await;
            // 创建结果不明确时不能把并发创建归功于当前请求，因此不发送第二次 POST。
            let accepted: Bucket = result.map_err(|e: AppError| {
                if e.status.is_some_and(|v| (400..500).contains(&v)) {
                    e
                } else {
                    unknown()
                }
            })?;
            if accepted.name != name || !is_default(&accepted) {
                return Err(unknown());
            }
            if bucket(client, &name)
                .await
                .is_ok_and(|row| row.storage_class == Some(storage_class))
            {
                Ok(())
            } else {
                Err(unknown())
            }
        }
        BucketChange::SetClass {
            name,
            created_at,
            previous,
            storage_class,
        } => {
            let current = bucket(client, &name).await?;
            if current.creation_date.as_deref() != Some(created_at.as_str())
                || current.storage_class != Some(previous.clone())
                || previous == storage_class
            {
                return Err(stale());
            }
            written(
                transport::cloudflare(
                    request(client, Method::PATCH, Some(&name), None)?
                        .header("cf-r2-storage-class", storage_class.header()),
                )
                .await,
                false,
            )?;
            if bucket(client, &name).await.is_ok_and(|row| {
                row.creation_date.as_deref() == Some(created_at.as_str())
                    && row.storage_class == Some(storage_class)
            }) {
                Ok(())
            } else {
                Err(unknown())
            }
        }
        BucketChange::Remove {
            name,
            created_at,
            confirmed_name,
        } => {
            if confirmed_name.trim() != name
                || bucket(client, &name).await?.creation_date.as_deref()
                    != Some(created_at.as_str())
            {
                return Err(stale());
            }
            let objects: CursorPage<Value> = transport::cloudflare_cursor(
                request(client, Method::GET, Some(&name), Some("objects"))?
                    .query(&[("per_page", "1")]),
            )
            .await?;
            if !objects.items.is_empty() || objects.cursor.is_some() {
                return Err(AppError::new(
                    "conflict",
                    "The R2 bucket contains objects. Remove them separately before deleting the bucket.",
                ));
            }
            // 只请求删桶，从不清空对象；Cloudflare 负责拒绝在预检之后出现对象的桶。
            written(
                transport::cloudflare(request(client, Method::DELETE, Some(&name), None)?).await,
                true,
            )?;
            if bucket(client, &name)
                .await
                .is_err_and(|e| e.status == Some(404))
            {
                Ok(())
            } else {
                Err(unknown())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonempty_bucket_never_reaches_delete() {
        use crate::core::profile::Credential;
        use tokio::{
            io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
            net::TcpListener,
            time::timeout,
        };

        tauri::async_runtime::block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let origin = format!("http://{}/", listener.local_addr().unwrap())
                .parse()
                .unwrap();
            let server = async {
                for (target, result) in [
                    (
                        "images",
                        json!({"name":"images","creation_date":"fixture","jurisdiction":"default","storage_class":"Standard"}),
                    ),
                    (
                        "images/objects?per_page=1",
                        json!([{"key":"do-not-delete"}]),
                    ),
                ] {
                    let (stream, _) = listener.accept().await.unwrap();
                    let mut reader = BufReader::new(stream);
                    let mut line = String::new();
                    reader.read_line(&mut line).await.unwrap();
                    assert_eq!(
                        line.trim_end(),
                        format!("GET /client/v4/accounts/fixture/r2/buckets/{target} HTTP/1.1")
                    );
                    let mut has_default = false;
                    loop {
                        line.clear();
                        if reader.read_line(&mut line).await.unwrap() == 0 || line == "\r\n" {
                            break;
                        }
                        has_default |= line
                            .trim_end()
                            .eq_ignore_ascii_case("cf-r2-jurisdiction: default");
                    }
                    assert!(has_default);
                    let body = json!({"success":true,"result":result}).to_string();
                    reader.get_mut().write_all(format!("HTTP/1.1 200 fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
                }
            };
            let check = async {
                let credentials = Credential {
                    secret: "fixture".to_owned(),
                    resource: "fixture".into(),
                    origin: None,
                    key_id: None,
                    bucket: None,
                    allow_writes: true,
                };
                let client = Cloudflare::fixture(origin, &credentials);
                let error = change(
                    &client,
                    BucketChange::Remove {
                        name: "images".into(),
                        created_at: "fixture".into(),
                        confirmed_name: "images".into(),
                    },
                )
                .await
                .unwrap_err();
                assert_eq!(
                    error.message,
                    "The R2 bucket contains objects. Remove them separately before deleting the bucket."
                );
            };
            timeout(
                std::time::Duration::from_secs(8),
                futures_util::future::join(server, check),
            )
            .await
            .unwrap();
        });
    }
}
