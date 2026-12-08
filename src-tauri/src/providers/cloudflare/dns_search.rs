use futures_util::{StreamExt, stream};
use serde::Serialize;

use super::{Cloudflare, DnsFilter, DnsRecord, PAGE_SIZE, Zone};
use crate::core::{
    error::{AppError, Result},
    transport::Page,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsSearchResult {
    groups: Vec<MatchGroup>,
    zones_searched: usize,
    failed_zones: usize,
    zone_list_incomplete: bool,
}

#[derive(Serialize)]
struct MatchGroup {
    zone: Zone,
    records: Page<DnsRecord>,
}

impl Cloudflare<'_> {
    pub async fn search_dns(&self, filter: DnsFilter) -> Result<DnsSearchResult> {
        if !filter.search.as_deref().is_some_and(|name| {
            let name = name.trim();
            !name.is_empty() && name.len() <= 253 && !name.chars().any(char::is_control)
        }) {
            return Err(AppError::new(
                "validation",
                "Enter a DNS name to search all zones.",
            ));
        }

        let mut result = DnsSearchResult {
            groups: Vec::new(),
            zones_searched: 0,
            failed_zones: 0,
            zone_list_incomplete: false,
        };
        let mut seen = std::collections::HashSet::new();
        let search_filter = &filter;
        for page in 1..=10000 {
            let zones = match self.zones(page).await {
                Ok(zones) => zones,
                Err(problem) if page == 1 => return Err(problem),
                Err(_) => {
                    result.zone_list_incomplete = true;
                    break;
                }
            };
            let more = zones.total_pages.map_or_else(
                || zones.items.len() >= usize::from(PAGE_SIZE),
                |total| page < total,
            );
            // 域名 ID 只来自 Cloudflare 的当前账号列表；后续写操作仍独立核对账号归属和记录修订号。
            let unique_zones = zones
                .items
                .into_iter()
                .filter(|zone| seen.insert(zone.id.clone()));
            let matches = stream::iter(unique_zones)
                .map(|zone| async move {
                    let records = self.zone_dns(&zone.id, 1, Some(search_filter)).await?;
                    Ok::<_, AppError>(MatchGroup { zone, records })
                })
                .buffered(6);
            futures_util::pin_mut!(matches);
            while let Some(group) = matches.next().await {
                match group {
                    Ok(group) => {
                        result.zones_searched += 1;
                        if !group.records.items.is_empty() {
                            result.groups.push(group);
                        }
                    }
                    Err(_) => result.failed_zones += 1,
                }
            }
            if !more {
                return Ok(result);
            }
            if page == 10000 {
                result.zone_list_incomplete = true;
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::profile::Credential;
    use serde_json::json;
    use tokio::{
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
        net::TcpListener,
        time::{Duration, timeout},
    };

    #[test]
    fn searches_later_zone_pages_and_keeps_matches_when_one_zone_is_inaccessible() {
        tauri::async_runtime::block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let origin =
                reqwest::Url::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
            let first = "a".repeat(32);
            let second = "b".repeat(32);
            let server = async {
                for _ in 0..4 {
                    let (socket, _) = listener.accept().await.unwrap();
                    let mut reader = BufReader::new(socket);
                    let mut line = String::new();
                    reader.read_line(&mut line).await.unwrap();
                    let path = line.split_whitespace().nth(1).unwrap();
                    let url = origin.join(path).unwrap();
                    let query: std::collections::HashMap<_, _> = url.query_pairs().collect();
                    let body = match url.path() {
                        "/client/v4/zones" => {
                            assert_eq!(query["account.id"], "fixture-account");
                            let (id, name) = if query["page"] == "1" {
                                (&first, "restricted.test")
                            } else {
                                assert_eq!(query["page"], "2");
                                (&second, "second.test")
                            };
                            Some(
                                json!({"success":true,"result":[{"id":id,"name":name,"status":"active"}],"result_info":{"total_pages":2}}),
                            )
                        }
                        path if path.ends_with("/dns_records") => {
                            assert_eq!(query["name.contains"], "blo");
                            assert_eq!(query["type"], "A");
                            assert_eq!(query["proxied"], "false");
                            assert_eq!(query["match"], "all");
                            if path.contains(&first) {
                                None
                            } else {
                                assert!(path.contains(&second));
                                Some(
                                    json!({"success":true,"result":[{"id":"record-fixture","name":"blog.second.test","type":"A","content":"192.0.2.5","ttl":300,"modified_on":"fixture-revision"}],"result_info":{"total_pages":2}}),
                                )
                            }
                        }
                        unexpected => panic!("Unexpected fixture request: {unexpected}"),
                    };
                    loop {
                        line.clear();
                        reader.read_line(&mut line).await.unwrap();
                        if line == "\r\n" || line.is_empty() {
                            break;
                        }
                    }
                    let status = if body.is_some() {
                        "200 OK"
                    } else {
                        "403 Forbidden"
                    };
                    let body = body.unwrap_or_else(|| json!({"success":false})).to_string();
                    reader.get_mut().write_all(format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
                }
            };
            let check = async {
                let credential = Credential {
                    secret: "fixture-only".to_owned(),
                    resource: "fixture-account".to_owned(),
                    origin: None,
                    key_id: None,
                    bucket: None,
                    allow_writes: false,
                };
                let result = Cloudflare::fixture(origin.clone(), &credential)
                    .search_dns(DnsFilter {
                        search: Some(" blo ".into()),
                        kind: Some("A".into()),
                        proxied: Some(false),
                    })
                    .await
                    .unwrap();
                assert!(!result.zone_list_incomplete);
                assert_eq!((result.zones_searched, result.failed_zones), (1, 1));
                assert_eq!(result.groups.len(), 1);
                let group = &result.groups[0];
                assert_eq!(group.zone.id, second);
                assert_eq!(group.records.total_pages, Some(2));
                assert_eq!(group.records.items[0].name, "blog.second.test");
                assert_eq!(
                    group.records.items[0].modified_on.as_deref(),
                    Some("fixture-revision")
                );
            };
            timeout(
                Duration::from_secs(8),
                futures_util::future::join(server, check),
            )
            .await
            .unwrap();
        });
    }
}
