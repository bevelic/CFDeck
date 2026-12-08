use std::time::Duration;

use futures_util::{StreamExt, future::join, stream};
use reqwest::Method;
use serde::Serialize;

use super::{
    cloudflare::{Cloudflare, DnsRecord, Zone, validate_id},
    zero_trust::{TunnelMatch, TunnelMatches},
};
use crate::core::{
    error::{AppError, Result},
    profile::{CloudflareProduct, Profile},
    transport,
    vault::Vault,
};

const PROFILES: usize = 8;
const ZONE_PAGES: u32 = 3;
const RECORD_ZONES: usize = 10;
const MAX_HITS: usize = 40;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(6);
static ACTIVE_SEARCH: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    hits: Vec<Hit>,
    tunnel_hits: Vec<TunnelHit>,
    tunnel_profiles: usize,
    tunnel_ingress: usize,
    profiles: usize,
    record_zones: usize,
    partial: bool,
    failed: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Hit {
    profile_id: String,
    profile_name: String,
    zone: Zone,
    record_id: Option<String>,
    name: String,
    record_type: Option<String>,
    #[serde(skip)]
    score: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TunnelHit {
    profile_id: String,
    profile_name: String,
    #[serde(flatten)]
    detail: TunnelMatch,
}

#[derive(Default)]
struct ProfileResult {
    hits: Vec<Hit>,
    record_zones: usize,
    partial: bool,
    failed: usize,
}

// 精确匹配与连续字串排在前面，其余允许按顺序跳过字符。
fn score(query: &str, name: &str) -> Option<usize> {
    let name = name.to_ascii_lowercase();
    if query == name {
        return Some(0);
    }
    if let Some(offset) = name.find(query) {
        return Some(1 + offset);
    }
    let mut need = query.bytes();
    let mut next = need.next();
    for byte in name.bytes() {
        if next == Some(byte) {
            next = need.next();
            if next.is_none() {
                return Some(300 + name.len());
            }
        }
    }
    None
}

fn validate_query(raw: &str) -> Result<String> {
    let query = raw.trim().to_ascii_lowercase();
    if !(3..=126).contains(&query.len())
        || query
            .bytes()
            .any(|b| !b.is_ascii_alphanumeric() && !matches!(b, b'.' | b':' | b'-' | b'_' | b'*'))
    {
        return Err(AppError::new(
            "validation",
            "Enter at least 3 characters from a DNS name or address.",
        ));
    }
    Ok(query)
}

fn prioritized_zones<'a>(query: &str, zones: &'a [Zone]) -> Vec<&'a Zone> {
    let mut candidates: Vec<_> = zones.iter().collect();
    candidates.sort_by_key(|zone| {
        let name = zone.name.to_ascii_lowercase();
        let suffix = query == name
            || query
                .strip_suffix(&name)
                .is_some_and(|prefix| prefix.ends_with('.'));
        if suffix {
            (0, usize::MAX - name.len())
        } else {
            (1, score(query, &name).unwrap_or(usize::MAX))
        }
    });
    candidates
}

async fn provider(profile: &Profile, query: &str, include_records: bool) -> ProfileResult {
    let mut result = ProfileResult::default();
    if profile
        .cloudflare_credential(CloudflareProduct::Domains)
        .is_none()
    {
        return result;
    }
    let Ok(client) = Cloudflare::for_product(profile, CloudflareProduct::Domains) else {
        result.failed += 1;
        return result;
    };

    let mut zones = Vec::new();
    for page in 1..=ZONE_PAGES {
        let response = async {
            let request = client
                .request(Method::GET, &["zones"])?
                .query(&[
                    ("account.id", client.account_id()),
                    ("order", "name"),
                    ("direction", "asc"),
                ])
                .query(&[("page", page), ("per_page", 50)])
                .timeout(REQUEST_TIMEOUT);
            transport::cloudflare_page::<Zone>(request).await
        }
        .await;
        let Ok(response) = response else {
            result.failed += 1;
            break;
        };
        let more = response
            .total_pages
            .map_or_else(|| response.items.len() == 50, |last| page < last);
        zones.extend(response.items);
        if !more {
            break;
        }
        if page == ZONE_PAGES {
            result.partial = true;
        }
    }

    for zone in &zones {
        if let Some(value) = score(query, &zone.name) {
            result.hits.push(hit(profile, zone, None, value));
        }
    }
    if !include_records {
        return result;
    }

    let mut candidates = prioritized_zones(query, &zones);
    result.partial |= candidates.len() > RECORD_ZONES;
    candidates.truncate(RECORD_ZONES);
    let candidates: Vec<Zone> = candidates.into_iter().cloned().collect();
    let mut pending = stream::iter(candidates)
        .map(|zone| {
            let cloudflare = &client;
            async move {
                validate_id(&zone.id)?;
                // zone 来自同一次带 account.id 的列表。此端点的 search 仅用于交互式查询。
                let request = cloudflare
                    .request(Method::GET, &["zones", &zone.id, "dns_records"])?
                    .query(&[("search", query)])
                    .query(&[("per_page", 20)])
                    .timeout(REQUEST_TIMEOUT);
                transport::cloudflare_page::<DnsRecord>(request)
                    .await
                    .map(|data| (zone, data))
            }
        })
        .buffer_unordered(4);
    while let Some(response) = pending.next().await {
        let Ok((zone, response)) = response else {
            result.failed += 1;
            continue;
        };
        result.record_zones += 1;
        result.partial |= response
            .total_pages
            .map_or_else(|| response.items.len() == 20, |pages| pages > 1);
        result.hits.extend(response.items.iter().map(|record| {
            hit(
                profile,
                &zone,
                Some(record),
                5 + score(query, &record.name).unwrap_or(500),
            )
        }));
    }
    result
}

