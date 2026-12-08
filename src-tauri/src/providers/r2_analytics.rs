use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};

use crate::core::{
    error::{AppError, Result},
    profile::{CloudflareProduct, Profile, Provider},
    transport,
};

use super::{cloudflare::Cloudflare, graphql::wire_time};

const QUERY: &str = "query ($accountTag: string!, $startDate: Time, $endDate: Time, $bucketName: string) { viewer { accounts(filter: { accountTag: $accountTag }) { r2StorageAdaptiveGroups(limit: 1, filter: { datetime_geq: $startDate, datetime_leq: $endDate, bucketName: $bucketName }, orderBy: [datetime_DESC]) { max { objectCount uploadCount payloadSize metadataSize } dimensions { datetime } } } } }";

#[derive(Deserialize)]
struct Graph {
    data: Option<Data>,
    errors: Option<Vec<serde::de::IgnoredAny>>,
}

#[derive(Deserialize)]
struct Data {
    viewer: Viewer,
}

#[derive(Deserialize)]
struct Viewer {
    accounts: Vec<Account>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Account {
    r2_storage_adaptive_groups: Vec<Group>,
}

#[derive(Deserialize)]
struct Group {
    max: Max,
    dimensions: Dimensions,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Max {
    object_count: Option<u64>,
    upload_count: Option<u64>,
    payload_size: Option<u64>,
    metadata_size: Option<u64>,
}

#[derive(Deserialize)]
struct Dimensions {
    datetime: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    time: String,
    objects: Option<u64>,
    incomplete_uploads: Option<u64>,
    payload_bytes: Option<u64>,
    metadata_bytes: Option<u64>,
}

fn snapshot(response: Graph) -> Result<Option<Snapshot>> {
    if response.errors.is_some_and(|errors| !errors.is_empty()) {
        return Err(AppError::new(
            "analytics",
            "R2 analytics are unavailable. Check Account Analytics Read access.",
        ));
    }
    let account = response
        .data
        .and_then(|data| data.viewer.accounts.into_iter().next())
        .ok_or_else(|| {
            AppError::new("response", "The provider returned an unexpected response.")
        })?;
    let Some(group) = account.r2_storage_adaptive_groups.into_iter().next() else {
        return Ok(None);
    };
    if OffsetDateTime::parse(&group.dimensions.datetime, &Rfc3339).is_err() {
        return Err(AppError::new(
            "response",
            "The provider returned an unexpected response.",
        ));
    }
    Ok(Some(Snapshot {
        time: group.dimensions.datetime,
        objects: group.max.object_count,
        incomplete_uploads: group.max.upload_count,
        payload_bytes: group.max.payload_size,
        metadata_bytes: group.max.metadata_size,
    }))
}

pub async fn storage_snapshot(profile: &Profile) -> Result<Option<Snapshot>> {
    let client = Cloudflare::for_product(profile, CloudflareProduct::R2)?;
    let r2 = profile
        .credentials
        .get(&Provider::R2)
        .ok_or_else(|| AppError::new("not_configured", "Set a default R2 bucket in settings."))?;
    let bucket = r2
        .bucket
        .as_deref()
        .ok_or_else(|| AppError::new("not_configured", "Set a default R2 bucket in settings."))?;
    if !r2.resource.eq_ignore_ascii_case(client.account_id()) {
        return Err(AppError::new(
            "permission",
            "The configured R2 bucket uses a different Cloudflare account.",
        ));
    }
    let end = OffsetDateTime::now_utc();
    let start = end
        .checked_sub(Duration::days(7))
        .ok_or_else(AppError::internal)?;
    let (start, end) = (wire_time(start)?, wire_time(end)?);
    // 仅取最近有效时间片，容量是快照；不将这几日的容量相加或视为 GB-month。
    let response: Graph = transport::json(client.request(Method::POST, &["graphql"])?.json(&json!({
        "query": QUERY, "variables": { "accountTag": client.account_id(), "startDate": start, "endDate": end, "bucketName": bucket }
    }))).await?;
    snapshot(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_preserves_zero_unreported_fields_and_empty_intervals() {
        let payload =
            |groups| json!({"data":{"viewer":{"accounts":[{"r2StorageAdaptiveGroups":groups}]}}});
        let groups = json!([{"max":{"objectCount":0,"payloadSize":0},"dimensions":{"datetime":"2026-12-06T00:00:00Z"}}]);
        let row = snapshot(serde_json::from_value(payload(groups)).unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(row.objects, Some(0));
        assert_eq!(row.payload_bytes, Some(0));
        assert_eq!(row.metadata_bytes, None);
        assert!(
            snapshot(serde_json::from_value(payload(json!([]))).unwrap())
                .unwrap()
                .is_none()
        );
        let graph =
            serde_json::from_value(json!({"data":null,"errors":[{"message":"private"}]})).unwrap();
        assert!(snapshot(graph).is_err());
    }
}
