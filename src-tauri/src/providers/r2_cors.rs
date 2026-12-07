use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::{Method, Url, header::HeaderName};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;

use super::{
    cloudflare::Cloudflare,
    r2_buckets::{MUTATION, bucket, request, written},
};
use crate::core::{
    error::{AppError, Result},
    transport,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    rules: Vec<Value>,
    fingerprint: String,
    #[serde(skip)]
    created: String,
}

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "camelCase")]
pub enum Change {
    Replace { fingerprint: String, policy: String },
    Clear { fingerprint: String },
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct CorsPolicy {
    #[serde(default)]
    rules: Vec<Rule>,
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Rule {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    allowed: Allowed,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    expose_headers: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_age_seconds: Option<u32>,
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Allowed {
    origins: Vec<String>,
    methods: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    headers: Vec<String>,
}

fn valid_origin(value: &str) -> bool {
    if value == "*" {
        return true;
    }
    let Some((scheme, authority)) = value.split_once("://") else {
        return false;
    };
    if value.len() > 512
        || !matches!(scheme, "http" | "https")
        || authority.is_empty()
        || authority.contains(['/', '?', '#', '\\', '@', '%'])
        || authority.matches('*').count() > 1
        || authority
            .bytes()
            .any(|c| c.is_ascii_whitespace() || c.is_ascii_control())
    {
        return false;
    }
    let probe = value.replace('*', "cfdeck-wildcard");
    Url::parse(&probe).is_ok_and(|url| {
        url.host_str().is_some() && url.username().is_empty() && url.password().is_none()
    })
}

fn invalid() -> AppError {
    AppError::new(
        "validation",
        "Check the CORS JSON, allowed origin patterns, methods, headers and max age.",
    )
}

fn unknown() -> AppError {
    AppError::new(
        "unknown_outcome",
        "Cloudflare did not confirm the CORS change. Refresh before trying again.",
    )
}

fn policy(text: &str) -> Result<CorsPolicy> {
    if text.len() > 64 * 1024 {
        return Err(invalid());
    }
    let rules: CorsPolicy = serde_json::from_str(text).map_err(|_| invalid())?;
    if rules.rules.is_empty() || rules.rules.len() > 100 {
        return Err(invalid());
    }
    let mut ids = HashSet::new();
    for rule in &rules.rules {
        if rule.id.as_ref().is_some_and(|id| {
            id.is_empty() || id.len() > 255 || id.chars().any(char::is_control) || !ids.insert(id)
        }) || rule.allowed.origins.is_empty()
            || rule.allowed.origins.len() > 100
            || !rule.allowed.origins.iter().all(|value| valid_origin(value))
            || rule.allowed.methods.is_empty()
            || rule.allowed.methods.len() > 5
            || !rule
                .allowed
                .methods
                .iter()
                .all(|method| matches!(method.as_str(), "GET" | "PUT" | "POST" | "DELETE" | "HEAD"))
            || rule.max_age_seconds.is_some_and(|value| value > 86_400)
            || rule.allowed.headers.len() > 100
            || rule.expose_headers.len() > 100
            || !rule
                .allowed
                .headers
                .iter()
                .chain(&rule.expose_headers)
                .all(|name| name.len() <= 255 && HeaderName::from_bytes(name.as_bytes()).is_ok())
        {
            return Err(invalid());
        }
    }
    Ok(rules)
}

async fn rules(client: &Cloudflare<'_>, name: &str) -> Result<Vec<Value>> {
    // 只有已经确认存在的桶才调用此函数。无策略时兼容空结果和 404。
    let result: Result<Value> =
        transport::cloudflare(request(client, Method::GET, Some(name), Some("cors"))?).await;
    match result {
        Ok(raw) if raw.is_null() => Ok(Vec::new()),
        Ok(raw) if raw.is_object() => match raw.get("rules") {
            Some(Value::Array(rules)) => Ok(rules.clone()),
            None if raw.as_object().is_some_and(serde_json::Map::is_empty) => Ok(Vec::new()),
            _ => Err(AppError::new(
                "response",
                "Cloudflare returned an unexpected CORS policy.",
            )),
        },
        Err(e) if e.status == Some(404) => Ok(Vec::new()),
        Err(e) => Err(e),
        _ => Err(AppError::new(
            "response",
            "Cloudflare returned an unexpected CORS policy.",
        )),
    }
}

pub async fn review(client: &Cloudflare<'_>, name: &str) -> Result<Review> {
    let current = bucket(client, name).await?;
    let Some(created) = current.creation_date else {
        return Err(AppError::new(
            "response",
            "Could not verify the creation time of this R2 bucket.",
        ));
    };
    let rules = rules(client, name).await?;
    let snapshot = serde_json::to_vec(&json!([client.account_id(), name, created, &rules]))
        .map_err(|_| AppError::internal())?;
    let fingerprint =
        URL_SAFE_NO_PAD.encode(ring::digest::digest(&ring::digest::SHA256, &snapshot));
    Ok(Review {
        rules,
        fingerprint,
        created,
    })
}

pub async fn change(client: &Cloudflare<'_>, name: &str, change: Change) -> Result<()> {
    client.require_write()?;
    let _guard = MUTATION.lock().await;
    let (expected, next) = match change {
        Change::Replace {
            fingerprint,
            policy: text,
        } => (fingerprint, Some(policy(&text)?)),
        Change::Clear { fingerprint } => (fingerprint, None),
    };
    let current = review(client, name).await?;
    if current.fingerprint != expected {
        return Err(AppError::new(
            "conflict",
            "The CORS policy changed. Refresh before trying again.",
        ));
    }
    let req = match &next {
        Some(next) => request(client, Method::PUT, Some(name), Some("cors"))?.json(next),
        None if !current.rules.is_empty() => {
            request(client, Method::DELETE, Some(name), Some("cors"))?
        }
        None => return Err(invalid()),
    };
    written(transport::cloudflare::<Value>(req).await, next.is_none())?;
    let actual = review(client, name).await.map_err(|_| unknown())?;
    if actual.created != current.created {
        return Err(unknown());
    }
    if let Some(next) = next {
        // 限制比较范围为可写字段，规则顺序有意义；只在服务端回读符合时显示成功。
        let mut actual: CorsPolicy =
            serde_json::from_value(json!({"rules":actual.rules})).map_err(|_| unknown())?;
        for (observed, requested) in actual.rules.iter_mut().zip(&next.rules) {
            if requested.id.is_none() {
                observed.id = None;
            }
        }
        if actual == next {
            return Ok(());
        }
    } else if actual.rules.is_empty() {
        return Ok(());
    }
    Err(unknown())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cors_accepts_documented_patterns_and_rejects_incomplete_rule_documents() {
        for allowed in [
            "*",
            "https://*.example.com",
            "http://localhost:5173",
            "https://domain.test",
            "http://[::1]:5173",
        ] {
            assert!(valid_origin(allowed), "{allowed}");
        }
        for invalid in [
            "https://example.test/",
            "http://localhost:*",
            "https://*.*.example.test",
            "https://me@example.test",
            "file:///tmp",
            "http://example.test/path",
            "http://example.test?",
        ] {
            assert!(!valid_origin(invalid), "{invalid}");
        }
        let make = |method: &str| {
            json!({"rules":[{"allowed":{"methods":[method],"origins":["http://localhost:5173"]},"maxAgeSeconds":60}]}).to_string()
        };
        assert!(policy(&make("GET")).is_ok());
        assert!(policy(&make("OPTIONS")).is_err());
        assert!(policy(r#"{"rules":[]}"#).is_err());
        assert!(
            policy(r#"{"rules":[{"allowed":{"methods":["GET"],"domain":"example.com"}}]}"#)
                .is_err()
        );
    }
}
