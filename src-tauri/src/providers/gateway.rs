use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};

use crate::core::{
    error::{AppError, Result},
    transport::{self, Page},
};

use super::{
    cloudflare::Cloudflare,
    graphql::{utc_window, wire_time},
};

#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Gateway {
    id: String,
    collect_logs: Option<bool>,
    rate_limiting_limit: Option<u32>,
    rate_limiting_interval: Option<u32>,
    rate_limiting_technique: Option<String>,
    cache_ttl: Option<u64>,
    cache_invalidate_on_update: Option<bool>,
    retry_max_attempts: Option<u32>,
    retry_delay: Option<u32>,
    retry_backoff: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Log {
    id: String,
    created_at: String,
    provider: Option<String>,
    model: Option<String>,
    status_code: Option<u16>,
    cached: Option<bool>,
    tokens_in: Option<u64>,
    tokens_out: Option<u64>,
    duration: Option<u64>,
    step: Option<u32>,
}

#[derive(Deserialize)]
struct LogEnvelope {
    success: bool,
    result: Vec<Log>,
    result_info: Option<LogInfo>,
}

#[derive(Deserialize)]
struct LogInfo {
    total_count: Option<u32>,
    truncated: Option<bool>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Logs {
    items: Vec<Log>,
    total_pages: Option<u32>,
    truncated: Option<bool>,
}

#[derive(Deserialize)]
struct RouteEnvelope {
    success: bool,
    data: RouteData,
}

#[derive(Deserialize)]
struct RouteData {
    routes: Vec<Route>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Route {
    id: String,
    name: String,
    deployment: Option<Deployment>,
    elements: Vec<Element>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Deployment {
    version_id: String,
    deployment_id: Option<String>,
    created_at: Option<String>,
}

#[derive(Deserialize, Serialize)]
struct Element {
    #[serde(rename = "type")]
    kind: String,
    id: Option<String>,
    outputs: Outputs,
    properties: Option<ElementProperties>,
}

#[derive(Deserialize, Serialize)]
struct Outputs {
    fallback: Option<Link>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Link {
    element_id: String,
}

#[derive(Deserialize, Serialize)]
struct ElementProperties {
    provider: Option<String>,
    model: Option<String>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HistoryKind {
    Versions,
    Deployments,
}

#[derive(Deserialize)]
struct HistoryEnvelope {
    success: bool,
    data: HistoryResponse,
}

#[derive(Deserialize)]
struct HistoryResponse {
    page: u32,
    per_page: u32,
    versions: Option<Vec<RouteVersion>>,
    deployments: Option<Vec<Deployment>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "items")]
pub enum HistoryBatch {
    Versions(Vec<RouteVersion>),
    Deployments(Vec<Deployment>),
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct RouteVersion {
    version_id: String,
    created_at: Option<String>,
    #[serde(deserialize_with = "active_flag", default)]
    active: Option<bool>,
    is_valid: Option<bool>,
}

fn active_flag<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<bool>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Flag {
        Text(String),
        Bool(bool),
    }
    Ok(match Option::<Flag>::deserialize(deserializer)? {
        Some(Flag::Bool(flag)) => Some(flag),
        Some(Flag::Text(value)) if value == "true" => Some(true),
        Some(Flag::Text(value)) if value == "false" => Some(false),
        _ => None,
    })
}

const PAGE_SIZE: u32 = 25;
const LOG_PAGE_SIZE: u32 = 20;
// 只读区间总量，不读取提示词、响应或用户维度。cachedRequests 是网关响应缓存。
const ANALYTICS_QUERY: &str = "query ($account: string!, $gateway: string!, $from: Time!, $to: Time!) { viewer { accounts(filter: { accountTag: $account }) { requests: aiGatewayRequestsAdaptiveGroups(limit: 1, filter: { gateway: $gateway, datetime_geq: $from, datetime_leq: $to }) { count sum { cachedRequests totalTokens } } } } }";

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AnalyticsRange {
    #[default]
    Today,
    Last7Days,
    Last30Days,
}

impl AnalyticsRange {
    fn start(self, now: OffsetDateTime) -> OffsetDateTime {
        match self {
            Self::Today => now.date().midnight().assume_utc(),
            Self::Last7Days => now - Duration::days(7),
            Self::Last30Days => now - Duration::days(30),
        }
    }
}

#[derive(Deserialize)]
struct AnalyticsAccount {
    requests: Vec<RequestCount>,
}

#[derive(Deserialize)]
struct RequestCount {
    count: u64,
    sum: Option<RequestSum>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RequestSum {
    cached_requests: Option<u64>,
    total_tokens: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analytics {
    requests: u64,
    hit_rate: Option<f64>,
    tokens: Option<u64>,
}

fn parse_analytics(account: AnalyticsAccount) -> Result<Option<Analytics>> {
    match account.requests.as_slice() {
        [] => Ok(None),
        [group] => {
            let sum = group.sum.as_ref();
            let hit_rate = sum
                .and_then(|sum| sum.cached_requests)
                .filter(|cached| group.count > 0 && *cached <= group.count)
                .map(|cached| cached as f64 / group.count as f64);
            Ok(Some(Analytics {
                requests: group.count,
                hit_rate,
                tokens: sum.and_then(|sum| sum.total_tokens),
            }))
        }
        _ => Err(unexpected()),
    }
}

fn unexpected() -> AppError {
    AppError::new("response", "The provider returned an unexpected response.")
}

fn gateway_name(value: &str) -> Result<()> {
    if value.len() <= 64
        && value.split('-').all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        })
    {
        Ok(())
    } else {
        Err(AppError::new(
            "validation",
            "The gateway identifier is invalid.",
        ))
    }
}

impl Cloudflare<'_> {
    pub async fn gateways(&self, page: u32) -> Result<Page<Gateway>> {
        let request = self.request(
            Method::GET,
            &["accounts", self.account_id(), "ai-gateway", "gateways"],
        )?;
        transport::cloudflare_page(request.query(&[("page", page.max(1)), ("per_page", PAGE_SIZE)]))
            .await
    }

    pub async fn gateway_analytics(
        &self,
        gateway: &str,
        range: AnalyticsRange,
    ) -> Result<Option<Analytics>> {
        gateway_name(gateway)?;
        let now = OffsetDateTime::now_utc();
        let (from, to) = (wire_time(range.start(now))?, wire_time(now)?);
        parse_analytics(
            self.account_graph(
                ANALYTICS_QUERY,
                json!({ "account": self.account_id(), "gateway": gateway, "from": from, "to": to }),
            )
            .await?,
        )
    }

    pub async fn gateway_logs(&self, gateway: &str, page: u32) -> Result<Logs> {
        gateway_name(gateway)?;
        let (from, to) = utc_window()?;
        // Legacy Logs 的时间参数仍列于 OpenAPI，但已标为 deprecated。仅展示明确落在今日 UTC 的样本。
        let request = self
            .request(
                Method::GET,
                &[
                    "accounts",
                    self.account_id(),
                    "ai-gateway",
                    "gateways",
                    gateway,
                    "logs",
                ],
            )?
            .query(&[("page", page.clamp(1, 50)), ("per_page", LOG_PAGE_SIZE)])
            .query(&[
                ("start_date", from.as_str()),
                ("end_date", to.as_str()),
                ("order_by", "created_at"),
                ("order_by_direction", "desc"),
            ]);
        let response: LogEnvelope = transport::json(request).await?;
        if !response.success {
            return Err(unexpected());
        }
        let info = response.result_info;
        let start = OffsetDateTime::parse(&from, &Rfc3339).map_err(|_| AppError::internal())?;
        let end = OffsetDateTime::parse(&to, &Rfc3339).map_err(|_| AppError::internal())?;
        Ok(Logs {
            items: response
                .result
                .into_iter()
                .filter(|item| {
                    OffsetDateTime::parse(&item.created_at, &Rfc3339)
                        .is_ok_and(|time| time >= start && time <= end)
                })
                .collect(),
            total_pages: info
                .as_ref()
                .and_then(|info| info.total_count)
                .map(|n| n.div_ceil(LOG_PAGE_SIZE).min(50)),
            truncated: info.and_then(|info| info.truncated),
        })
    }

    pub async fn gateway_history(
        &self,
        gateway: &str,
        route: &str,
        kind: HistoryKind,
        page: u32,
    ) -> Result<HistoryBatch> {
        gateway_name(gateway)?;
        if route.is_empty()
            || route.len() > 128
            || !route
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            return Err(AppError::new(
                "validation",
                "The gateway route identifier is invalid.",
            ));
        }
        if !(1..=2000).contains(&page) {
            return Err(AppError::new("validation", "Invalid page number."));
        }
        let tail = match kind {
            HistoryKind::Versions => "versions",
            HistoryKind::Deployments => "deployments",
        };
        let request = self
            .request(
                Method::GET,
                &[
                    "accounts",
                    self.account_id(),
                    "ai-gateway",
                    "gateways",
                    gateway,
                    "routes",
                    route,
                    tail,
                ],
            )?
            .query(&[("page", page), ("per_page", PAGE_SIZE)]);
        let response: HistoryEnvelope = transport::json(request).await?;
        if !response.success || response.data.page != page || response.data.per_page != PAGE_SIZE {
            return Err(unexpected());
        }
        // 只传版本元数据；版本 data 可能包含完整路由和敏感配置，留在供应商端。
        match kind {
            HistoryKind::Versions => response
                .data
                .versions
                .map(HistoryBatch::Versions)
                .ok_or_else(unexpected),
            HistoryKind::Deployments => response
                .data
                .deployments
                .map(HistoryBatch::Deployments)
                .ok_or_else(unexpected),
        }
    }

    pub async fn gateway_routes(&self, gateway: &str, page: u32) -> Result<Page<Route>> {
        gateway_name(gateway)?;
        let request = self
            .request(
                Method::GET,
                &[
                    "accounts",
                    self.account_id(),
                    "ai-gateway",
                    "gateways",
                    gateway,
                    "routes",
                ],
            )?
            .query(&[("page", page.max(1)), ("per_page", PAGE_SIZE)]);
        // Routes 与普通 Cloudflare 列表的 result envelope 不同。
        let response: RouteEnvelope = transport::json(request).await?;
        if !response.success {
            return Err(unexpected());
        }
        Ok(Page {
            items: response.data.routes,
            total_pages: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_and_route_projection_omits_private_fields() {
        let log: Log = serde_json::from_value(json!({
            "id":"id", "created_at":"2026-12-06T11:00:00Z","tokens_in":0,"cached":false,
            "metadata":"private-request-tag","path":"private-url","collect_log_payload":true
        }))
        .unwrap();
        let safe = serde_json::to_value(log).unwrap();
        assert_eq!(safe["tokensIn"], 0);
        assert_eq!(safe["cached"], false);
        assert!(safe["tokensOut"].is_null());
        assert!(safe.get("metadata").is_none());
        assert!(safe.get("path").is_none());

        let routes: RouteEnvelope = serde_json::from_value(json!({"success":true,"data":{"routes":[{
            "id":"id","name":"chat","version":{"data":"private-configuration"},"deployment":{"version_id":"v1"},
            "elements":[{"type":"model","outputs":{"fallback":{"elementId":"other"}},
               "properties":{"model":"model","provider":"openai","secret":"private-key"}}]
        }]}})).unwrap();
        let safe = serde_json::to_string(&routes.data.routes).unwrap();
        assert!(safe.contains("elementId"));
        assert!(safe.contains("v1"));
        assert!(!safe.contains("private"));
    }

    #[test]
    fn version_history_reports_active_without_returning_route_data() {
        let data:HistoryEnvelope=serde_json::from_value(json!({"success":true,"data":{"page":1,"per_page":25,"versions":[
            {"version_id":"v42","active":"true","is_valid":true,"created_at":"2026-12-07T01:00:00Z","data":"private configuration"},
            {"version_id":"v41","active":"unknown","data":"private alternate"}
        ]}})).unwrap();
        let safe =
            serde_json::to_value(HistoryBatch::Versions(data.data.versions.unwrap())).unwrap();
        assert_eq!(safe["items"][0]["active"], true);
        assert_eq!(safe["items"][0]["isValid"], true);
        assert!(safe["items"][1]["active"].is_null());
        assert!(!safe.to_string().contains("private"));
    }

    #[test]
    fn graph_analytics_requires_actual_measurements() {
        let totals = |requests| {
            parse_analytics(serde_json::from_value(json!({"requests": requests})).unwrap()).unwrap()
        };
        assert!(totals(json!([])).is_none());
        let empty =
            totals(json!([{"count":0,"sum":{"cachedRequests":0,"totalTokens":0}}])).unwrap();
        assert_eq!(empty.requests, 0);
        assert_eq!(empty.hit_rate, None);
        assert_eq!(empty.tokens, Some(0));
        let partial = totals(json!([{"count":2,"sum":{"cachedRequests":3}}])).unwrap();
        assert_eq!(partial.hit_rate, None);
        assert_eq!(partial.tokens, None);
        let included =
            totals(json!([{"count":4,"sum":{"cachedRequests":3,"totalTokens":41}}])).unwrap();
        assert_eq!(included.hit_rate, Some(0.75));
        assert_eq!(included.tokens, Some(41));
        assert!(gateway_name("edge_ai-v2").is_ok());
        assert!(gateway_name("other/../../graphql").is_err());
    }
}
