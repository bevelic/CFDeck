use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};
use uuid::Uuid;

use super::*;

const PREVIEW_TTL: Duration = Duration::from_secs(120);
const PREVIEW_LIMIT: usize = 64;
static PREVIEWS: LazyLock<Mutex<HashMap<Uuid, Pending>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
pub(super) static MUTATION: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Impact {
    name: String,
    status: Option<String>,
    config_source: Option<String>,
    connectors: Option<usize>,
    cidr_routes: Option<bool>,
    hostname_routes: Option<bool>,
    public_hostnames: Option<Vec<String>>,
    dns_aliases: Vec<String>,
    dns_partial: bool,
    access_candidates: Vec<String>,
    access_partial: bool,
}

impl Impact {
    fn eligible(&self) -> bool {
        matches!(self.status.as_deref(), Some("down" | "inactive"))
            && self.connectors == Some(0)
            && self.cidr_routes == Some(false)
            && self.hostname_routes == Some(false)
    }
}

struct Pending {
    issued: Instant,
    profile: String,
    account: String,
    tunnel: String,
    impact: Impact,
}

impl Pending {
    fn matches(&self, profile: &str, account: &str, tunnel: &str) -> bool {
        self.issued.elapsed() < PREVIEW_TTL
            && self.profile == profile
            && self.account == account
            && self.tunnel == tunnel
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletePreview {
    confirmation: Option<String>,
    checked_at: u64,
    account: String,
    impact: Impact,
}

#[derive(Deserialize)]
struct Deleted {
    id: String,
    deleted_at: Option<String>,
}

fn is_deleted(result: &Deleted, tunnel: &str) -> bool {
    result.id == tunnel
        && result
            .deleted_at
            .as_deref()
            .is_some_and(|date| !date.is_empty())
}

fn stale() -> AppError {
    AppError::new(
        "conflict",
        "Tunnel state changed or the preview expired. Check again.",
    )
}

fn unknown_delete() -> AppError {
    AppError::new(
        "unknown_outcome",
        "Cloudflare did not confirm deletion. Check the result before trying again.",
    )
}

fn hostname_matches(pattern: &str, host: &str) -> bool {
    let pattern = pattern.trim_end_matches('.').to_ascii_lowercase();
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    !host.is_empty()
        && (host == pattern
            || pattern.strip_prefix("*.").is_some_and(|suffix| {
                host.strip_suffix(suffix)
                    .is_some_and(|prefix| prefix.len() > 1 && prefix.ends_with('.'))
            }))
}

fn alias_target_matches(actual: Option<&str>, expected: &str) -> bool {
    actual.is_some_and(|host| host.trim_end_matches('.').eq_ignore_ascii_case(expected))
}

fn require_exact_name(raw: &str) -> Result<&str> {
    let name = raw.trim();
    if name.is_empty() || name.len() > 128 || name.chars().any(char::is_control) {
        return Err(AppError::new(
            "validation",
            "Enter a tunnel name of up to 128 bytes.",
        ));
    }
    Ok(name)
}

impl Cloudflare<'_> {
    pub(super) fn tunnel_request(
        &self,
        method: Method,
        tunnel: &str,
        extra: &[&str],
    ) -> Result<reqwest::RequestBuilder> {
        // Only canonical, exact IDs reach mutations or confirmation reads.
        if !Uuid::parse_str(tunnel).is_ok_and(|id| id.to_string() == tunnel) {
            return Err(AppError::new(
                "validation",
                "Invalid Zero Trust resource identifier.",
            ));
        }
        self.request(
            method,
            &[
                &["accounts", self.account_id(), "cfd_tunnel", tunnel][..],
                extra,
            ]
            .concat(),
        )
    }

    pub(super) async fn verified_tunnel(&self, tunnel: &str) -> Result<Tunnel> {
        let result: Tunnel =
            transport::cloudflare(self.tunnel_request(Method::GET, tunnel, &[])?).await?;
        if result.id != tunnel
            || result
                .tun_type
                .as_deref()
                .is_some_and(|kind| kind != "cfd_tunnel")
            || result
                .account_tag
                .as_deref()
                .is_some_and(|account| account != self.account_id())
        {
            return Err(AppError::new(
                "response",
                "Cloudflare did not confirm the selected tunnel.",
            ));
        }
        Ok(result)
    }

    async fn has_route(&self, tunnel: &str, family: &[&str]) -> Result<bool> {
        let request = self
            .request(
                Method::GET,
                &[&["accounts", self.account_id()][..], family].concat(),
            )?
            .query(&[
                ("tunnel_id", tunnel),
                ("is_deleted", "false"),
                ("page", "1"),
                ("per_page", "1"),
            ]);
        // Deletion only needs a provably empty first page, not a full route enumeration.
        let data = transport::cloudflare_page::<Value>(request).await?;
        Ok(!data.items.is_empty() || data.total_pages.is_some_and(|pages| pages > 1))
    }

    async fn impact(&self, tunnel: &str) -> Result<Impact> {
        let target = self.verified_tunnel(tunnel).await?;
        let ((connectors, cidr), (hostname, (public, (dns_aliases, dns_partial)))) = join(
            join(
                transport::cloudflare::<Vec<Connector>>(self.tunnel_request(
                    Method::GET,
                    tunnel,
                    &["connections"],
                )?),
                self.has_route(tunnel, &["teamnet", "routes"]),
            ),
            join(
                self.has_route(tunnel, &["zerotrust", "routes", "hostname"]),
                join(
                    async {
                        if target.config_src.as_deref() == Some("cloudflare") {
                            self.ingress(tunnel).await.ok().map(|rules| {
                                let mut names: Vec<_> =
                                    rules.into_iter().map(|rule| rule.hostname).collect();
                                names.sort_unstable();
                                names.dedup();
                                names
                            })
                        } else {
                            None
                        }
                    },
                    self.tunnel_dns_aliases(tunnel),
                ),
            ),
        )
        .await;
        let known_hosts: Vec<_> = public
            .iter()
            .flatten()
            .chain(dns_aliases.iter())
            .map(String::as_str)
            .collect();
        let (access_candidates, access_partial) = self.tunnel_access_candidates(&known_hosts).await;
        Ok(Impact {
            name: target.name,
            status: target.status,
            config_source: target.config_src,
            connectors: connectors.ok().map(|data| data.len()),
            cidr_routes: cidr.ok(),
            hostname_routes: hostname.ok(),
            public_hostnames: public,
            dns_aliases,
            dns_partial,
            access_candidates,
            access_partial,
        })
    }

    async fn tunnel_dns_aliases(&self, tunnel: &str) -> (Vec<String>, bool) {
        const MAX_ZONES: usize = 8;
        let Ok(zones) = self.zones(1).await else {
            return (Vec::new(), true);
        };
        let mut partial =
            zones.items.len() > MAX_ZONES || zones.total_pages.is_some_and(|count| count > 1);
        let target = format!("{tunnel}.cfargotunnel.com");
        let work = zones.items.iter().take(MAX_ZONES).map(|zone| async {
            let request = self
                .request(Method::GET, &["zones", &zone.id, "dns_records"])?
                .query(&[
                    ("type", "CNAME"),
                    ("content.exact", target.as_str()),
                    ("page", "1"),
                    ("per_page", "50"),
                ]);
            transport::cloudflare_page::<super::super::cloudflare::DnsRecord>(request).await
        });
        let mut aliases = Vec::new();
        for result in futures_util::future::join_all(work).await {
            match result {
                Ok(page) => {
                    partial |= page
                        .total_pages
                        .map_or(page.items.len() >= 50, |count| count > 1);
                    aliases.extend(
                        page.items
                            .into_iter()
                            .filter(|record| {
                                record.kind == "CNAME"
                                    && alias_target_matches(record.content.as_deref(), &target)
                            })
                            .map(|record| record.name),
                    );
                }
                Err(_) => partial = true,
            }
        }
        aliases.sort_unstable();
        aliases.dedup();
        (aliases, partial)
    }

    async fn tunnel_access_candidates(&self, hosts: &[&str]) -> (Vec<String>, bool) {
        if hosts.is_empty() {
            return (Vec::new(), true);
        }
        let Ok(page) = self.access_apps(1).await else {
            return (Vec::new(), true);
        };
        let partial = page.total_pages.is_none_or(|pages| pages > 1);
        let mut apps: Vec<_> = page
            .items
            .into_iter()
            .filter_map(|app| {
                app.domain
                    .iter()
                    .chain(app.self_hosted_domains.iter().flatten())
                    .any(|domain| {
                        let candidate = domain
                            .trim_start_matches("https://")
                            .trim_start_matches("http://")
                            .split('/')
                            .next()
                            .unwrap_or_default();
                        hosts.iter().any(|host| {
                            hostname_matches(candidate, host) || hostname_matches(host, candidate)
                        })
                    })
                    .then(|| app.name.filter(|name| !name.is_empty()).unwrap_or(app.id))
            })
            .collect();
        apps.sort_unstable();
        apps.dedup();
        (apps, partial)
    }

    pub async fn tunnel_delete_preview(
        &self,
        profile: &str,
        tunnel: &str,
    ) -> Result<DeletePreview> {
        let impact = self.impact(tunnel).await?;
        let account = self.account_id().to_owned();
        let confirmation = if impact.eligible() && self.require_write().is_ok() {
            let mut previews = PREVIEWS.lock().map_err(|_| AppError::internal())?;
            previews.retain(|_, pending| {
                pending.issued.elapsed() < PREVIEW_TTL
                    && !(pending.profile == profile && pending.tunnel == tunnel)
            });
            if previews.len() >= PREVIEW_LIMIT {
                return Err(AppError::new(
                    "busy",
                    "Too many tunnel previews are open. Try again in two minutes.",
                ));
            }
            let token = Uuid::new_v4();
            previews.insert(
                token,
                Pending {
                    issued: Instant::now(),
                    profile: profile.to_owned(),
                    account: account.clone(),
                    tunnel: tunnel.to_owned(),
                    impact: impact.clone(),
                },
            );
            Some(token.to_string())
        } else {
            None
        };
        Ok(DeletePreview {
            confirmation,
            checked_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            account,
            impact,
        })
    }

    pub async fn tunnel_deleted(&self, tunnel: &str) -> Result<bool> {
        let _ = self.tunnel_request(Method::GET, tunnel, &[])?;
        let request = self
            .request(Method::GET, &["accounts", self.account_id(), "cfd_tunnel"])?
            .query(&[("uuid", tunnel), ("is_deleted", "true")]);
        let data: Vec<Deleted> = transport::cloudflare(request).await?;
        Ok(data.iter().any(|item| is_deleted(item, tunnel)))
    }

    pub async fn tunnel_delete(
        &self,
        profile: &str,
        tunnel: &str,
        confirmation: Uuid,
        acknowledge: bool,
    ) -> Result<()> {
        self.require_write()?;
        if !acknowledge {
            return Err(AppError::new(
                "validation",
                "Confirm the public traffic impact before deleting.",
            ));
        }
        let _guard = MUTATION
            .try_lock()
            .map_err(|_| AppError::new("busy", "Another tunnel change is in progress."))?;
        let pending = {
            let mut previews = PREVIEWS.lock().map_err(|_| AppError::internal())?;
            if !previews
                .get(&confirmation)
                .is_some_and(|pending| pending.matches(profile, self.account_id(), tunnel))
            {
                return Err(stale());
            }
            previews.remove(&confirmation).ok_or_else(stale)?
        };
        let current = self.impact(tunnel).await?;
        if pending.issued.elapsed() >= PREVIEW_TTL
            || !current.eligible()
            || current != pending.impact
        {
            return Err(stale());
        }

        let response =
            transport::cloudflare::<Deleted>(self.tunnel_request(Method::DELETE, tunnel, &[])?)
                .await;
        match response {
            Err(error) if matches!(error.status, Some(401 | 403 | 409 | 412 | 429)) => {
                return Err(error);
            }
            _ => {}
        }
        // 404、超时和返回体异常都不代表删除成功。始终按 UUID 正向回读，不自动重发 DELETE。
        if self.tunnel_deleted(tunnel).await.unwrap_or(false) {
            return Ok(());
        }
        match response {
            Err(error)
                if error
                    .status
                    .is_some_and(|status| (400..500).contains(&status) && status != 404) =>
            {
                Err(error)
            }
            Ok(result) if is_deleted(&result, tunnel) => Err(unknown_delete()),
            _ => Err(unknown_delete()),
        }
    }

    pub async fn tunnel_create(&self, name: &str) -> Result<Tunnel> {
        self.require_write()?;
        let name = require_exact_name(name)?;
        let _guard = MUTATION
            .try_lock()
            .map_err(|_| AppError::new("busy", "Another tunnel change is in progress."))?;
        let request = self
            .request(Method::POST, &["accounts", self.account_id(), "cfd_tunnel"])?
            .json(&json!({"name": name, "config_src": "cloudflare"}));
        let result: Tunnel = transport::cloudflare(request)
            .await
            .map_err(tunnel_write_error)?;
        let observed = self
            .verified_tunnel(&result.id)
            .await
            .map_err(tunnel_write_error)?;
        if observed.name != name || observed.config_src.as_deref() != Some("cloudflare") {
            return Err(unconfirmed_change());
        }
        Ok(observed)
    }

    pub async fn tunnel_rename(&self, tunnel: &str, previous: &str, name: &str) -> Result<Tunnel> {
        self.require_write()?;
        let name = require_exact_name(name)?;
        let _guard = MUTATION
            .try_lock()
            .map_err(|_| AppError::new("busy", "Another tunnel change is in progress."))?;
        if self.verified_tunnel(tunnel).await?.name != previous || previous == name {
            return Err(AppError::http(409, None));
        }
        let request = self
            .tunnel_request(Method::PATCH, tunnel, &[])?
            .json(&json!({"name": name}));
        transport::cloudflare::<Tunnel>(request)
            .await
            .map_err(tunnel_write_error)?;
        let observed = self
            .verified_tunnel(tunnel)
            .await
            .map_err(tunnel_write_error)?;
        if observed.name != name {
            return Err(unconfirmed_change());
        }
        Ok(observed)
    }

    pub async fn tunnel_private_routes(&self, tunnel: &str, page: u32) -> Result<PrivateRoutes> {
        self.verified_tunnel(tunnel).await?;
        let request = |family: &[&str]| {
            let request = self
                .request(
                    Method::GET,
                    &[&["accounts", self.account_id()][..], family].concat(),
                )?
                .query(&[("tunnel_id", tunnel), ("is_deleted", "false")]);
            paginate(request, page)
        };
        let (cidr, hostnames) = join(
            transport::cloudflare_page(request(&["teamnet", "routes"])?),
            transport::cloudflare_page(request(&["zerotrust", "routes", "hostname"])?),
        )
        .await;
        Ok(PrivateRoutes {
            cidr: cidr?,
            hostnames: hostnames?,
        })
    }
}

fn unconfirmed_change() -> AppError {
    AppError::new(
        "unknown_outcome",
        "Cloudflare did not confirm the tunnel change. Refresh before trying again.",
    )
}

fn tunnel_write_error(error: AppError) -> AppError {
    if error.status.is_some_and(|status| status >= 500)
        || matches!(error.kind, "network" | "timeout" | "response")
    {
        unconfirmed_change()
    } else {
        error
    }
}

#[derive(Serialize)]
pub struct PrivateRoutes {
    cidr: Page<Route>,
    hostnames: Page<Route>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Route {
    pub(super) id: String,
    pub(super) network: Option<String>,
    pub(super) hostname: Option<String>,
    pub(super) virtual_network_id: Option<String>,
    pub(super) comment: Option<String>,
    #[serde(skip_serializing)]
    pub(super) tunnel_id: Option<String>,
    #[serde(skip_serializing)]
    pub(super) deleted_at: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offline() -> Impact {
        Impact {
            name: "fixture".to_owned(),
            status: Some("down".to_owned()),
            config_source: Some("local".to_owned()),
            connectors: Some(0),
            cidr_routes: Some(false),
            hostname_routes: Some(false),
            public_hostnames: None,
            dns_aliases: Vec::new(),
            dns_partial: true,
            access_candidates: Vec::new(),
            access_partial: true,
        }
    }

    #[test]
    fn access_candidates_respect_hostname_boundaries() {
        assert!(hostname_matches("*.Example.NET", "host.example.net."));
        assert!(!hostname_matches("*.example.net", "badexample.net"));
        assert!(!hostname_matches("*.example.net", "example.net"));
    }

    #[test]
    fn dns_alias_requires_the_actual_target() {
        let expected = "example.cfargotunnel.com";
        assert!(alias_target_matches(
            Some("EXAMPLE.cfargotunnel.com."),
            expected
        ));
        assert!(!alias_target_matches(
            Some("another.cfargotunnel.com"),
            expected
        ));
        assert!(!alias_target_matches(
            Some("example.cfargotunnel.com.example"),
            expected
        ));
        assert!(!alias_target_matches(None, expected));
    }

    #[test]
    fn only_confirmed_inactive_and_unrouted_tunnels_are_eligible() {
        assert!(offline().eligible());
        for state in [
            Impact {
                status: None,
                ..offline()
            },
            Impact {
                status: Some("degraded".to_owned()),
                ..offline()
            },
            Impact {
                connectors: None,
                ..offline()
            },
            Impact {
                connectors: Some(1),
                ..offline()
            },
            Impact {
                cidr_routes: Some(true),
                ..offline()
            },
            Impact {
                hostname_routes: None,
                ..offline()
            },
        ] {
            assert!(!state.eligible(), "{state:?}");
        }
    }

    #[test]
    fn preview_is_bound_to_target_and_expires() {
        let mut pending = Pending {
            issued: Instant::now(),
            profile: "p".to_owned(),
            account: "a".to_owned(),
            tunnel: "t".to_owned(),
            impact: offline(),
        };
        assert!(pending.matches("p", "a", "t"));
        assert!(!pending.matches("other", "a", "t"));
        assert!(!pending.matches("p", "other", "t"));
        assert!(!pending.matches("p", "a", "other"));
        pending.issued -= PREVIEW_TTL;
        assert!(!pending.matches("p", "a", "t"));
    }

    #[test]
    fn deletion_requires_exact_id_and_a_timestamp() {
        let mut item = Deleted {
            id: "old".to_owned(),
            deleted_at: Some("2026-12-07T12:00:00Z".to_owned()),
        };
        assert!(!is_deleted(&item, "new"));
        assert!(is_deleted(&item, "old"));
        item.deleted_at = None;
        assert!(!is_deleted(&item, "old"));
    }

    #[test]
    fn reconciles_an_uncertain_delete_without_other_writes_or_retries() {
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
            sync::{
                Arc,
                atomic::{AtomicBool, Ordering},
            },
            thread,
        };

        const TUNNEL: &str = "a4a8e3ed-31ed-46b4-ad68-7c58929dddb7";
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let origin = Url::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let finished = stop.clone();
        let server = thread::spawn(move || {
            let mut requests = Vec::new();
            let mut deleted = false;
            let deadline = Instant::now() + Duration::from_secs(15);
            while !finished.load(Ordering::Relaxed) && Instant::now() < deadline {
                let mut socket = match listener.accept() {
                    Ok((socket, _)) => socket,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(error) => panic!("{error}"),
                };
                // Winsock may inherit the listener's nonblocking mode on the accepted socket.
                socket.set_nonblocking(false).unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut reader = BufReader::new(&mut socket);
                let mut position = String::new();
                reader.read_line(&mut position).unwrap();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                }
                let parts: Vec<_> = position.split_whitespace().collect();
                let (method, target) = (parts[0], parts[1]);
                let (path, query) = target.split_once('?').unwrap_or((target, ""));
                let (status, result) = if method == "DELETE" {
                    assert_eq!(
                        path,
                        format!("/client/v4/accounts/fixture/cfd_tunnel/{TUNNEL}")
                    );
                    assert!(!deleted);
                    deleted = true;
                    ("502 Bad Gateway", Value::Null)
                } else if path == "/client/v4/zones" {
                    assert_eq!(method, "GET");
                    ("403 Forbidden", Value::Null)
                } else {
                    assert_eq!(method, "GET");
                    let result = if path.ends_with("/cfd_tunnel") {
                        assert!(
                            query.contains(&format!("uuid={TUNNEL}"))
                                && query.contains("is_deleted=true")
                        );
                        assert!(deleted);
                        json!([{"id":TUNNEL,"deleted_at":"2026-12-07T12:00:00Z"}])
                    } else if path.ends_with(TUNNEL) {
                        json!({"id":TUNNEL,"name":"fixture","account_tag":"fixture","status":"down","config_src":"local"})
                    } else if path.ends_with("/connections") {
                        json!([])
                    } else {
                        assert!(
                            path.ends_with("/teamnet/routes")
                                || path.ends_with("/zerotrust/routes/hostname")
                        );
                        assert!(
                            query.contains(&format!("tunnel_id={TUNNEL}"))
                                && query.contains("is_deleted=false")
                        );
                        json!([])
                    };
                    ("200 OK", result)
                };
                requests.push(position);
                let body = json!({"success": status == "200 OK", "result": result}).to_string();
                write!(socket, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
            requests
        });
        let credential = crate::core::profile::Credential {
            secret: "test-only".to_owned(),
            resource: "fixture".to_owned(),
            origin: None,
            key_id: None,
            bucket: None,
            allow_writes: true,
        };
        let cloudflare = Cloudflare::fixture(origin, &credential);
        tauri::async_runtime::block_on(async {
            let preview = cloudflare
                .tunnel_delete_preview("local-profile", TUNNEL)
                .await
                .unwrap();
            let confirmation = Uuid::parse_str(&preview.confirmation.unwrap()).unwrap();
            assert!(
                cloudflare
                    .tunnel_delete("other-profile", TUNNEL, confirmation, true)
                    .await
                    .is_err()
            );
            cloudflare
                .tunnel_delete("local-profile", TUNNEL, confirmation, true)
                .await
                .unwrap();
            assert!(
                cloudflare
                    .tunnel_delete("local-profile", TUNNEL, confirmation, true)
                    .await
                    .is_err()
            );
        });
        stop.store(true, Ordering::Relaxed);
        let requests = server.join().unwrap();
        assert_eq!(requests.len(), 12);
        assert_eq!(
            requests
                .iter()
                .filter(|line| line.starts_with("DELETE"))
                .count(),
            1
        );
    }
}