fn hit(profile: &Profile, zone: &Zone, record: Option<&DnsRecord>, score: usize) -> Hit {
    Hit {
        profile_id: profile.id.clone(),
        profile_name: profile.name.clone(),
        zone: zone.clone(),
        record_id: record.map(|item| item.id.clone()),
        name: record.map_or_else(|| zone.name.clone(), |item| item.name.clone()),
        record_type: record.map(|item| item.kind.clone()),
        score,
    }
}

pub async fn search(
    vault: &Vault,
    raw: &str,
    include_records: bool,
    include_tunnels: bool,
) -> Result<SearchResult> {
    let query = validate_query(raw)?;
    let _permit = ACTIVE_SEARCH
        .try_acquire()
        .map_err(|_| AppError::new("busy", "Another account search is still running."))?;
    let all: Vec<_> = vault
        .profiles()?
        .into_iter()
        .filter(|profile| {
            profile.has_cloudflare_product(CloudflareProduct::Domains)
                || include_tunnels && profile.has_cloudflare_product(CloudflareProduct::Tunnel)
        })
        .collect();
    let profiles: Vec<_> = all
        .iter()
        .take(PROFILES)
        .map(|summary| vault.profile(&summary.id))
        .collect::<Result<_>>()?;
    let mut result = SearchResult {
        partial: profiles.len() < all.len(),
        profiles: profiles.len(),
        hits: Vec::new(),
        record_zones: 0,
        tunnel_hits: Vec::new(),
        tunnel_profiles: 0,
        tunnel_ingress: 0,
        failed: 0,
    };

    {
        let mut batch = stream::iter(profiles)
            .map(|profile| {
                let query = &query;
                async move {
                    let (dns, tunnels) = join(provider(&profile, query, include_records), async {
                        if !include_tunnels {
                            return TunnelMatches::default();
                        }
                        if profile
                            .cloudflare_credential(CloudflareProduct::Tunnel)
                            .is_some()
                        {
                            match Cloudflare::for_product(&profile, CloudflareProduct::Tunnel) {
                                Ok(cf) => cf.search_tunnels(query, score).await,
                                Err(_) => TunnelMatches {
                                    failed: 1,
                                    ..TunnelMatches::default()
                                },
                            }
                        } else {
                            TunnelMatches::default()
                        }
                    })
                    .await;
                    (profile, dns, tunnels)
                }
            })
            .buffer_unordered(3);
        while let Some((profile, item, tunnels)) = batch.next().await {
            result.partial |= item.partial || tunnels.partial;
            result.failed += item.failed + tunnels.failed;
            result.record_zones += item.record_zones;
            result.tunnel_profiles += tunnels.profiles_scanned;
            result.tunnel_ingress += tunnels.ingress_scanned;
            result.hits.extend(item.hits);
            result
                .tunnel_hits
                .extend(tunnels.hits.into_iter().map(|detail| TunnelHit {
                    profile_id: profile.id.clone(),
                    profile_name: profile.name.clone(),
                    detail,
                }));
        }
    }
    if !vault.status()?.unlocked {
        return Err(AppError::locked());
    }

    result.hits.sort_by(|a, b| {
        (a.score, &a.name, &a.profile_name, &a.profile_id).cmp(&(
            b.score,
            &b.name,
            &b.profile_name,
            &b.profile_id,
        ))
    });
    result.partial |= result.hits.len() > MAX_HITS;
    result.hits.truncate(MAX_HITS);
    result.tunnel_hits.sort_by_cached_key(|hit| {
        let name = hit
            .detail
            .hostname
            .as_ref()
            .unwrap_or(&hit.detail.tunnel_name);
        (
            score(&query, name).unwrap_or(500),
            name.clone(),
            hit.profile_name.clone(),
            hit.detail.tunnel_id.clone(),
        )
    });
    result.partial |= result.tunnel_hits.len() > MAX_HITS;
    result.tunnel_hits.truncate(MAX_HITS);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prioritizes_zone_suffixes_and_ordered_matches() {
        assert_eq!(score("axple", "abc.example"), Some(311));
        assert_eq!(score("example", "Example"), Some(0));
        assert!(score("xyz", "abc.example").is_none());
        assert!(validate_query(" a/b ").is_err());
        let zones = serde_json::from_str::<Vec<Zone>>(
            r#"[
          {"id":"one","status":"active","name":"example.net"},
          {"id":"two","status":"active","name":"eu.example.net"},
          {"id":"three","status":"active","name":"notexample.net"}
        ]"#,
        )
        .unwrap();
        let ordered = prioritized_zones("api.eu.example.net", &zones);
        assert_eq!(
            ordered
                .iter()
                .map(|zone| zone.id.as_str())
                .collect::<Vec<_>>(),
            ["two", "one", "three"]
        );
    }
}
