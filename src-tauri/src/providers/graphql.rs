use reqwest::Method;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::core::{
    error::{AppError, Result},
    transport,
};

use super::cloudflare::Cloudflare;

#[derive(Deserialize)]
struct Response<T> {
    data: Option<Data<T>>,
    errors: Option<Vec<serde::de::IgnoredAny>>,
}

#[derive(Deserialize)]
struct Data<T> {
    viewer: Viewer<T>,
}

#[derive(Deserialize)]
struct Viewer<T> {
    accounts: Vec<T>,
}

fn extract<T>(response: Response<T>) -> Result<T> {
    // GraphQL 可在 HTTP 200 里同时返回 data 和 errors。拒绝不完整结果，不把缺失数据当成零。
    if response.errors.is_some_and(|items| !items.is_empty()) {
        return Err(AppError::new(
            "analytics",
            "Cloudflare analytics are unavailable. Check Account Analytics Read and dataset access.",
        ));
    }
    let accounts = response.data.map(|data| data.viewer.accounts);
    let Some(mut accounts) = accounts.filter(|items| items.len() == 1) else {
        return Err(AppError::new(
            "response",
            "The provider returned an unexpected response.",
        ));
    };
    Ok(accounts.remove(0))
}

pub fn utc_window() -> Result<(String, String)> {
    let now = OffsetDateTime::now_utc();
    Ok((
        wire_time(now.date().midnight().assume_utc())?,
        wire_time(now)?,
    ))
}

pub fn wire_time(time: OffsetDateTime) -> Result<String> {
    time.format(&Rfc3339).map_err(|_| AppError::internal())
}

impl Cloudflare<'_> {
    pub async fn account_graph<T: DeserializeOwned>(
        &self,
        query: &'static str,
        variables: Value,
    ) -> Result<T> {
        extract(
            transport::json(
                self.request(Method::POST, &["graphql"])?
                    .json(&serde_json::json!({ "query": query, "variables": variables })),
            )
            .await?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{from_value, json};

    #[test]
    fn refuses_partial_responses_and_unmatched_accounts() {
        for response in [
            json!({"data":{"viewer":{"accounts":[1]}},"errors":[{"message":"private"}]}),
            json!({"data":{"viewer":{"accounts":[]}}}),
            json!({"data":{"viewer":{"accounts":[1,2]}}}),
        ] {
            assert!(extract::<u32>(from_value(response).unwrap()).is_err());
        }
        let response = json!({"data":{"viewer":{"accounts":[1]}},"errors":[]});
        assert_eq!(extract::<u32>(from_value(response).unwrap()).unwrap(), 1);
    }
}
