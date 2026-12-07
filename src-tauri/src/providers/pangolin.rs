use reqwest::{Client, Url};
use serde::{Deserialize, Deserializer, Serialize};

use crate::core::{
    error::{AppError, Result},
    profile::{Credential, Profile, Provider},
    transport::{self, Page},
};

mod public;
pub use public::{Domain, PublicChange, PublicDetail};

#[derive(Deserialize)]
struct Envelope<T> {
    success: bool,
    error: bool,
    data: Option<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pagination {
    total: u64,
    page_size: u64,
    page: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Site {
    site_id: u64,
    name: String,
    online: Option<bool>,
    #[serde(rename = "type")]
    kind: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivateResource {
    site_resource_id: u64,
    name: String,
    mode: Option<String>,
    enabled: Option<bool>,
    site_names: Option<Vec<String>>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    target_id: u64,
    port: Option<u16>,
    site_name: Option<String>,
    enabled: Option<bool>,
    #[serde(alias = "hcHealth")]
    health_status: Option<String>,
    hc_enabled: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResourceResponse {
    resource_id: u64,
    name: String,
    full_domain: Option<String>,
    mode: Option<String>,
    enabled: Option<bool>,
    health: Option<String>,
    targets: Option<Vec<Target>>,
    sso: Option<bool>,
    whitelist: Option<bool>,
    email_whitelist_enabled: Option<bool>,
    mtls: Option<bool>,
    mtls_enabled: Option<bool>,
    #[serde(default, deserialize_with = "credential_present")]
    password_id: Option<bool>,
    #[serde(default, deserialize_with = "credential_present")]
    pincode_id: Option<bool>,
    #[serde(default, deserialize_with = "credential_present")]
    header_auth_id: Option<bool>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resource {
    resource_id: u64,
    name: String,
    full_domain: Option<String>,
    mode: Option<String>,
    enabled: Option<bool>,
    health: Option<String>,
    authentication: &'static str,
    targets: Option<Vec<Target>>,
}

fn credential_present<'de, D: Deserializer<'de>>(
    value: D,
) -> std::result::Result<Option<bool>, D::Error> {
    // 区分旧版没有报告该字段、明确无凭证，以及启用了凭证；不把凭证 ID 传到前端。
    Option::<u64>::deserialize(value).map(|id| Some(id.is_some()))
}

impl From<ResourceResponse> for Resource {
    fn from(row: ResourceResponse) -> Self {
        let methods = [
            row.sso,
            row.email_whitelist_enabled.or(row.whitelist),
            row.mtls_enabled.or(row.mtls),
            row.password_id,
            row.pincode_id,
            row.header_auth_id,
        ];
        let authentication = if matches!(row.mode.as_deref(), Some("tcp" | "udp")) {
            "transport_only"
        } else if methods.contains(&Some(true)) {
            "protected"
        } else if matches!(row.mode.as_deref(), Some("http" | "ssh" | "rdp" | "vnc"))
            && methods.iter().all(|value| *value == Some(false))
        {
            "not_protected"
        } else {
            "unknown"
        };
        Self {
            resource_id: row.resource_id,
            name: row.name,
            full_domain: row.full_domain,
            mode: row.mode,
            enabled: row.enabled,
            health: row.health,
            authentication,
            targets: row.targets,
        }
    }
}

pub struct Pangolin<'a> {
    client: Client,
    origin: Url,
    credential: &'a Credential,
}

impl<'a> Pangolin<'a> {
    pub fn from_profile(profile: &'a Profile) -> Result<Self> {
        let credential = profile
            .credentials
            .get(&Provider::Pangolin)
            .ok_or_else(|| {
                AppError::new(
                    "not_configured",
                    "Connect a Pangolin organization in settings.",
                )
            })?;
        Ok(Self {
            client: transport::client(&profile.proxy)?,
            origin: transport::https_origin(credential.origin.as_deref().unwrap_or_default())?,
            credential,
        })
    }

    async fn read<T: serde::de::DeserializeOwned>(&self, service: &str, page: u32) -> Result<T> {
        if !(1..=50_000).contains(&page) {
            return Err(AppError::new("validation", "Invalid page number."));
        }
        let url = transport::endpoint(
            self.origin.clone(),
            &["v1", "org", &self.credential.resource, service],
        )?;
        let request = self
            .client
            .get(url)
            .bearer_auth(&self.credential.secret)
            .query(&[("page", page), ("pageSize", 50)]);
        let envelope: Envelope<T> = transport::json(request).await.map_err(|error| {
            if matches!(error.kind, "not_found" | "response") {
                unsupported()
            } else {
                error
            }
        })?;
        if envelope.error || !envelope.success {
            return Err(AppError::new(
                "upstream",
                "Pangolin did not accept the request.",
            ));
        }
        envelope.data.ok_or_else(unsupported)
    }

    pub async fn sites(&self, page: u32) -> Result<Page<Site>> {
        #[derive(Deserialize)]
        struct Data {
            sites: Vec<Site>,
            pagination: Option<Pagination>,
        }
        let data: Data = self.read("sites", page).await?;
        Ok(Page {
            items: data.sites,
            total_pages: pages(data.pagination, page),
        })
    }

    pub async fn resources(&self, page: u32) -> Result<Page<Resource>> {
        #[derive(Deserialize)]
        struct Data {
            resources: Vec<ResourceResponse>,
            pagination: Option<Pagination>,
        }
        let data: Data = self.read("public-resources", page).await?;
        Ok(Page {
            items: data.resources.into_iter().map(Resource::from).collect(),
            total_pages: pages(data.pagination, page),
        })
    }

    pub async fn private_resources(&self, page: u32) -> Result<Page<PrivateResource>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            site_resources: Vec<PrivateResource>,
            pagination: Option<Pagination>,
        }
        // 仅保留清单字段，不向 WebView 传私网目标地址或访问控制配置。
        let data: Data = self.read("private-resources", page).await?;
        Ok(Page {
            items: data.site_resources,
            total_pages: pages(data.pagination, page),
        })
    }
}

fn pages(p: Option<Pagination>, requested: u32) -> Option<u32> {
    let p = p.filter(|p| p.page_size > 0 && p.page == requested)?;
    u32::try_from(p.total.div_ceil(p.page_size)).ok()
}

fn unsupported() -> AppError {
    AppError::new(
        "unsupported",
        "This Pangolin API did not return a compatible response. Check the Integration API origin and instance version.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_inventory_does_not_publish_internal_addresses() {
        let row: PrivateResource = serde_json::from_value(serde_json::json!({
            "siteResourceId": 3, "name": "Storage", "enabled": true, "mode": "host",
            "siteNames": ["lab"], "destination": "192.0.2.5", "siteAddresses": ["192.0.2.4"],
        }))
        .unwrap();
        let value = serde_json::to_value(row).unwrap();
        assert_eq!(value["siteNames"][0], "lab");
        assert!(!value.to_string().contains("192.0.2."));
    }

    #[test]
    fn distinguishes_no_authentication_from_a_server_omitting_auth_fields() {
        let row = |json| Resource::from(serde_json::from_value::<ResourceResponse>(json).unwrap());
        let mut report = serde_json::json!({"resourceId":1,"name":"lab","mode":"http","sso":false,"whitelist":false,"mtls":false,"pincodeId":null,"passwordId":null});
        assert_eq!(row(report.clone()).authentication, "unknown");
        report["headerAuthId"] = serde_json::Value::Null;
        assert_eq!(row(report.clone()).authentication, "not_protected");
        report["headerAuthId"] = serde_json::json!(5);
        assert_eq!(row(report.clone()).authentication, "protected");
        assert!(
            !serde_json::to_string(&row(report))
                .unwrap()
                .contains("headerAuthId")
        );
    }
}
