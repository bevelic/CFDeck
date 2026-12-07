use std::{collections::BTreeSet, net::IpAddr};

use reqwest::{Client, Method, RequestBuilder, Url};
use serde::{Deserialize, Serialize};

use crate::core::{
    error::{AppError, Result},
    profile::{Credential, Profile, Provider},
    transport,
};

const EXIT_ROUTES: [&str; 2] = ["0.0.0.0/0", "::/0"];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    id: String,
    name: String,
    addresses: Vec<IpAddr>,
    online: Option<bool>,
    last_seen: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TailscaleDevice {
    id: Option<String>,
    node_id: Option<String>,
    name: Option<String>,
    hostname: Option<String>,
    #[serde(default)]
    addresses: Vec<String>,
    #[serde(rename = "connectedToControl")]
    online: Option<bool>,
    last_seen: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HeadscaleDevice {
    id: String,
    name: Option<String>,
    given_name: Option<String>,
    #[serde(default)]
    ip_addresses: Vec<String>,
    online: Option<bool>,
    last_seen: Option<String>,
    available_routes: Option<Vec<String>>,
    approved_routes: Option<Vec<String>>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Routes {
    #[serde(rename(deserialize = "advertisedRoutes"))]
    advertised: Option<Vec<String>>,
    #[serde(rename(deserialize = "enabledRoutes"))]
    approved: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExitChange {
    pub device: String,
    pub enabled: bool,
    pub expected: Vec<String>,
    pub subnet: Option<String>,
}

pub struct Tailnet<'a> {
    client: Client,
    origin: Url,
    credential: &'a Credential,
    provider: Provider,
}

impl<'a> Tailnet<'a> {
    pub fn from_profile(profile: &'a Profile, provider: Provider) -> Result<Self> {
        let credential = profile.credentials.get(&provider).ok_or_else(|| {
            AppError::new("not_configured", "Add the network credential in settings.")
        })?;
        let origin = transport::https_origin(match provider {
            Provider::Tailscale => "https://api.tailscale.com",
            Provider::Headscale => credential.origin.as_deref().unwrap_or_default(),
            _ => {
                return Err(AppError::new(
                    "validation",
                    "Select Tailscale or Headscale.",
                ));
            }
        })?;
        Ok(Self {
            client: transport::client(&profile.proxy)?,
            origin,
            credential,
            provider,
        })
    }

    fn request(&self, method: Method, segments: &[&str]) -> Result<RequestBuilder> {
        let version = if self.provider == Provider::Tailscale {
            "v2"
        } else {
            "v1"
        };
        let path = [&["api", version][..], segments].concat();
        let url = transport::endpoint(self.origin.clone(), &path)?;
        Ok(self
            .client
            .request(method, url)
            .bearer_auth(&self.credential.secret))
    }

    pub async fn devices(&self) -> Result<Vec<Device>> {
        if self.provider == Provider::Tailscale {
            #[derive(Deserialize)]
            struct List {
                devices: Vec<TailscaleDevice>,
            }
            let list: List = transport::json(self.request(
                Method::GET,
                &["tailnet", &self.credential.resource, "devices"],
            )?)
            .await?;
            Ok(list
                .devices
                .into_iter()
                .filter_map(|device| {
                    let id = device
                        .node_id
                        .filter(|id| valid_device_id(id))
                        .or(device.id.filter(|id| valid_device_id(id)))?;
                    Some(Device {
                        id: id.clone(),
                        name: display_name(device.name, device.hostname, id),
                        addresses: addresses(device.addresses),
                        online: device.online,
                        last_seen: device.last_seen,
                    })
                })
                .collect())
        } else {
            #[derive(Deserialize)]
            struct List {
                nodes: Vec<HeadscaleDevice>,
            }
            let list: List = transport::json(self.request(Method::GET, &["node"])?).await?;
            Ok(list
                .nodes
                .into_iter()
                .map(|node| Device {
                    id: node.id.clone(),
                    name: display_name(node.given_name, node.name, node.id),
                    addresses: addresses(node.ip_addresses),
                    online: node.online,
                    last_seen: node.last_seen,
                })
                .collect())
        }
    }

    async fn verify_membership(&self, id: &str) -> Result<()> {
        if !valid_device_id(id)
            || (self.provider == Provider::Headscale && id.parse::<u64>().is_err())
        {
            return Err(AppError::new(
                "validation",
                "Invalid network device identifier.",
            ));
        }
        if self.provider == Provider::Tailscale
            && !self.devices().await?.iter().any(|device| device.id == id)
        {
            return Err(AppError::new(
                "permission",
                "The device is not in the selected tailnet.",
            ));
        }
        Ok(())
    }

    async fn read_routes(&self, id: &str) -> Result<Routes> {
        if self.provider == Provider::Tailscale {
            transport::json(self.request(Method::GET, &["device", id, "routes"])?).await
        } else {
            #[derive(Deserialize)]
            struct NodeResponse {
                node: HeadscaleDevice,
            }
            let result: NodeResponse =
                transport::json(self.request(Method::GET, &["node", id])?).await?;
            if result.node.id != id {
                return Err(AppError::new(
                    "response",
                    "The provider returned a different device.",
                ));
            }
            Ok(Routes {
                advertised: result.node.available_routes,
                approved: result.node.approved_routes,
            })
        }
    }

    pub async fn routes(&self, id: &str) -> Result<Routes> {
        self.verify_membership(id).await?;
        self.read_routes(id).await
    }

    pub async fn change_exit(&self, change: ExitChange) -> Result<Routes> {
        if !self.credential.allow_writes {
            return Err(AppError::new(
                "permission",
                "Enable confirmed writes for this credential in settings.",
            ));
        }
        self.verify_membership(&change.device).await?;
        let before = self.read_routes(&change.device).await?;
        let target = match change.subnet.as_deref() {
            Some(subnet) => subnet_patch(&before, &change.expected, subnet, change.enabled)?,
            None => exit_patch(&before, &change.expected, change.enabled)?,
        };
        let path = if self.provider == Provider::Tailscale {
            ["device", change.device.as_str(), "routes"]
        } else {
            ["node", change.device.as_str(), "approve_routes"]
        };
        let response = self
            .request(Method::POST, &path)?
            .json(&serde_json::json!({"routes": target}))
            .send()
            .await;
        transport::checked(response)?;
        let confirmed = self
            .read_routes(&change.device)
            .await
            .map_err(|_| unconfirmed())?;
        if !confirmed
            .approved
            .as_deref()
            .is_some_and(|value| routes_set(value) == routes_set(&target))
        {
            return Err(unconfirmed());
        }
        Ok(confirmed)
    }
}

fn display_name(primary: Option<String>, secondary: Option<String>, fallback: String) -> String {
    primary
        .filter(|name| !name.is_empty())
        .or(secondary.filter(|name| !name.is_empty()))
        .unwrap_or(fallback)
}

fn addresses(raw: Vec<String>) -> Vec<IpAddr> {
    raw.into_iter()
        .filter_map(|value| value.parse().ok())
        .collect()
}

fn valid_device_id(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

fn routes_set(routes: &[String]) -> BTreeSet<&str> {
    routes.iter().map(String::as_str).collect()
}

fn unconfirmed() -> AppError {
    AppError::new(
        "unknown_outcome",
        "The provider did not confirm the route change. Refresh the device before retrying.",
    )
}

fn subnet_patch(
    current: &Routes,
    expected: &[String],
    subnet: &str,
    enabled: bool,
) -> Result<Vec<String>> {
    let (Some(advertised), Some(approved)) = (&current.advertised, &current.approved) else {
        return Err(AppError::new(
            "unsupported",
            "This server did not return a complete route list.",
        ));
    };
    if routes_set(approved) != routes_set(expected) {
        return Err(AppError::http(409, None));
    }
    let valid = subnet.split_once('/').is_some_and(|(ip, prefix)| {
        match (ip.parse::<IpAddr>(), prefix.parse::<u8>()) {
            (Ok(IpAddr::V4(_)), Ok(prefix)) => (1..=32).contains(&prefix),
            (Ok(IpAddr::V6(_)), Ok(prefix)) => (1..=128).contains(&prefix),
            _ => false,
        }
    });
    if !valid || (enabled && !advertised.iter().any(|current| current == subnet)) {
        return Err(AppError::new(
            "validation",
            "Choose a subnet advertised by this device.",
        ));
    }
    let mut next = approved.clone();
    next.retain(|route| route != subnet);
    if enabled {
        next.push(subnet.to_owned());
    }
    Ok(next)
}

fn exit_patch(current: &Routes, expected: &[String], enabled: bool) -> Result<Vec<String>> {
    let (Some(advertised), Some(approved)) = (&current.advertised, &current.approved) else {
        return Err(AppError::new(
            "unsupported",
            "This server did not return a complete route list.",
        ));
    };
    // 服务端会替换完整路由列表。写前比对已批准项，并保留现有的所有非默认路由。
    if routes_set(approved) != routes_set(expected) {
        return Err(AppError::http(409, None));
    }
    let advertised_default: Vec<_> = advertised
        .iter()
        .filter(|route| EXIT_ROUTES.contains(&route.as_str()))
        .cloned()
        .collect();
    if enabled && advertised_default.is_empty() {
        return Err(AppError::new(
            "validation",
            "This device is not advertising an exit route.",
        ));
    }
    let mut result: Vec<_> = approved
        .iter()
        .filter(|route| !EXIT_ROUTES.contains(&route.as_str()))
        .cloned()
        .collect();
    if enabled {
        result.extend(advertised_default);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subnet_approval_keeps_exit_routes_and_rejects_unadvertised_destinations() {
        let routes = Routes {
            advertised: Some(vec!["192.0.2.0/24".into()]),
            approved: Some(vec!["0.0.0.0/0".into()]),
        };
        let expected = routes.approved.as_ref().unwrap();
        assert_eq!(
            subnet_patch(&routes, expected, "192.0.2.0/24", true).unwrap(),
            ["0.0.0.0/0", "192.0.2.0/24"]
        );
        assert!(subnet_patch(&routes, expected, "198.51.100.0/24", true).is_err());
        assert!(subnet_patch(&routes, expected, "0.0.0.0/0", false).is_err());
    }

    #[test]
    fn preserves_subnets_checks_concurrency_and_never_approves_unadvertised_exit_routes() {
        let current = Routes {
            advertised: Some(vec!["0.0.0.0/0".into(), "10.10.0.0/16".into()]),
            approved: Some(vec!["192.0.2.0/24".into(), "::/0".into()]),
        };
        let expected = current.approved.as_ref().unwrap();
        assert_eq!(
            exit_patch(&current, expected, true).unwrap(),
            ["192.0.2.0/24", "0.0.0.0/0"]
        );
        assert_eq!(
            exit_patch(&current, expected, false).unwrap(),
            ["192.0.2.0/24"]
        );
        assert_eq!(
            exit_patch(&current, &[], false).unwrap_err().kind,
            "conflict"
        );
        assert_eq!(
            exit_patch(
                &Routes {
                    advertised: None,
                    ..current
                },
                &[],
                false
            )
            .unwrap_err()
            .kind,
            "unsupported"
        );
    }
}
