use futures_util::future::join5;
use reqwest::Method;
use serde::{Deserialize, Serialize};

use super::cloudflare::{Cloudflare, paginate};
use crate::core::{
    error::{AppError, Result},
    transport::{self, CursorPage, Page},
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase", tag = "state", content = "result")]
pub enum Observation<T> {
    Available(T),
    Unavailable(AppError),
}

impl<T> From<Result<T>> for Observation<T> {
    fn from(result: Result<T>) -> Self {
        match result {
            Ok(value) => Self::Available(value),
            Err(error) => Self::Unavailable(error),
        }
    }
}

#[derive(Deserialize, Serialize)]
pub struct Universal {
    enabled: Option<bool>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct ZoneSetting {
    id: String,
    value: String,
    editable: Option<bool>,
    modified_on: Option<String>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EncryptionMode {
    Off,
    Flexible,
    Full,
    Strict,
}

impl EncryptionMode {
    fn value(&self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Flexible => "flexible",
            Self::Full => "full",
            Self::Strict => "strict",
        }
    }
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AutomationMode {
    Auto,
    Custom,
}

impl AutomationMode {
    fn value(&self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Custom => "custom",
        }
    }
}

#[derive(Deserialize)]
#[serde(
    tag = "operation",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SslChange {
    Encryption {
        expected: String,
        modified_on: Option<String>,
        value: EncryptionMode,
    },
    Automation {
        expected: AutomationMode,
        modified_on: Option<String>,
        value: AutomationMode,
    },
    Universal {
        expected: bool,
        enabled: bool,
        replacement_checked: bool,
    },
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct CertificatePack {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    status: String,
    hosts: Vec<String>,
    certificate_authority: Option<String>,
    certificates: Option<Vec<EdgeCertificate>>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct EdgeCertificate {
    expires_on: Option<String>,
    status: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct OriginCertificate {
    id: Option<String>,
    hostnames: Option<Vec<String>>,
    expires_on: Option<String>,
    request_type: Option<String>,
}

#[derive(Serialize)]
pub struct Ssl {
    universal: Observation<Universal>,
    mode: Observation<ZoneSetting>,
    automation: Observation<ZoneSetting>,
    edge: Observation<Page<CertificatePack>>,
    origin: Observation<Page<OriginCertificate>>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Registration {
    domain_name: String,
    expires_at: Option<String>,
    auto_renew: Option<bool>,
    created_at: Option<String>,
    locked: Option<bool>,
    privacy_mode: Option<String>,
    status: Option<String>,
}

pub async fn ssl(
    client: &Cloudflare<'_>,
    zone: &str,
    edge_page: u32,
    origin_page: u32,
) -> Result<Ssl> {
    client.owned_zone(zone).await?;
    let edge = paginate(
        client.request(Method::GET, &["zones", zone, "ssl", "certificate_packs"])?,
        edge_page,
    )?;
    let origin = paginate(
        client
            .request(Method::GET, &["certificates"])?
            .query(&[("zone_id", zone)]),
        origin_page,
    )?;
    // 各状态独立返回。无权查看不可解释成“已停用”或“没有证书”。
    let (universal, mode, automation, edge, origin) = join5(
        universal_ssl(client, zone),
        setting(client, zone, "ssl"),
        setting(client, zone, "ssl_automatic_mode"),
        transport::cloudflare_page(edge),
        transport::cloudflare_page(origin),
    )
    .await;
    Ok(Ssl {
        universal: universal.into(),
        mode: mode.into(),
        automation: automation.into(),
        edge: edge.into(),
        origin: origin.into(),
    })
}

async fn universal_ssl(client: &Cloudflare<'_>, zone: &str) -> Result<Universal> {
    transport::cloudflare(client.request(
        Method::GET,
        &["zones", zone, "ssl", "universal", "settings"],
    )?)
    .await
}

async fn setting(client: &Cloudflare<'_>, zone: &str, id: &'static str) -> Result<ZoneSetting> {
    let value: ZoneSetting =
        transport::cloudflare(client.request(Method::GET, &["zones", zone, "settings", id])?)
            .await?;
    if value.id != id {
        return Err(AppError::new(
            "response",
            "Cloudflare returned a different SSL setting.",
        ));
    }
    Ok(value)
}

fn stale() -> AppError {
    AppError::new(
        "conflict",
        "The SSL setting changed since you opened it. Refresh and review it again.",
    )
}

fn unknown() -> AppError {
    AppError::new(
        "unknown_outcome",
        "Could not verify the SSL change. Refresh before trying again.",
    )
}

fn editable(
    current: &ZoneSetting,
    expected: &str,
    revision: Option<&str>,
    next: &str,
) -> Result<()> {
    if current.value != expected || current.modified_on.as_deref() != revision || expected == next {
        return Err(stale());
    }
    if current.editable != Some(true) {
        return Err(AppError::new(
            "permission",
            "Cloudflare reports that this SSL setting cannot be changed in the current zone.",
        ));
    }
    Ok(())
}

fn after_patch<T>(result: Result<T>) -> Result<()> {
    // 确定拒绝可直接报错；连接中断或服务端错误时只回读，不能再发 PATCH。
    match result {
        Err(error)
            if error
                .status
                .is_some_and(|status| (400..500).contains(&status)) =>
        {
            Err(error)
        }
        _ => Ok(()),
    }
}

pub async fn ssl_change(
    client: &Cloudflare<'_>,
    zone: &str,
    confirmed_name: &str,
    change: SslChange,
) -> Result<()> {
    static WRITES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    client.require_write()?;
    let _write = WRITES.lock().await;
    if !client
        .owned_zone(zone)
        .await?
        .name
        .eq_ignore_ascii_case(confirmed_name.trim())
    {
        return Err(AppError::new(
            "validation",
            "Enter the selected zone name to confirm this SSL change.",
        ));
    }
    let (id, next) = match change {
        SslChange::Encryption {
            expected,
            modified_on,
            value,
        } => {
            let auto = setting(client, zone, "ssl_automatic_mode").await?;
            if auto.value != "custom" {
                return Err(AppError::new(
                    "conflict",
                    "Switch to Custom SSL/TLS before changing the encryption mode.",
                ));
            }
            let current = setting(client, zone, "ssl").await?;
            editable(&current, &expected, modified_on.as_deref(), value.value())?;
            ("ssl", value.value())
        }
        SslChange::Automation {
            expected,
            modified_on,
            value,
        } => {
            let current = setting(client, zone, "ssl_automatic_mode").await?;
            editable(
                &current,
                expected.value(),
                modified_on.as_deref(),
                value.value(),
            )?;
            ("ssl_automatic_mode", value.value())
        }
        SslChange::Universal {
            expected,
            enabled,
            replacement_checked,
        } => {
            let current = universal_ssl(client, zone).await?;
            if current.enabled != Some(expected) || expected == enabled {
                return Err(stale());
            }
            if !enabled && !replacement_checked {
                return Err(AppError::new(
                    "validation",
                    "Confirm an active replacement certificate before disabling Universal SSL.",
                ));
            }
            let request = client
                .request(
                    Method::PATCH,
                    &["zones", zone, "ssl", "universal", "settings"],
                )?
                .json(&serde_json::json!({ "enabled": enabled }));
            after_patch(transport::cloudflare::<Universal>(request).await)?;
            if universal_ssl(client, zone)
                .await
                .map_err(|_| unknown())?
                .enabled
                == Some(enabled)
            {
                return Ok(());
            }
            return Err(unknown());
        }
    };
    let request = client
        .request(Method::PATCH, &["zones", zone, "settings", id])?
        .json(&serde_json::json!({ "value": next }));
    after_patch(transport::cloudflare::<ZoneSetting>(request).await)?;
    if setting(client, zone, id)
        .await
        .map_err(|_| unknown())?
        .value
        != next
    {
        return Err(unknown());
    }
    Ok(())
}

pub async fn registration(client: &Cloudflare<'_>, domain: &str) -> Result<Registration> {
    if !super::resend::valid_domain(domain) {
        return Err(AppError::new(
            "validation",
            "Enter a valid hostname without a scheme, port or path.",
        ));
    }
    let result: Registration = transport::cloudflare(client.request(
        Method::GET,
        &[
            "accounts",
            client.account_id(),
            "registrar",
            "registrations",
            domain,
        ],
    )?)
    .await?;
    if !result.domain_name.eq_ignore_ascii_case(domain) {
        return Err(AppError::new(
            "response",
            "Cloudflare did not confirm the selected registration.",
        ));
    }
    Ok(result)
}

pub async fn registrations(
    client: &Cloudflare<'_>,
    cursor: Option<&str>,
) -> Result<CursorPage<Registration>> {
    let mut request = client
        .request(
            Method::GET,
            &[
                "accounts",
                client.account_id(),
                "registrar",
                "registrations",
            ],
        )?
        .query(&[
            ("sort_by", "registry_expires_at"),
            ("direction", "asc"),
            ("per_page", "50"),
        ]);
    if let Some(cursor) = cursor {
        if cursor.len() > 256 || cursor.chars().any(char::is_control) {
            return Err(AppError::new(
                "validation",
                "The pagination cursor is invalid.",
            ));
        }
        request = request.query(&[("cursor", cursor)]);
    }
    transport::cloudflare_cursor(request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn universal_ssl_disables_only_once_and_verifies_a_lost_response() {
        use crate::core::profile::Credential;
        use std::time::Duration;
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
        use tokio::net::TcpListener;

        const ZONE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        tauri::async_runtime::block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let origin = format!("http://{}/", listener.local_addr().unwrap())
                .parse()
                .unwrap();
            let server = async {
                let mut enabled = true;
                let mut writes = 0;
                for _ in 0..6 {
                    let (socket, _) = listener.accept().await.unwrap();
                    let mut reader = BufReader::new(socket);
                    let mut request = String::new();
                    reader.read_line(&mut request).await.unwrap();
                    let mut size = 0usize;
                    loop {
                        let mut header = String::new();
                        if reader.read_line(&mut header).await.unwrap() == 0 || header == "\r\n" {
                            break;
                        }
                        if let Some((name, value)) = header.split_once(':')
                            && name.eq_ignore_ascii_case("content-length")
                        {
                            size = value.trim().parse().unwrap();
                        }
                    }
                    let (status, result) = if request
                        .starts_with(&format!("GET /client/v4/zones/{ZONE} "))
                    {
                        (
                            200,
                            serde_json::json!({"name":"example.test","account":{"id":"fixture"}}),
                        )
                    } else if request.starts_with(&format!(
                        "GET /client/v4/zones/{ZONE}/ssl/universal/settings "
                    )) {
                        (200, serde_json::json!({"enabled":enabled}))
                    } else {
                        assert!(request.starts_with(&format!(
                            "PATCH /client/v4/zones/{ZONE}/ssl/universal/settings "
                        )));
                        writes += 1;
                        assert_eq!(writes, 1);
                        let mut body = vec![0u8; size];
                        reader.read_exact(&mut body).await.unwrap();
                        assert_eq!(
                            serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
                            serde_json::json!({"enabled":false})
                        );
                        enabled = false;
                        (503, serde_json::Value::Null)
                    };
                    let body =
                        serde_json::json!({"success":status==200,"result":result}).to_string();
                    reader.get_mut().write_all(format!("HTTP/1.1 {status} fixture\r\nConnection: close\r\nContent-Length: {}\r\nContent-Type: application/json\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
                }
                assert_eq!(writes, 1);
            };
            let credential = Credential {
                secret: "fixture-token".into(),
                resource: "fixture".into(),
                origin: None,
                key_id: None,
                bucket: None,
                allow_writes: true,
            };
            let client = Cloudflare::fixture(origin, &credential);
            let run = async {
                let requested = |replacement_checked| SslChange::Universal {
                    expected: true,
                    enabled: false,
                    replacement_checked,
                };
                let error = ssl_change(&client, ZONE, "example.test", requested(false))
                    .await
                    .unwrap_err();
                assert_eq!(error.kind, "validation");
                ssl_change(&client, ZONE, "example.test", requested(true))
                    .await
                    .unwrap();
            };
            tokio::time::timeout(
                Duration::from_secs(10),
                futures_util::future::join(server, run),
            )
            .await
            .unwrap();
        });
    }

    #[test]
    fn nullable_registrar_expiry_and_origin_certificate_metadata() {
        let pending: Registration = serde_json::from_str(
            r#"{"domain_name":"example.com","expires_at":null,"status":"pending"}"#,
        )
        .unwrap();
        assert_eq!(pending.status.as_deref(), Some("pending"));
        assert!(pending.expires_at.is_none());
        let origin: OriginCertificate = serde_json::from_str(r#"{"id":"fake","expires_on":"2027-12-06T00:00:00Z","certificate":"pem","csr":"fake","hostnames":["example.com"]}"#).unwrap();
        let payload = serde_json::to_value(origin).unwrap();
        assert_eq!(payload["expiresOn"], "2027-12-06T00:00:00Z");
        assert!(payload.get("certificate").is_none());
        assert!(payload.get("csr").is_none());
    }
}
