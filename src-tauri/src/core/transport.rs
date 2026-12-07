use std::time::Duration;

use reqwest::{Client, Proxy, Response, Url, redirect::Policy};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

use super::{
    error::{AppError, Result},
    profile::ProxyConfig,
};

const RESPONSE_LIMIT: usize = 8 * 1024 * 1024;

pub fn https_origin(raw: &str) -> Result<Url> {
    let invalid = || {
        AppError::new(
            "validation",
            "Use an HTTPS origin without a path, query or credentials.",
        )
    };
    let url = Url::parse(raw.trim()).map_err(|_| invalid())?;
    if url.scheme() != "https"
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid());
    }
    Ok(url)
}

pub fn endpoint(mut origin: Url, segments: &[&str]) -> Result<Url> {
    {
        let mut target = origin
            .path_segments_mut()
            .map_err(|_| AppError::internal())?;
        target.pop_if_empty();
        for segment in segments {
            if segment.is_empty()
                || matches!(*segment, "." | "..")
                || segment.chars().any(char::is_control)
            {
                return Err(AppError::new(
                    "validation",
                    "An identifier is empty or invalid.",
                ));
            }
            target.push(segment);
        }
    }
    Ok(origin)
}

pub fn client(config: &ProxyConfig) -> Result<Client> {
    let mut builder = Client::builder()
        .user_agent(concat!("CFDeck/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(24))
        .redirect(Policy::none());
    match config {
        ProxyConfig::System => {}
        ProxyConfig::Direct => builder = builder.no_proxy(),
        ProxyConfig::Custom {
            url,
            username,
            password,
        } => {
            let invalid = || {
                AppError::new(
                    "validation",
                    "Enter an HTTP or SOCKS5 proxy URL with an explicit port.",
                )
            };
            let parsed = Url::parse(url.trim()).map_err(|_| invalid())?;
            if !matches!(parsed.scheme(), "http" | "https" | "socks5" | "socks5h")
                || parsed.host().is_none()
                || parsed.port_or_known_default().is_none()
                || !matches!(parsed.path(), "/" | "")
                || !parsed.username().is_empty()
                || parsed.password().is_some()
                || parsed.query().is_some()
                || parsed.fragment().is_some()
            {
                return Err(invalid());
            }
            let mut proxy = Proxy::all(parsed).map_err(|_| invalid())?;
            if let Some(name) = username {
                proxy = proxy.basic_auth(name, password.as_deref().unwrap_or(""));
            } else if password.is_some() {
                return Err(invalid());
            }
            builder = builder.no_proxy().proxy(proxy);
        }
    }
    builder
        .build()
        .map_err(|_| AppError::new("transport", "The network client could not be initialized."))
}

pub(crate) fn network_error(error: reqwest::Error) -> AppError {
    if error.is_timeout() {
        AppError::new("timeout", "The provider did not respond in time.")
    } else {
        AppError::new("network", "Check the network, proxy and TLS settings.")
    }
}

pub fn checked(response: std::result::Result<Response, reqwest::Error>) -> Result<Response> {
    let response = response.map_err(network_error)?;
    if !response.status().is_success() {
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok());
        return Err(AppError::http(response.status().as_u16(), retry_after));
    }
    Ok(response)
}

pub async fn response_bytes(mut response: Response) -> Result<Vec<u8>> {
    let too_large = || {
        AppError::new(
            "response_size",
            "The provider response exceeded the size limit.",
        )
    };
    if response
        .content_length()
        .is_some_and(|length| length > RESPONSE_LIMIT as u64)
    {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(network_error)? {
        if bytes.len() + chunk.len() > RESPONSE_LIMIT {
            return Err(too_large());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

pub async fn json<T: DeserializeOwned>(request: reqwest::RequestBuilder) -> Result<T> {
    let bytes = response_bytes(checked(request.send().await)?).await?;
    serde_json::from_slice(&bytes)
        .map_err(|_| AppError::new("response", "The provider returned an unexpected response."))
}

#[derive(Deserialize)]
struct CloudflareEnvelope {
    success: bool,
    result: Option<Value>,
    result_info: Option<ResultInfo>,
}

#[derive(Deserialize)]
struct ResultInfo {
    total_pages: Option<u32>,
    cursor: Option<String>,
    cursors: Option<Cursors>,
}

#[derive(Deserialize)]
struct Cursors {
    after: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total_pages: Option<u32>,
}

impl CloudflareEnvelope {
    fn parse<T: DeserializeOwned>(&mut self) -> Result<T> {
        // Cloudflare 有时用 HTTP 200 返回 API 层失败；不把此响应当成功。
        if !self.success {
            return Err(AppError::new(
                "upstream",
                "Cloudflare returned an unsuccessful API result.",
            ));
        }
        serde_json::from_value(self.result.take().unwrap_or(Value::Null))
            .map_err(|_| AppError::new("response", "Cloudflare returned an unexpected result."))
    }

    fn into_page<T: DeserializeOwned>(mut self) -> Result<Page<T>> {
        Ok(Page {
            items: self.parse()?,
            total_pages: self.result_info.and_then(|info| info.total_pages),
        })
    }
}

pub async fn cloudflare<T: DeserializeOwned>(request: reqwest::RequestBuilder) -> Result<T> {
    json::<CloudflareEnvelope>(request).await?.parse()
}

pub async fn cloudflare_page<T: DeserializeOwned>(
    request: reqwest::RequestBuilder,
) -> Result<Page<T>> {
    json::<CloudflareEnvelope>(request).await?.into_page()
}

#[derive(Serialize)]
pub struct CursorPage<T> {
    pub items: Vec<T>,
    pub cursor: Option<String>,
}

pub async fn cloudflare_cursor<T: DeserializeOwned>(
    request: reqwest::RequestBuilder,
) -> Result<CursorPage<T>> {
    let (items, cursor) = cloudflare_cursor_result(request).await?;
    Ok(CursorPage { items, cursor })
}

pub async fn cloudflare_cursor_result<T: DeserializeOwned>(
    request: reqwest::RequestBuilder,
) -> Result<(T, Option<String>)> {
    let mut envelope: CloudflareEnvelope = json(request).await?;
    Ok((
        envelope.parse()?,
        envelope
            .result_info
            .and_then(|info| {
                info.cursor
                    .or_else(|| info.cursors.and_then(|cursors| cursors.after))
            })
            .filter(|item| !item.is_empty()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloudflare_envelope_distinguishes_api_failure_and_missing_pagination() {
        let mut failed: CloudflareEnvelope =
            serde_json::from_str(r#"{"success":false,"result":[]}"#).unwrap();
        assert_eq!(failed.parse::<Vec<Value>>().unwrap_err().kind, "upstream");

        let mut success: CloudflareEnvelope =
            serde_json::from_str(r#"{"success":true,"result":[],"result_info":{"total_pages":3}}"#)
                .unwrap();
        assert!(success.parse::<Vec<Value>>().unwrap().is_empty());
        assert_eq!(
            success.result_info.and_then(|info| info.total_pages),
            Some(3)
        );

        let mut unknown: CloudflareEnvelope =
            serde_json::from_str(r#"{"success":true,"result":[],"result_info":{"count":0}}"#)
                .unwrap();
        assert!(unknown.parse::<Vec<Value>>().unwrap().is_empty());
        assert_eq!(unknown.result_info.and_then(|info| info.total_pages), None);
    }

    #[test]
    fn cloudflare_page_deserializes_flat_email_rules_and_zero_trust_resources() {
        fn parse<T: DeserializeOwned + Serialize>(item: Value) -> Value {
            let provider = serde_json::json!({
                "success": true, "result": [item], "result_info": {"total_pages": 2}
            });
            let envelope: CloudflareEnvelope = serde_json::from_value(provider).unwrap();
            serde_json::to_value(envelope.into_page::<T>().unwrap()).unwrap()
        }
        use crate::providers::{email_routing, zero_trust};
        let rules = parse::<email_routing::Rule>(serde_json::json!({
            "id":"test-rule", "enabled":true, "actions":[{"type":"forward","value":["someone@example.test"]}],
            "matchers":[{"type":"literal","field":"to","value":"shop@example.test"}]
        }));
        assert_eq!(
            rules["items"][0]["matchers"][0]["value"],
            "shop@example.test"
        );
        let addresses = parse::<email_routing::Address>(
            serde_json::json!({"id":"test-address","email":"someone@example.test","verified":null}),
        );
        assert!(addresses["items"][0]["verified"].is_null());
        let tunnel = parse::<zero_trust::Tunnel>(
            serde_json::json!({"id":"test-tunnel","status":"healthy","name":"Tunnel","config_src":"local"}),
        );
        assert_eq!(tunnel["items"][0]["configSrc"], "local");
        assert_eq!(tunnel["totalPages"], 2);
        let apps = parse::<zero_trust::AccessApp>(
            serde_json::json!({"id":"test-app","self_hosted_domains":["dashboard.example.test"]}),
        );
        assert_eq!(
            apps["items"][0]["selfHostedDomains"][0],
            "dashboard.example.test"
        );
        let policies = parse::<zero_trust::Policy>(
            serde_json::json!({"name":"Team","decision":"allow","precedence":1,"include":[{"email":{"email":"worker@example.test"}}]}),
        );
        assert_eq!(policies["items"][0]["precedence"], 1);
        assert!(!policies.to_string().contains("worker@example.test"));
    }

    #[test]
    fn rejects_credentials_in_origin_and_segment_traversal() {
        let origin = https_origin("https://edge.example:8443").unwrap();
        assert!(https_origin("https://user:secret@edge.example").is_err());
        assert!(https_origin("http://edge.example").is_err());
        assert!(endpoint(origin.clone(), &["api", ".."]).is_err());
        assert_eq!(
            endpoint(origin, &["org", "a/b"]).unwrap().path(),
            "/org/a%2Fb"
        );
    }

    #[test]
    fn accepts_supported_proxy_urls_and_rejects_bare_secrets() {
        for url in ["http://localhost:8080", "socks5h://localhost:1080"] {
            assert!(
                client(&ProxyConfig::Custom {
                    url: url.into(),
                    username: None,
                    password: None
                })
                .is_ok()
            );
        }
        for url in [
            "ftp://localhost:8080",
            "http://user:secret@localhost:8080",
            "socks5://localhost",
        ] {
            assert!(
                client(&ProxyConfig::Custom {
                    url: url.into(),
                    username: None,
                    password: None
                })
                .is_err()
            );
        }
    }
}
