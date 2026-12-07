mod access_apps;
pub use access_apps::{AccessAppChange, ManagedAccessApp};
mod access_policies;
pub use access_policies::{PolicyChange, PolicySnapshot, ReusablePolicy};
mod scoped_policies;
pub use scoped_policies::{ScopedPolicyChange, ScopedPolicyReview};
mod connectors;
mod dns_binding;
pub use dns_binding::{BindingChange, TunnelBinding};
mod ingress;
pub use ingress::{EditableIngress, IngressChange};
mod lifecycle;
mod routes;
pub use routes::RouteChange;
mod virtual_networks;
pub use virtual_networks::{NetworkChange, VirtualNetwork};

pub use lifecycle::{DeletePreview, PrivateRoutes};

use futures_util::future::join;
use reqwest::{Method, Url};
use serde::{Deserialize, Serialize};

use super::cloudflare::{Cloudflare, paginate};
use crate::core::{
    error::{AppError, Result},
    transport::{self, Page},
};

#[derive(Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Tunnel {
    id: String,
    name: String,
    status: Option<String>,
    config_src: Option<String>,
    #[serde(skip_serializing)]
    account_tag: Option<String>,
    #[serde(skip_serializing)]
    tun_type: Option<String>,
}

#[derive(Deserialize)]
struct Ingress {
    hostname: Option<String>,
    path: Option<String>,
    service: Option<String>,
}

#[derive(Serialize)]
pub struct Mapping {
    hostname: String,
    path: Option<String>,
    service: Option<String>,
}

#[derive(Deserialize)]
struct Config {
    ingress: Option<Vec<Ingress>>,
}

