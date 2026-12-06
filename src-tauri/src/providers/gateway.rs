use chrono::{SecondsFormat, Utc};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::core::{
    error::{AppError, Result},
    transport::{self, Page},
};

use super::cloudflare::Cloudflare;

#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Gateway {
    id: String,
    collect_logs: Option<bool>,
    rate_limiting_limit: Option<u32>,
    rate_limiting_interval: Option<u32>,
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
struct Deployment {
    version_id: String,
}

#[derive(Deserialize, Serialize)]
struct Element {
    #[serde(rename = "type")]
    kind: String,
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

const PAGE_SIZE: u32 = 25;
const LOG_PAGE_SIZE: u32 = 20;
const TODAY_QUERY: &str = "query ($account: string!, $gateway: string!, $from: Time!, $to: Time!) { viewer { accounts(filter: { accountTag: $account }) { requests: aiGatewayRequestsAdaptiveGroups(limit: 1, filter: { gateway: $gateway, datetime_geq: $from, datetime_leq: $to }) { count } } } }";

#[derive(Deserialize)]
struct AnalyticsEnvelope {
    data: Option<AnalyticsData>,
    errors: Option<Vec<serde::de::IgnoredAny>>,
}

#[derive(Deserialize)]
struct AnalyticsData {
    viewer: AnalyticsViewer,
}

#[derive(Deserialize)]
struct AnalyticsViewer {
    accounts: Vec<AnalyticsAccount>,
}

#[derive(Deserialize)]
struct AnalyticsAccount {
    requests: Vec<RequestCount>,
}

#[derive(Deserialize)]
struct RequestCount {
    count: u64,
}

fn parse_analytics(response: AnalyticsEnvelope) -> Result<Option<u64>> {
    if response.errors.is_some_and(|errors| !errors.is_empty()) {
        return Err(AppError::new(
            "analytics",
            "Gateway analytics are unavailable. Check Account Analytics Read access.",
        ));
    }
    let Some(account) = response
        .data
        .and_then(|data| data.viewer.accounts.into_iter().next())
    else {
        return Err(unexpected());
    };
    Ok(account.requests.first().map(|group| group.count))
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

fn utc_window() -> (String, String) {
    let now = Utc::now();
    (
        format!("{}T00:00:00Z", now.format("%Y-%m-%d")),
        now.to_rfc3339_opts(SecondsFormat::Millis, true),
    )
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

    pub async fn gateway_requests(&self, gateway: &str) -> Result<Option<u64>> {
        gateway_name(gateway)?;
        let (from, to) = utc_window();
        let response: AnalyticsEnvelope = transport::json(
            self.request(Method::POST, &["graphql"])?.json(&json!({
                "query": TODAY_QUERY, "variables": { "account": self.account_id(), "gateway": gateway, "from": from, "to": to }
            })),
        )
        .await?;
        parse_analytics(response)
    }

    pub async fn gateway_logs(&self, gateway: &str, page: u32) -> Result<Logs> {
        gateway_name(gateway)?;
        let (from, to) = utc_window();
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
        let start =
            chrono::DateTime::parse_from_rfc3339(&from).map_err(|_| AppError::internal())?;
        let end = chrono::DateTime::parse_from_rfc3339(&to).map_err(|_| AppError::internal())?;
        Ok(Logs {
            items: response
                .result
                .into_iter()
                .filter(|item| {
                    chrono::DateTime::parse_from_rfc3339(&item.created_at)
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
    fn graph_analytics_does_not_treat_missing_or_partial_data_as_zero() {
        let payload = |requests| json!({"data":{"viewer":{"accounts":[{"requests":requests}]}}});
        let decode = |body| serde_json::from_value(body).unwrap();
        assert_eq!(parse_analytics(decode(payload(json!([])))).unwrap(), None);
        assert_eq!(
            parse_analytics(decode(payload(json!([{"count":0}])))).unwrap(),
            Some(0)
        );
        assert!(
            parse_analytics(decode(json!({"errors":[{"message":"credential text"}]}))).is_err()
        );
        assert!(gateway_name("edge_ai-v2").is_ok());
        assert!(gateway_name("other/../../graphql").is_err());
    }
}
