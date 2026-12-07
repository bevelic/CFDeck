mod lifecycle;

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
    #[serde(rename(deserialize = "conns"))]
    connections: Option<Vec<Connection>>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Connection {
    id: Option<String>,
    colo_name: Option<String>,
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
}

#[derive(Serialize, Deserialize)]
pub struct Policy {
    id: Option<String>,
    name: Option<String>,
    decision: Option<String>,
    precedence: Option<i32>,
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

    async fn ingress(&self, tunnel: &str) -> Result<Vec<Mapping>> {
        let config: ConfigResult = transport::cloudflare(self.request(
            Method::GET,
            &[
                "accounts",
                self.account_id(),
                "cfd_tunnel",
                tunnel,
                "configurations",
            ],
        )?)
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
        valid_uuid(tunnel)?;
        let tunnels = ["accounts", self.account_id(), "cfd_tunnel", tunnel];
        let tunnel_info: Tunnel =
            transport::cloudflare(self.request(Method::GET, &tunnels)?).await?;
        let links = self.request(Method::GET, &[&tunnels[..], &["connections"]].concat())?;
        let (connectors, ingress) = join(transport::cloudflare(links), async {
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