#[derive(Deserialize)]
struct ConfigResult {
    config: Option<Config>,
    source: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Connector {
    id: Option<String>,
    version: Option<String>,
    run_at: Option<String>,
    arch: Option<String>,
    config_version: Option<u64>,
    #[serde(rename(deserialize = "conns"))]
    connections: Option<Vec<Connection>>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Connection {
    id: Option<String>,
    colo_name: Option<String>,
    opened_at: Option<String>,
}

#[derive(Serialize)]
pub struct TunnelDetail {
    connectors: Result<Vec<Connector>>,
    ingress: Result<Vec<Mapping>>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct AccessApp {
    id: String,
    name: Option<String>,
    domain: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    self_hosted_domains: Option<Vec<String>>,
    destinations: Option<Vec<AccessDestination>>,
}

#[derive(Serialize, Deserialize)]
pub struct AccessDestination {
    #[serde(rename = "type")]
    kind: String,
    uri: Option<String>,
    hostname: Option<String>,
    cidr: Option<String>,
    worker_id: Option<String>,
}

impl AccessApp {
    fn public_domains(&self) -> Vec<&str> {
        if let Some(rows) = &self.destinations
            && !rows.is_empty()
        {
            return rows
                .iter()
                .filter(|row| row.kind == "public")
                .filter_map(|row| row.uri.as_deref())
                .collect();
        }
        self.domain
            .iter()
            .chain(self.self_hosted_domains.iter().flatten())
            .map(String::as_str)
            .collect()
    }
}

#[derive(Serialize, Deserialize)]
pub struct Policy {
    id: Option<String>,
    name: Option<String>,
    decision: Option<String>,
    precedence: Option<i32>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct AppDetail {
    id: String,
    session_duration: Option<String>,
    allowed_idps: Option<Vec<String>>,
    auto_redirect_to_identity: Option<bool>,
    enable_binding_cookie: Option<bool>,
    app_launcher_visible: Option<bool>,
}

#[derive(Deserialize)]
struct FullPolicy {
    id: String,
    include: Option<Vec<serde_json::Value>>,
    require: Option<Vec<serde_json::Value>>,
    exclude: Option<Vec<serde_json::Value>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PolicyRules {
    include: Option<Vec<Selector>>,
    require: Option<Vec<Selector>>,
    exclude: Option<Vec<Selector>>,
}

#[derive(Serialize)]
struct Selector {
    kind: String,
    values: Vec<String>,
}

fn selector_overview(rules: Option<Vec<serde_json::Value>>) -> Option<Vec<Selector>> {
    Some(
        rules?
            .iter()
            .map(|rule| {
                let Some((kind, data)) = rule
                    .as_object()
                    .and_then(|map| (map.len() == 1).then(|| map.iter().next()).flatten())
                else {
                    return Selector {
                        kind: "unknown".to_owned(),
                        values: Vec::new(),
                    };
                };
                // 将匹配条件与引用交给用户核对。未来未知字段以及凭据的原始负载不下发。
                let fields: &[&str] = match kind.as_str() {
                    "email" => &["email"],
                    "email_domain" => &["domain"],
                    "ip" => &["ip"],
                    "geo" => &["country_code"],
                    "group" | "ip_list" | "email_list" | "login_method" => &["id"],
                    "service_token" => &["token_id"],
                    "device_posture" => &["integration_uid", "account_id"],
                    _ => &[],
                };
                let values = fields
                    .iter()
                    .filter_map(|field| data[*field].as_str())
                    .filter(|value| value.len() <= 253 && !value.chars().any(char::is_control))
                    .map(str::to_owned)
                    .collect();
                Selector {
                    kind: kind.chars().take(80).collect(),
                    values,
                }
            })
            .collect(),
    )
}

fn valid_uuid(id: &str) -> Result<()> {
    uuid::Uuid::parse_str(id)
        .map(|_| ())
        .map_err(|_| AppError::new("validation", "Invalid Zero Trust resource identifier."))
}

fn safe_origin(value: &str) -> Option<String> {
    let (scheme, address) = value.split_once(':')?;
    match scheme {
        "unix" | "unix+tls" => Some(scheme.to_owned()),
        "http_status" => address
            .parse::<u16>()
            .ok()
            .filter(|code| (100..600).contains(code))
            .map(|code| format!("http_status:{code}")),
        "http" | "https" | "tcp" | "ssh" | "rdp" | "smb" => {
            let origin = Url::parse(value).ok()?;
            let host = origin.host_str()?;
            Some(match origin.port() {
                Some(port) => format!("{scheme}://{host}:{port}"),
                None => format!("{scheme}://{host}"),
            })
        }
        _ => None,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TunnelMatch {
    pub tunnel_id: String,
    pub tunnel_name: String,
    pub hostname: Option<String>,
}

#[derive(Default)]
pub struct TunnelMatches {
    pub hits: Vec<TunnelMatch>,
    pub profiles_scanned: usize,
    pub ingress_scanned: usize,
    pub partial: bool,
    pub failed: usize,
}

impl Cloudflare<'_> {
    pub async fn tunnels(
        &self,
        page: u32,
        name: Option<&str>,
        status: Option<&str>,
    ) -> Result<Page<Tunnel>> {
        let mut request = self
            .request(Method::GET, &["accounts", self.account_id(), "cfd_tunnel"])?
            .query(&[("is_deleted", false)]);
        if let Some(name) = name.map(str::trim).filter(|name| !name.is_empty()) {
            request = request.query(&[("name", name)]);
        }
        if let Some(status) =
            status.filter(|status| matches!(*status, "healthy" | "degraded" | "down" | "inactive"))
        {
            request = request.query(&[("status", status)]);
        }
        transport::cloudflare_page(paginate(request, page)?).await
    }

    pub async fn selected_tunnel(&self, tunnel: &str) -> Result<Page<Tunnel>> {
        // 通过列表的 uuid 筛选继续遵守 is_deleted=false，避免打开已删除的搜索结果。
        drop(self.tunnel_request(Method::GET, tunnel, &[])?);
        let request = self
            .request(Method::GET, &["accounts", self.account_id(), "cfd_tunnel"])?
            .query(&[("uuid", tunnel), ("is_deleted", "false"), ("per_page", "1")]);
        let result: Page<Tunnel> = transport::cloudflare_page(request).await?;
        if result.items.iter().any(|row| row.id != tunnel) {
            return Err(AppError::new(
                "response",
                "Cloudflare did not confirm the selected tunnel.",
            ));
        }
        Ok(result)
    }

    pub async fn search_tunnels(
        &self,
        query: &str,
        ranking: fn(&str, &str) -> Option<usize>,
    ) -> TunnelMatches {
        use futures_util::{StreamExt, stream};
        use std::{collections::BTreeSet, time::Duration};
        let mut result = TunnelMatches::default();
        let mut remote = Vec::new();
        let host_query = query.contains('.');
        for page in 1..=2 {
            let Ok(Ok(batch)) =
                tokio::time::timeout(Duration::from_secs(6), self.tunnels(page, None, None)).await
            else {
                result.failed += 1;
                break;
            };
            result.profiles_scanned = 1;
            let more = batch
                .total_pages
                .map_or(batch.items.len() == 50, |last| page < last);
            for tunnel in batch.items {
                if ranking(query, &tunnel.name).is_some() || query == tunnel.id {
                    result.hits.push(TunnelMatch {
                        tunnel_id: tunnel.id.clone(),
                        tunnel_name: tunnel.name.clone(),
                        hostname: None,
                    });
                }
                if host_query && tunnel.config_src.as_deref() != Some("local") {
                    remote.push(tunnel);
                }
            }
            if !more {
                break;
            }
            if page == 2 {
                result.partial = true;
            }
        }
        result.partial |= remote.len() > 8;
        let mut fetch = stream::iter(remote.into_iter().take(8))
            .map(|tunnel| async move {
                let response =
                    tokio::time::timeout(Duration::from_secs(6), self.ingress(&tunnel.id)).await;
                (tunnel, response)
            })
            .buffer_unordered(3);
        while let Some((tunnel, reply)) = fetch.next().await {
            let Ok(Ok(mappings)) = reply else {
                result.failed += 1;
                continue;
            };
            result.ingress_scanned += 1;
            let mut seen = BTreeSet::new();
            for mapping in mappings {
                if ranking(query, &mapping.hostname).is_some()
                    && seen.insert(mapping.hostname.clone())
                {
                    result.hits.push(TunnelMatch {
                        tunnel_id: tunnel.id.clone(),
                        tunnel_name: tunnel.name.clone(),
                        hostname: Some(mapping.hostname),
                    });
                }
            }
        }
        result
    }

    async fn ingress(&self, tunnel: &str) -> Result<Vec<Mapping>> {
        let config: ConfigResult =
            transport::cloudflare(self.tunnel_request(Method::GET, tunnel, &["configurations"])?)
                .await?;
        if config.source.as_deref() == Some("local") {
            return Err(local_config());
        }
        let rules = config
            .config
            .and_then(|value| value.ingress)
            .ok_or_else(|| {
                AppError::new(
                    "response",
                    "Cloudflare did not report the tunnel ingress configuration.",
                )
            })?;
        // 只显示已配置的公开主机名；不返回源地址里的账号、路径或查询参数。
        Ok(rules
            .into_iter()
            .filter_map(|rule| {
                let hostname = rule.hostname.filter(|host| !host.is_empty())?;
                Some(Mapping {
                    hostname,
                    path: rule.path,
                    service: rule.service.as_deref().and_then(safe_origin),
                })
            })
            .collect())
    }

    pub async fn tunnel_detail(&self, tunnel: &str) -> Result<TunnelDetail> {
        let tunnel_info = self.verified_tunnel(tunnel).await?;
        let (connectors, ingress) = join(self.tunnel_connectors(tunnel), async {
            if tunnel_info.config_src.as_deref() == Some("local") {
                Err(local_config())
            } else {
                self.ingress(tunnel).await
            }
        })
        .await;
        Ok(TunnelDetail {
            connectors,
            ingress,
        })
    }

    pub async fn access_apps(&self, page: u32) -> Result<Page<AccessApp>> {
        let request = self.request(
            Method::GET,
            &["accounts", self.account_id(), "access", "apps"],
        )?;
        transport::cloudflare_page(paginate(request, page)?).await
    }

    pub async fn access_app_detail(&self, app: &str) -> Result<AppDetail> {
        valid_uuid(app)?;
        let result: AppDetail = transport::cloudflare(self.request(
            Method::GET,
            &["accounts", self.account_id(), "access", "apps", app],
        )?)
        .await?;
        if result.id != app {
            return Err(AppError::new(
                "response",
                "Cloudflare did not confirm the selected Access resource.",
            ));
        }
        Ok(result)
    }

    pub async fn access_policy_detail(&self, app: &str, policy: &str) -> Result<PolicyRules> {
        valid_uuid(app)?;
        valid_uuid(policy)?;
        let raw: FullPolicy = transport::cloudflare(self.request(
            Method::GET,
            &[
                "accounts",
                self.account_id(),
                "access",
                "apps",
                app,
                "policies",
                policy,
            ],
        )?)
        .await?;
        if raw.id != policy {
            return Err(AppError::new(
                "response",
                "Cloudflare did not confirm the selected Access resource.",
            ));
        }
        Ok(PolicyRules {
            include: selector_overview(raw.include),
            require: selector_overview(raw.require),
            exclude: selector_overview(raw.exclude),
        })
    }

    pub async fn access_policies(&self, app: &str, page: u32) -> Result<Page<Policy>> {
        valid_uuid(app)?;
        let request = self.request(
            Method::GET,
            &[
                "accounts",
                self.account_id(),
                "access",
                "apps",
                app,
                "policies",
            ],
        )?;
        transport::cloudflare_page(paginate(request, page)?).await
    }
}

fn local_config() -> AppError {
    AppError::new(
        "unsupported",
        "This tunnel manages ingress locally. Check the cloudflared YAML on the origin.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_credentials_paths_and_query_from_origin_details() {
        assert_eq!(
            safe_origin("http://user:password@localhost:8000/internal?access=private").as_deref(),
            Some("http://localhost:8000")
        );
        assert_eq!(
            safe_origin("unix:/private/run/sock").as_deref(),
            Some("unix")
        );
        assert_eq!(
            safe_origin("http_status:404").as_deref(),
            Some("http_status:404")
        );
        assert!(safe_origin("file:///Users/private").is_none());
    }
}
