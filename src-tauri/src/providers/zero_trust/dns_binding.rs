use serde_json::{Value, json};

use super::{lifecycle::MUTATION, routes::normalized_hostname, *};
use crate::providers::cloudflare::DnsRecord;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TunnelBinding {
    hostname: String,
    target: String,
    zone: String,
    ingress_confirmed: Option<bool>,
    state: BindingState,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
enum BindingState {
    Missing,
    Conflict,
    Bound {
        id: String,
        proxied: Option<bool>,
        revision: Option<String>,
    },
}

#[derive(Deserialize)]
#[serde(
    tag = "operation",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BindingChange {
    Create { allow_without_ingress: bool },
    EnableProxy { record: String, revision: String },
    Remove { record: String, revision: String },
}

fn host_in_zone(host: &str, zone: &str) -> bool {
    host == zone
        || host
            .strip_suffix(zone)
            .is_some_and(|prefix| prefix.ends_with('.'))
}

fn stale() -> AppError {
    AppError::new(
        "conflict",
        "The DNS record changed. Check this binding again.",
    )
}

fn unknown() -> AppError {
    AppError::new(
        "unknown_outcome",
        "Cloudflare did not confirm the tunnel DNS change. Check the binding before trying again.",
    )
}

fn classify_records(rows: Vec<DnsRecord>, hostname: &str, target: &str) -> Result<BindingState> {
    if rows.iter().any(|row| {
        !row.name
            .trim_end_matches('.')
            .eq_ignore_ascii_case(hostname)
    }) {
        return Err(AppError::new(
            "response",
            "Cloudflare did not return an exact DNS result.",
        ));
    }
    let mut blocking = rows
        .into_iter()
        .filter(|row| matches!(row.kind.as_str(), "A" | "AAAA" | "CNAME" | "NS"));
    let Some(row) = blocking.next() else {
        return Ok(BindingState::Missing);
    };
    if blocking.next().is_some()
        || row.kind != "CNAME"
        || !row
            .content
            .as_deref()
            .is_some_and(|content| content.trim_end_matches('.').eq_ignore_ascii_case(target))
    {
        return Ok(BindingState::Conflict);
    }
    Ok(BindingState::Bound {
        id: row.id,
        proxied: row.proxied,
        revision: row.modified_on,
    })
}

impl Cloudflare<'_> {
    async fn binding_records(
        &self,
        zone: &str,
        hostname: &str,
        target: &str,
    ) -> Result<BindingState> {
        const LIMIT: usize = 50;
        let request = self
            .request(Method::GET, &["zones", zone, "dns_records"])?
            .query(&[("name.exact", hostname), ("page", "1"), ("per_page", "50")]);
        let data: Page<DnsRecord> = transport::cloudflare_page(request).await?;
        if data.total_pages.is_some_and(|count| count > 1) || data.items.len() >= LIMIT {
            return Err(AppError::new(
                "response",
                "Cloudflare did not return a complete DNS result.",
            ));
        }
        classify_records(data.items, hostname, target)
    }

    pub async fn tunnel_dns_binding(
        &self,
        tunnel: &str,
        zone: &str,
        hostname: &str,
    ) -> Result<TunnelBinding> {
        let host = normalized_hostname(hostname)?;
        let account_zone = self
            .owned_zone(zone)
            .await?
            .name
            .trim_end_matches('.')
            .to_ascii_lowercase();
        if !host_in_zone(&host, &account_zone) {
            return Err(AppError::new(
                "validation",
                "Enter a full domain name inside this zone.",
            ));
        }
        let info = self.verified_tunnel(tunnel).await?;
        let target = format!("{tunnel}.cfargotunnel.com");
        let (state, ingress_confirmed) = join(self.binding_records(zone, &host, &target), async {
            if info.config_src.as_deref() == Some("cloudflare") {
                self.ingress(tunnel).await.ok().map(|rows| {
                    rows.iter().any(|row| {
                        row.hostname
                            .trim_end_matches('.')
                            .eq_ignore_ascii_case(&host)
                    })
                })
            } else {
                None
            }
        })
        .await;
        Ok(TunnelBinding {
            hostname: host,
            zone: account_zone,
            target,
            ingress_confirmed,
            state: state?,
        })
    }

    pub async fn tunnel_change_binding(
        &self,
        tunnel: &str,
        zone: &str,
        hostname: &str,
        change: BindingChange,
    ) -> Result<()> {
        self.require_write()?;
        let _guard = MUTATION.lock().await;
        let info = self.tunnel_dns_binding(tunnel, zone, hostname).await?;
        let dns = &["zones", zone, "dns_records"];
        let removal = matches!(change, BindingChange::Remove { .. });
        let request = match change {
            BindingChange::Create {
                allow_without_ingress,
            } => {
                if !matches!(info.state, BindingState::Missing) {
                    return Err(stale());
                }
                if info.ingress_confirmed != Some(true) && !allow_without_ingress {
                    return Err(AppError::new(
                        "conflict",
                        "The hostname mapping could not be verified. Check the tunnel ingress before publishing DNS.",
                    ));
                }
                // Cloudflare publishes a proxied CNAME in the same account. This does not modify ingress or Access.
                self.request(Method::POST, dns)?.json(&json!({"name":info.hostname,"content":info.target,"type":"CNAME","ttl":1,"proxied":true}))
            }
            BindingChange::EnableProxy {
                ref record,
                ref revision,
            }
            | BindingChange::Remove {
                ref record,
                ref revision,
            } => {
                let BindingState::Bound {
                    ref id,
                    revision: Some(ref current),
                    ..
                } = info.state
                else {
                    return Err(stale());
                };
                if id != record
                    || revision.is_empty()
                    || revision != current
                    || id.len() != 32
                    || !id.bytes().all(|ch| ch.is_ascii_hexdigit())
                {
                    return Err(stale());
                }
                let path = &[dns[0], dns[1], dns[2], id];
                if removal {
                    self.request(Method::DELETE, path)?
                } else {
                    self.request(Method::PATCH, path)?
                        .json(&json!({"proxied":true,"ttl":1}))
                }
            }
        };
        let outcome = transport::cloudflare::<Value>(request).await;
        if let Err(error) = outcome
            && error
                .status
                .is_some_and(|status| (400..500).contains(&status) && !(removal && status == 404))
        {
            return Err(error);
        }
        let status = self
            .binding_records(zone, &info.hostname, &info.target)
            .await
            .map_err(|_| unknown())?;
        match (change, status) {
            (BindingChange::Remove { .. }, BindingState::Missing)
            | (
                BindingChange::Create { .. },
                BindingState::Bound {
                    proxied: Some(true),
                    ..
                },
            ) => Ok(()),
            (
                BindingChange::EnableProxy { record, .. },
                BindingState::Bound {
                    id,
                    proxied: Some(true),
                    ..
                },
            ) if record == id => Ok(()),
            _ => Err(unknown()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_the_exact_tunnel_alias_and_dns_zone() {
        assert!(host_in_zone("app.example.com", "example.com"));
        assert!(!host_in_zone("notexample.com", "example.com"));
        let row = |kind: &str, target: &str| {
            serde_json::from_value(json!({"id":"test-id","name":"APP.example.com.","type":kind,"content":target,"ttl":1,"proxied":true})).unwrap()
        };
        let classify =
            |rows| classify_records(rows, "app.example.com", "fixture.cfargotunnel.com").unwrap();
        assert!(matches!(
            classify(vec![row("TXT", "unrelated")]),
            BindingState::Missing
        ));
        assert!(matches!(
            classify(vec![row("CNAME", "FIXTURE.cfargotunnel.com.")]),
            BindingState::Bound {
                proxied: Some(true),
                ..
            }
        ));
        assert!(matches!(
            classify(vec![row("CNAME", "unknown.cfargotunnel.com")]),
            BindingState::Conflict
        ));
        assert!(matches!(
            classify(vec![
                row("CNAME", "fixture.cfargotunnel.com"),
                row("A", "192.0.2.1")
            ]),
            BindingState::Conflict
        ));
    }
}
