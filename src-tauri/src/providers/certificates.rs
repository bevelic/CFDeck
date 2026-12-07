use futures_util::future::join3;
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
    let universal = client.request(
        Method::GET,
        &["zones", zone, "ssl", "universal", "settings"],
    )?;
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
    // 相同域名的三个状态彼此独立。权限不足不能变成“已停用”或“没有证书”。
    let (universal, edge, origin) = join3(
        transport::cloudflare(universal),
        transport::cloudflare_page(edge),
        transport::cloudflare_page(origin),
    )
    .await;
    Ok(Ssl {
        universal: universal.into(),
        edge: edge.into(),
        origin: origin.into(),
    })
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
