use std::net::IpAddr;

use serde_json::json;

use super::{lifecycle::MUTATION, *};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RouteKind {
    Cidr,
    Hostname,
}

impl RouteKind {
    fn segments(self) -> &'static [&'static str] {
        match self {
            Self::Cidr => &["teamnet", "routes"],
            Self::Hostname => &["zerotrust", "routes", "hostname"],
        }
    }

    fn target(self, route: &super::lifecycle::Route) -> Option<&str> {
        match self {
            Self::Cidr => route.network.as_deref(),
            Self::Hostname => route.hostname.as_deref(),
        }
    }
}

#[derive(Deserialize)]
#[serde(
    tag = "operation",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum RouteChange {
    Add {
        kind: RouteKind,
        target: String,
        virtual_network: Option<String>,
    },
    Remove {
        kind: RouteKind,
        route: String,
        expected_target: String,
        expected_network: Option<String>,
    },
}

fn invalid_route() -> AppError {
    AppError::new(
        "validation",
        "Enter a valid network CIDR or a private DNS hostname.",
    )
}

pub(super) fn normalized_hostname(raw: &str) -> Result<String> {
    let name = raw.trim().trim_end_matches('.').to_ascii_lowercase();
    if name.len() > 253
        || !name.contains('.')
        || name.parse::<IpAddr>().is_ok()
        || name.split('.').any(|label| {
            label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return Err(invalid_route());
    }
    Ok(name)
}

fn normalized_cidr(raw: &str) -> Result<String> {
    let (ip, prefix) = raw.trim().split_once('/').ok_or_else(invalid_route)?;
    let ip = ip.parse::<IpAddr>().map_err(|_| invalid_route())?;
    let prefix = prefix.parse::<u32>().map_err(|_| invalid_route())?;
    let (number, bits) = match ip {
        IpAddr::V4(ip) => (u128::from(u32::from(ip)), 32),
        IpAddr::V6(ip) => (u128::from(ip), 128),
    };
    // 不把输入的主机地址静默扩大成整个网段。
    if prefix > bits || prefix == 0 || number.trailing_zeros() < bits - prefix {
        return Err(invalid_route());
    }
    Ok(format!("{ip}/{prefix}"))
}

fn uncertain() -> AppError {
    AppError::new(
        "unknown_outcome",
        "Cloudflare did not confirm the route change. Refresh before trying again.",
    )
}

impl Cloudflare<'_> {
    fn routes_request(
        &self,
        method: Method,
        kind: RouteKind,
        route: Option<&str>,
    ) -> Result<reqwest::RequestBuilder> {
        let mut path = [&["accounts", self.account_id()][..], kind.segments()].concat();
        path.extend(route);
        self.request(method, &path)
    }

    pub async fn tunnel_route_change(&self, tunnel: &str, change: RouteChange) -> Result<()> {
        self.require_write()?;
        let _guard = MUTATION
            .try_lock()
            .map_err(|_| AppError::new("busy", "Another tunnel change is in progress."))?;
        self.verified_tunnel(tunnel).await?;
        match change {
            RouteChange::Add {
                kind,
                target,
                virtual_network,
            } => {
                let (target, body) = match kind {
                    RouteKind::Cidr => {
                        let target = normalized_cidr(&target)?;
                        let mut body = json!({"tunnel_id":tunnel,"network":target});
                        if let Some(network) = virtual_network {
                            valid_uuid(&network)?;
                            body["virtual_network_id"] = json!(network);
                        }
                        (target, body)
                    }
                    RouteKind::Hostname => {
                        if virtual_network.is_some() {
                            return Err(invalid_route());
                        }
                        let target = normalized_hostname(&target)?;
                        let body = json!({"tunnel_id":tunnel,"hostname":target});
                        (target, body)
                    }
                };
                let created: super::lifecycle::Route = transport::cloudflare(
                    self.routes_request(Method::POST, kind, None)?.json(&body),
                )
                .await?;
                valid_uuid(&created.id).map_err(|_| uncertain())?;
                let observed: super::lifecycle::Route = transport::cloudflare(
                    self.routes_request(Method::GET, kind, Some(&created.id))?,
                )
                .await
                .map_err(|_| uncertain())?;
                if observed.id == created.id
                    && observed.tunnel_id.as_deref() == Some(tunnel)
                    && kind.target(&observed) == Some(target.as_str())
                    && observed.deleted_at.is_none()
                    && body.get("virtual_network_id").is_none_or(|value| {
                        value.as_str() == observed.virtual_network_id.as_deref()
                    })
                {
                    Ok(())
                } else {
                    Err(uncertain())
                }
            }
            RouteChange::Remove {
                kind,
                route,
                expected_target,
                expected_network,
            } => {
                valid_uuid(&route)?;
                let current: super::lifecycle::Route =
                    transport::cloudflare(self.routes_request(Method::GET, kind, Some(&route))?)
                        .await?;
                if current.id != route
                    || current.tunnel_id.as_deref() != Some(tunnel)
                    || current.deleted_at.is_some()
                    || kind.target(&current) != Some(expected_target.as_str())
                    || current.virtual_network_id != expected_network
                {
                    return Err(AppError::http(409, None));
                }
                let deleted: super::lifecycle::Route = transport::cloudflare(self.routes_request(
                    Method::DELETE,
                    kind,
                    Some(&route),
                )?)
                .await?;
                if deleted.id != route {
                    return Err(uncertain());
                }
                match transport::cloudflare::<super::lifecycle::Route>(self.routes_request(
                    Method::GET,
                    kind,
                    Some(&route),
                )?)
                .await
                {
                    Ok(item) if item.id == route && item.deleted_at.is_some() => Ok(()),
                    Err(error) if error.status == Some(404) && deleted.deleted_at.is_some() => {
                        Ok(())
                    }
                    _ => Err(uncertain()),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_default_routes_and_silent_network_expansion() {
        assert_eq!(normalized_cidr("192.0.2.0/24").unwrap(), "192.0.2.0/24");
        assert_eq!(normalized_cidr("2001:DB8::/48").unwrap(), "2001:db8::/48");
        for value in [
            "192.0.2.1/24",
            "192.0.2.0/33",
            "::/0",
            "0.0.0.0/0",
            "2001:db8::a/48",
        ] {
            assert!(normalized_cidr(value).is_err(), "{value}");
        }
        assert!(normalized_hostname("*.example.org").is_err());
        assert!(normalized_hostname("https://host.example.org").is_err());
        assert_eq!(
            normalized_hostname(" NAS.example.org. ").unwrap(),
            "nas.example.org"
        );
    }
}
