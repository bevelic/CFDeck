use reqwest::{Method, RequestBuilder};
use serde_json::{Value, json};

use super::*;

static PUBLIC_WRITE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
const PAGE_LIMIT: u16 = 50;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Domain {
    domain_id: String,
    base_domain: String,
    verified: bool,
    #[serde(rename = "type")]
    kind: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OwnedResource {
    org_id: String,
    ssl: Option<bool>,
    #[serde(flatten)]
    resource: ResourceResponse,
}

#[derive(Deserialize)]
struct TargetPage {
    targets: Vec<TargetRow>,
    pagination: OffsetPage,
}

#[derive(Deserialize)]
struct OffsetPage {
    total: u64,
    offset: u64,
    limit: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicDetail {
    #[serde(flatten)]
    resource: Resource,
    target_count: Option<u64>,
    target_error: Option<AppError>,
    safe_to_enable: bool,
    backends: Vec<TargetRow>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct TargetRow {
    resource_id: u64,
    hc_enabled: Option<bool>,
    hc_health: Option<String>,
    site_name: Option<String>,
    mode: Option<String>,
    #[serde(flatten)]
    state: TargetState,
    target_id: u64,
}

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TargetState {
    site_id: u64,
    ip: String,
    method: Option<String>,
    port: u16,
    enabled: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpectedResource {
    name: String,
    full_domain: Option<String>,
    mode: Option<String>,
    enabled: Option<bool>,
}

#[derive(Deserialize)]
#[serde(
    tag = "operation",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PublicChange {
    Create {
        domain_id: String,
        expected_base: String,
        subdomain: Option<String>,
        name: String,
    },
    Rename {
        resource: u64,
        expected: ExpectedResource,
        name: String,
    },
    SetEnabled {
        resource: u64,
        expected: ExpectedResource,
        enabled: bool,
    },
    Remove {
        resource: u64,
        expected: ExpectedResource,
        confirm_name: String,
    },
    AddTarget {
        resource: u64,
        expected: ExpectedResource,
        next: TargetState,
    },
    EditTarget {
        resource: u64,
        expected: ExpectedResource,
        target: u64,
        previous: TargetState,
        next: TargetState,
    },
    RemoveTarget {
        resource: u64,
        expected: ExpectedResource,
        target: u64,
        previous: TargetState,
    },
}

impl Pangolin<'_> {
    fn v1(&self, method: Method, segments: &[&str]) -> Result<RequestBuilder> {
        let url = transport::endpoint(self.origin.clone(), &[&["v1"][..], segments].concat())?;
        Ok(self
            .client
            .request(method, url)
            .bearer_auth(&self.credential.secret))
    }

    pub async fn domains(&self) -> Result<Vec<Domain>> {
        #[derive(Deserialize)]
        struct Domains {
            domains: Vec<Domain>,
        }
        let result: Domains = payload(
            self.v1(Method::GET, &["org", &self.credential.resource, "domains"])?
                .query(&[("limit", 200), ("offset", 0)]),
        )
        .await?;
        Ok(result
            .domains
            .into_iter()
            .filter(|domain| domain.verified)
            .collect())
    }

    async fn owned_public(&self, id: u64) -> Result<OwnedResource> {
        validate_id(id)?;
        let data: OwnedResource =
            payload(self.v1(Method::GET, &["public-resource", &id.to_string()])?).await?;
        if data.resource.resource_id != id || data.org_id != self.credential.resource {
            return Err(AppError::new(
                "permission",
                "The Pangolin resource is not in the selected organization.",
            ));
        }
        Ok(data)
    }

    async fn public_targets(&self, id: u64, offset: u64) -> Result<TargetPage> {
        let targets: TargetPage = payload(
            self.v1(
                Method::GET,
                &["public-resource", &id.to_string(), "targets"],
            )?
            .query(&[("limit", u64::from(PAGE_LIMIT)), ("offset", offset)]),
        )
        .await?;
        let length = targets.targets.len() as u64;
        if targets.pagination.offset != offset
            || targets.pagination.limit != u64::from(PAGE_LIMIT)
            || targets
                .pagination
                .total
                .saturating_sub(offset)
                .min(u64::from(PAGE_LIMIT))
                != length
            || targets
                .targets
                .iter()
                .any(|target| target.resource_id != id)
        {
            return Err(unsupported());
        }
        Ok(targets)
    }

    pub async fn public_detail(&self, id: u64, page: u32) -> Result<PublicDetail> {
        if !(1..=2000).contains(&page) {
            return Err(AppError::new("validation", "Invalid page number."));
        }
        let data = self.owned_public(id).await?;
        let safe_to_enable = protected_http(&data);
        let resource = Resource::from(data.resource);
        let offset = u64::from(page - 1) * u64::from(PAGE_LIMIT);
        let (target_count, target_error, backends) = match self.public_targets(id, offset).await {
            Ok(page) => (Some(page.pagination.total), None, page.targets),
            Err(error) => (
                None,
                Some(if matches!(error.status, Some(404)) {
                    unsupported()
                } else {
                    error
                }),
                Vec::new(),
            ),
        };
        Ok(PublicDetail {
            resource,
            target_count,
            target_error,
            safe_to_enable,
            backends,
        })
    }

    async fn owned_target(&self, resource: u64, id: u64) -> Result<(TargetRow, Value)> {
        validate_id(id)?;
        let value: Value = payload(self.v1(Method::GET, &["target", &id.to_string()])?).await?;
        let row: TargetRow = serde_json::from_value(value.clone()).map_err(|_| unsupported())?;
        if row.resource_id != resource || row.target_id != id {
            return Err(AppError::new(
                "permission",
                "The target is not attached to the selected Pangolin resource.",
            ));
        }
        Ok((row, value))
    }

    async fn owned_site(&self, id: u64) -> Result<()> {
        validate_id(id)?;
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct OwnedSite {
            org_id: String,
            site_id: u64,
        }
        let site: OwnedSite = payload(self.v1(Method::GET, &["site", &id.to_string()])?).await?;
        if site.org_id != self.credential.resource || site.site_id != id {
            return Err(AppError::new(
                "permission",
                "The site is not in the selected Pangolin organization.",
            ));
        }
        Ok(())
    }

    async fn prepare_target(
        &self,
        resource: u64,
        expected: &ExpectedResource,
        enable: bool,
    ) -> Result<()> {
        let current = self.owned_public(resource).await?;
        check_expected(&current, expected)?;
        if current.resource.mode.as_deref() != Some("http")
            || (enable && current.resource.enabled != Some(false) && !protected_http(&current))
        {
            return Err(AppError::new(
                "unsupported",
                "Pangolin must report HTTPS and SSO before CFDeck can enable this target on an active resource.",
            ));
        }
        Ok(())
    }

    pub async fn public_change(&self, change: PublicChange) -> Result<Option<Resource>> {
        if !self.credential.allow_writes {
            return Err(AppError::new(
                "permission",
                "Enable confirmed writes for this credential in settings.",
            ));
        }
        let _guard = PUBLIC_WRITE
            .try_lock()
            .map_err(|_| AppError::new("busy", "Another Pangolin change is in progress."))?;
        match change {
            PublicChange::Create {
                domain_id,
                expected_base,
                subdomain,
                name,
            } => {
                validate_name(&name)?;
                let domains = self.domains().await?;
                let domain = domains
                    .into_iter()
                    .find(|domain| {
                        domain.domain_id == domain_id && domain.base_domain == expected_base
                    })
                    .ok_or_else(|| {
                        AppError::new(
                            "conflict",
                            "The verified Pangolin domain changed. Refresh the domain list.",
                        )
                    })?;
                let fqdn = resource_hostname(&domain, subdomain.as_deref())?;
                // 创建只提交官网文档里的 HTTP 字段，不附加后端或修改应用鉴权策略。
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct Created {
                    resource_id: u64,
                }
                let request = self
                    .v1(
                        Method::PUT,
                        &["org", &self.credential.resource, "public-resource"],
                    )?
                    .json(&json!({
                        "name":name,"mode":"http","domainId":domain_id,"subdomain":subdomain,
                    }));
                let created: Created = payload(request).await.map_err(|error| {
                    if rejected(&error) {
                        error
                    } else {
                        unconfirmed()
                    }
                })?;
                let next = self
                    .owned_public(created.resource_id)
                    .await
                    .ok()
                    .filter(|data| {
                        data.resource.name == name
                            && data.resource.full_domain.as_deref() == Some(fqdn.as_str())
                            && data.resource.mode.as_deref() == Some("http")
                    })
                    .ok_or_else(unconfirmed)?;
                Ok(Some(Resource::from(next.resource)))
            }
            PublicChange::Rename {
                resource,
                expected,
                name,
            } => {
                validate_name(&name)?;
                check_expected(&self.owned_public(resource).await?, &expected)?;
                self.update_public(resource, json!({"name":name}), |data| data.name == name)
                    .await
                    .map(Some)
            }
            PublicChange::SetEnabled {
                resource,
                expected,
                enabled,
            } => {
                let current = self.owned_public(resource).await?;
                check_expected(&current, &expected)?;
                if current.resource.enabled.is_none() || (enabled && !protected_http(&current)) {
                    return Err(AppError::new(
                        "unsupported",
                        "Pangolin must report HTTPS and SSO before CFDeck can enable this resource.",
                    ));
                }
                self.update_public(resource, json!({"enabled":enabled}), |data| {
                    data.enabled == Some(enabled)
                })
                .await
                .map(Some)
            }
            PublicChange::Remove {
                resource,
                expected,
                confirm_name,
            } => {
                let current = self.owned_public(resource).await?;
                check_expected(&current, &expected)?;
                if confirm_name != current.resource.name
                    || self.public_targets(resource, 0).await?.pagination.total != 0
                {
                    return Err(AppError::new(
                        "conflict",
                        "Remove all Pangolin targets and confirm the resource name before deleting it.",
                    ));
                }
                let request =
                    self.v1(Method::DELETE, &["public-resource", &resource.to_string()])?;
                if let Err(error) = envelope::<Value>(request).await
                    && rejected(&error)
                    && error.status != Some(404)
                {
                    return Err(error);
                }
                let present = self.owned_public(resource).await;
                if present.err().is_some_and(|error| error.status == Some(404)) {
                    Ok(None)
                } else {
                    Err(unconfirmed())
                }
            }
            PublicChange::AddTarget {
                resource,
                expected,
                next,
            } => {
                validate_target(&next)?;
                self.prepare_target(resource, &expected, next.enabled)
                    .await?;
                self.owned_site(next.site_id).await?;
                let mut body = json!(next);
                body["mode"] = json!("http");
                let request = self
                    .v1(
                        Method::PUT,
                        &["public-resource", &resource.to_string(), "target"],
                    )?
                    .json(&body);
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct Created {
                    target_id: u64,
                }
                let result: Created = payload(request).await.map_err(|error| {
                    if rejected(&error) {
                        error
                    } else {
                        unconfirmed()
                    }
                })?;
                if self
                    .owned_target(resource, result.target_id)
                    .await
                    .is_ok_and(|(row, _)| row.state == next)
                {
                    Ok(None)
                } else {
                    Err(unconfirmed())
                }
            }
            PublicChange::EditTarget {
                resource,
                expected,
                target,
                previous,
                next,
            } => {
                validate_target(&next)?;
                self.prepare_target(resource, &expected, next.enabled)
                    .await?;
                self.owned_site(next.site_id).await?;
                let (current, raw) = self.owned_target(resource, target).await?;
                if current.state != previous || current.mode.as_deref() != Some("http") {
                    return Err(target_conflict());
                }
                let body = target_update(&next, &raw);
                let request = self
                    .v1(Method::POST, &["target", &target.to_string()])?
                    .json(&body);
                if let Err(error) = envelope::<Value>(request).await
                    && rejected(&error)
                {
                    return Err(error);
                }
                if self
                    .owned_target(resource, target)
                    .await
                    .is_ok_and(|(row, value)| {
                        row.state == next
                            && value["hcEnabled"] == body["hcEnabled"]
                            && value["hcHeaders"] == body["hcHeaders"]
                    })
                {
                    Ok(None)
                } else {
                    Err(unconfirmed())
                }
            }
            PublicChange::RemoveTarget {
                resource,
                expected,
                target,
                previous,
            } => {
                self.prepare_target(resource, &expected, false).await?;
                let (current, _) = self.owned_target(resource, target).await?;
                if current.state != previous {
                    return Err(target_conflict());
                }
                let request = self.v1(Method::DELETE, &["target", &target.to_string()])?;
                if let Err(error) = envelope::<Value>(request).await
                    && rejected(&error)
                    && error.status != Some(404)
                {
                    return Err(error);
                }
                if self
                    .owned_target(resource, target)
                    .await
                    .err()
                    .is_some_and(|error| error.status == Some(404))
                {
                    Ok(None)
                } else {
                    Err(unconfirmed())
                }
            }
        }
    }

    async fn update_public(
        &self,
        id: u64,
        body: Value,
        verify: impl FnOnce(&ResourceResponse) -> bool,
    ) -> Result<Resource> {
        let request = self
            .v1(Method::POST, &["public-resource", &id.to_string()])?
            .json(&body);
        if let Err(error) = envelope::<Value>(request).await
            && rejected(&error)
        {
            return Err(error);
        }
        self.owned_public(id)
            .await
            .ok()
            .filter(|result| verify(&result.resource))
            .map(|result| Resource::from(result.resource))
            .ok_or_else(unconfirmed)
    }
}

async fn payload<T: serde::de::DeserializeOwned>(request: RequestBuilder) -> Result<T> {
    envelope(request).await?.ok_or_else(unsupported)
}

async fn envelope<T: serde::de::DeserializeOwned>(request: RequestBuilder) -> Result<Option<T>> {
    let result: Envelope<T> = transport::json(request).await?;
    if result.error || !result.success {
        return Err(AppError::new(
            "upstream",
            "Pangolin did not accept the request.",
        ));
    }
    Ok(result.data)
}

fn rejected(error: &AppError) -> bool {
    error
        .status
        .is_some_and(|status| (400..500).contains(&status) && !matches!(status, 408 | 409))
}

fn unconfirmed() -> AppError {
    AppError::new(
        "unknown_outcome",
        "Pangolin did not confirm the change. Refresh the resource list before trying again.",
    )
}

fn validate_id(id: u64) -> Result<()> {
    if (1..=(1u64 << 53) - 1).contains(&id) {
        Ok(())
    } else {
        Err(AppError::new("validation", "Invalid Pangolin identifier."))
    }
}

fn validate_name(name: &str) -> Result<()> {
    if !(1..=255).contains(&name.len()) || name.trim() != name || name.chars().any(char::is_control)
    {
        return Err(AppError::new(
            "validation",
            "Enter a valid Pangolin resource name.",
        ));
    }
    Ok(())
}

fn host_label(label: &str) -> bool {
    (1..=63).contains(&label.len())
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn resource_hostname(domain: &Domain, subdomain: Option<&str>) -> Result<String> {
    let fqdn = match subdomain {
        Some(label)
            if host_label(label) && matches!(domain.kind.as_deref(), Some("ns" | "wildcard")) =>
        {
            format!("{label}.{}", domain.base_domain)
        }
        None => domain.base_domain.clone(),
        _ => {
            return Err(AppError::new(
                "validation",
                "This Pangolin domain does not support the selected subdomain.",
            ));
        }
    };
    if !super::super::resend::valid_domain(&fqdn) {
        return Err(AppError::new(
            "validation",
            "Enter a valid Pangolin hostname.",
        ));
    }
    Ok(fqdn)
}

fn target_conflict() -> AppError {
    AppError::new(
        "conflict",
        "The Pangolin target changed. Refresh its details before retrying.",
    )
}

fn target_update(next: &TargetState, raw: &Value) -> Value {
    let mut body = json!(next);
    // Pangolin 重置省略的健康检查开关和请求头，保留原值，不经 IPC 暴露请求头。
    body["hcEnabled"] = json!(raw["hcEnabled"].as_bool().unwrap_or(false));
    body["hcHeaders"] = raw["hcHeaders"].clone();
    body
}

fn validate_target(next: &TargetState) -> Result<()> {
    validate_id(next.site_id)?;
    if next.port == 0
        || !matches!(next.method.as_deref(), Some("http" | "https" | "h2c"))
        || !(next.ip.parse::<std::net::IpAddr>().is_ok()
            || (!next.ip.is_empty()
                && next.ip.len() <= 253
                && next.ip.to_ascii_lowercase().split('.').all(host_label)))
    {
        return Err(AppError::new(
            "validation",
            "Enter a hostname or IP address, HTTP protocol, and port from 1 to 65535.",
        ));
    }
    Ok(())
}

fn protected_http(data: &OwnedResource) -> bool {
    data.ssl == Some(true)
        && data.resource.mode.as_deref() == Some("http")
        && data.resource.sso == Some(true)
}

fn check_expected(data: &OwnedResource, expected: &ExpectedResource) -> Result<()> {
    if data.resource.name != expected.name
        || data.resource.full_domain != expected.full_domain
        || data.resource.mode != expected.mode
        || data.resource.enabled != expected.enabled
    {
        return Err(AppError::new(
            "conflict",
            "The Pangolin resource changed. Refresh its details before retrying.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_edit_keeps_health_and_does_not_replace_unrelated_routing_fields() {
        let next = TargetState {
            site_id: 2,
            ip: "files.local".into(),
            method: Some("https".into()),
            port: 443,
            enabled: false,
        };
        let request = target_update(
            &next,
            &json!({"hcEnabled":true,"hcHeaders":[{"name":"X-Check","value":"fixture"}],"path":"/files","priority":7}),
        );
        assert_eq!(request["hcEnabled"], true);
        assert_eq!(request["hcHeaders"][0]["name"], "X-Check");
        assert_eq!(request["siteId"], 2);
        assert!(!request.as_object().unwrap().contains_key("path"));
        assert!(!request.as_object().unwrap().contains_key("priority"));
    }

    #[test]
    fn public_hostname_applies_domain_type_and_never_accepts_a_wildcard_label() {
        let mut domain = Domain {
            domain_id: "fixture".into(),
            base_domain: "example.test".into(),
            verified: true,
            kind: Some("cname".into()),
        };
        assert!(resource_hostname(&domain, Some("app")).is_err());
        assert_eq!(resource_hostname(&domain, None).unwrap(), "example.test");
        domain.kind = Some("ns".into());
        assert_eq!(
            resource_hostname(&domain, Some("app")).unwrap(),
            "app.example.test"
        );
        assert!(resource_hostname(&domain, Some("*")).is_err());
    }
}
