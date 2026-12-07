use reqwest::{Client, Method, RequestBuilder, Url};
use serde::{Deserialize, Serialize};

use crate::core::{
    error::{AppError, Result},
    profile::{Credential, Profile, Provider},
    transport,
};

const ROOT: &str = "https://api.cloudflare.com";
const PAGE_SIZE: u16 = 50;

#[derive(Clone, Deserialize, Serialize)]
pub struct Zone {
    pub(super) id: String,
    pub(super) name: String,
    status: String,
}

#[derive(Deserialize)]
pub(super) struct OwnedZone {
    pub(super) name: String,
    account: Account,
}

#[derive(Deserialize)]
struct Account {
    id: String,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct DnsRecord {
    pub(super) id: String,
    pub(super) name: String,
    #[serde(rename = "type")]
    pub(super) kind: String,
    content: Option<String>,
    ttl: u32,
    proxied: Option<bool>,
    proxiable: Option<bool>,
    priority: Option<u16>,
    modified_on: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", tag = "operation")]
pub enum DnsChange {
    Create {
        record: DnsInput,
    },
    Edit {
        id: String,
        revision: String,
        record: DnsInput,
    },
    Proxy {
        id: String,
        revision: String,
        enabled: bool,
    },
    Delete {
        id: String,
        revision: String,
    },
}

#[derive(Deserialize, Serialize)]
pub struct DnsInput {
    name: String,
    #[serde(rename = "type")]
    kind: RecordType,
    content: String,
    ttl: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    priority: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    proxied: Option<bool>,
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
enum RecordType {
    A,
    Aaaa,
    Cname,
    Txt,
    Mx,
}

impl DnsInput {
    fn validate(&mut self, zone_name: &str) -> Result<()> {
        let invalid = || {
            AppError::new(
                "validation",
                "Check the DNS record name, content, TTL and priority.",
            )
        };
        let domain = zone_name.to_ascii_lowercase();
        let name = self.name.trim().trim_end_matches('.').to_ascii_lowercase();
        let name = if name == "@" {
            domain.clone()
        } else if name == domain || name.ends_with(&format!(".{domain}")) {
            name
        } else {
            return Err(invalid());
        };
        if !valid_name(&name, true)
            || self.content.len() > 4096
            || self.content.chars().any(char::is_control)
            || !valid_ttl(self.ttl)
            || (self.kind == RecordType::Mx) != self.priority.is_some()
            || (self.proxied.is_some()
                && !matches!(
                    self.kind,
                    RecordType::A | RecordType::Aaaa | RecordType::Cname
                ))
        {
            return Err(invalid());
        }

        let trimmed = self.content.trim();
        match self.kind {
            RecordType::A if trimmed.parse::<std::net::Ipv4Addr>().is_err() => {
                return Err(invalid());
            }
            RecordType::Aaaa if trimmed.parse::<std::net::Ipv6Addr>().is_err() => {
                return Err(invalid());
            }
            RecordType::Cname | RecordType::Mx
                if !valid_name(trimmed.trim_end_matches('.'), false) =>
            {
                return Err(invalid());
            }
            RecordType::Txt if self.content.is_empty() => return Err(invalid()),
            _ => {}
        }

        self.name = name;
        if self.kind != RecordType::Txt {
            self.content = trimmed.to_owned();
        }
        if self.proxied == Some(true) {
            // Cloudflare 为代理记录管理 TTL；提交 Auto 而非自定义 TTL。
            self.ttl = 1;
        }
        Ok(())
    }
}

fn valid_ttl(ttl: u32) -> bool {
    ttl == 1 || (30..=86400).contains(&ttl)
}

fn valid_name(name: &str, allow_wildcard: bool) -> bool {
    name.len() <= 253
        && name.split('.').enumerate().all(|(i, label)| {
            (allow_wildcard && i == 0 && label == "*")
                || (!label.is_empty()
                    && label.len() <= 63
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')))
        })
}

pub struct Cloudflare<'a> {
    client: Client,
    origin: Url,
    credential: &'a Credential,
}

impl<'a> Cloudflare<'a> {
    #[cfg(test)]
    pub(super) fn fixture(origin: Url, credential: &'a Credential) -> Self {
        Self {
            client: Client::builder()
                .no_proxy()
                .timeout(std::time::Duration::from_secs(3))
                .build()
                .unwrap(),
            origin,
            credential,
        }
    }

    pub fn from_profile(profile: &'a Profile) -> Result<Self> {
        let credential = profile
            .credentials
            .get(&Provider::Cloudflare)
            .ok_or_else(|| {
                AppError::new(
                    "not_configured",
                    "Connect a Cloudflare credential in settings.",
                )
            })?;
        Ok(Self {
            client: transport::client(&profile.proxy)?,
            origin: transport::https_origin(ROOT)?,
            credential,
        })
    }

    pub fn account_id(&self) -> &str {
        &self.credential.resource
    }

    pub fn request(&self, method: Method, segments: &[&str]) -> Result<RequestBuilder> {
        let segments = [&["client", "v4"][..], segments].concat();
        Ok(self
            .client
            .request(method, transport::endpoint(self.origin.clone(), &segments)?)
            .bearer_auth(&self.credential.secret))
    }

    pub fn require_write(&self) -> Result<()> {
        if self.credential.allow_writes {
            Ok(())
        } else {
            Err(AppError::new(
                "permission",
                "Enable confirmed writes for this credential in settings.",
            ))
        }
    }

    pub(super) async fn owned_zone(&self, zone: &str) -> Result<OwnedZone> {
        validate_id(zone)?;
        let result: OwnedZone =
            transport::cloudflare(self.request(Method::GET, &["zones", zone])?).await?;
        if result.account.id != self.account_id() {
            return Err(AppError::new(
                "permission",
                "This zone does not belong to the selected account.",
            ));
        }
        Ok(result)
    }

    pub async fn zones(&self, page: u32) -> Result<transport::Page<Zone>> {
        let request = self.request(Method::GET, &["zones"])?.query(&[
            ("account.id", self.account_id()),
            ("order", "name"),
            ("direction", "asc"),
        ]);
        transport::cloudflare_page(paginate(request, page)?).await
    }

    pub async fn dns(&self, zone: &str, page: u32) -> Result<transport::Page<DnsRecord>> {
        self.owned_zone(zone).await?;
        let request = self
            .request(Method::GET, &["zones", zone, "dns_records"])?
            .query(&[("order", "name"), ("direction", "asc")]);
        transport::cloudflare_page(paginate(request, page)?).await
    }

    pub async fn record(&self, zone: &str, id: &str) -> Result<DnsRecord> {
        self.owned_zone(zone).await?;
        validate_id(id)?;
        transport::cloudflare(self.request(Method::GET, &["zones", zone, "dns_records", id])?).await
    }

    async fn current_record(&self, zone: &str, id: &str, revision: &str) -> Result<DnsRecord> {
        validate_id(id)?;
        let record: DnsRecord =
            transport::cloudflare(self.request(Method::GET, &["zones", zone, "dns_records", id])?)
                .await?;
        // API 没有公布条件写入。写前检查修改时间可发现已观察到的并发变更，但不是原子 CAS。
        if revision.is_empty() || record.modified_on.as_deref() != Some(revision) {
            return Err(AppError::http(409, None));
        }
        Ok(record)
    }

    pub async fn change_dns(&self, zone: &str, change: DnsChange) -> Result<Option<DnsRecord>> {
        self.require_write()?;
        let zone_name = self.owned_zone(zone).await?.name;
        let base = &["zones", zone, "dns_records"];
        let request = match change {
            DnsChange::Create { mut record } => {
                record.validate(&zone_name)?;
                self.request(Method::POST, base)?.json(&record)
            }
            DnsChange::Edit {
                id,
                revision,
                mut record,
            } => {
                let current = self.current_record(zone, &id, &revision).await?;
                record.validate(&zone_name)?;
                if current.kind != record.kind.code() {
                    return Err(AppError::new(
                        "validation",
                        "Create a new record to change the record type.",
                    ));
                }
                self.request(Method::PATCH, &[base[0], base[1], base[2], &id])?
                    .json(&record)
            }
            DnsChange::Proxy {
                id,
                revision,
                enabled,
            } => {
                let record = self.current_record(zone, &id, &revision).await?;
                if record.proxiable != Some(true) {
                    return Err(AppError::new(
                        "validation",
                        "This record cannot be proxied.",
                    ));
                }
                let request = self.request(Method::PATCH, &[base[0], base[1], base[2], &id])?;
                if enabled {
                    request.json(&serde_json::json!({ "proxied": true, "ttl": 1 }))
                } else {
                    request.json(&serde_json::json!({ "proxied": false }))
                }
            }
            DnsChange::Delete { id, revision } => {
                self.current_record(zone, &id, &revision).await?;
                #[derive(Deserialize)]
                struct Deleted {
                    id: String,
                }
                let deleted: Deleted = transport::cloudflare(
                    self.request(Method::DELETE, &[base[0], base[1], base[2], &id])?,
                )
                .await?;
                if deleted.id != id {
                    return Err(AppError::new(
                        "response",
                        "Cloudflare returned an unexpected result.",
                    ));
                }
                return Ok(None);
            }
        };
        transport::cloudflare(request).await.map(Some)
    }
}

impl RecordType {
    fn code(&self) -> &'static str {
        match self {
            Self::A => "A",
            Self::Aaaa => "AAAA",
            Self::Cname => "CNAME",
            Self::Txt => "TXT",
            Self::Mx => "MX",
        }
    }
}

pub(super) fn validate_id(id: &str) -> Result<()> {
    if id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(AppError::new(
            "validation",
            "An identifier is empty or invalid.",
        ))
    }
}

pub(super) fn paginate(request: RequestBuilder, page: u32) -> Result<RequestBuilder> {
    if !(1..=10000).contains(&page) {
        return Err(AppError::new(
            "validation",
            "The page number is out of range.",
        ));
    }
    Ok(request.query(&[("page", page), ("per_page", u32::from(PAGE_SIZE))]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(name: &str, kind: RecordType, content: &str) -> DnsInput {
        DnsInput {
            name: name.into(),
            kind,
            content: content.into(),
            ttl: 300,
            priority: None,
            proxied: None,
        }
    }

    #[test]
    fn validates_scope_type_and_applicable_fields() {
        let mut a = input("@", RecordType::A, "192.0.2.3");
        a.proxied = Some(true);
        a.validate("example.test").unwrap();
        assert_eq!(a.name, "example.test");
        assert_eq!(a.ttl, 1);
        assert!(
            input("other.test", RecordType::A, "192.0.2.3")
                .validate("example.test")
                .is_err()
        );
        assert!(
            input("example.test", RecordType::Aaaa, "192.0.2.3")
                .validate("example.test")
                .is_err()
        );
        assert!(
            input("example.test", RecordType::Mx, "mail.example.test")
                .validate("example.test")
                .is_err()
        );

        let mut txt = input("_verify.example.test", RecordType::Txt, " value ");
        txt.validate("example.test").unwrap();
        assert_eq!(txt.content, " value ");
        assert!(serde_json::to_value(txt).unwrap().get("proxied").is_none());
    }

    #[test]
    fn reads_structured_record_without_assuming_content_exists() {
        let record: DnsRecord = serde_json::from_str(r#"{"id":"test","type":"HTTPS","name":"example.test","ttl":1,"modified_on":"2026-01-28T00:00:00Z","data":{"value":"example.test"}}"#).unwrap();
        assert_eq!(record.kind, "HTTPS");
        assert!(record.content.is_none());
        assert_eq!(
            serde_json::to_value(record).unwrap()["modifiedOn"],
            "2026-01-28T00:00:00Z"
        );
    }
}
