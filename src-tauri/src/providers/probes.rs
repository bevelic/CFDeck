use reqwest::{Client, Url};
use serde::Serialize;
use serde_json::Value;
use tokio::task::JoinSet;

use crate::core::{
    error::{AppError, Result},
    profile::{Credential, Profile, Provider},
    transport,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    provider: Provider,
    available: bool,
    detail: Option<AppError>,
}

async fn run_probe(client: &Client, provider: Provider, credential: &Credential) -> Result<()> {
    let (base, segments, query): (Url, Vec<&str>, Vec<(&str, &str)>) = match provider {
        Provider::Cloudflare => (
            transport::https_origin("https://api.cloudflare.com")?,
            vec!["client", "v4", "zones"],
            vec![("account.id", &credential.resource), ("per_page", "5")],
        ),
        Provider::Tailscale => (
            transport::https_origin("https://api.tailscale.com")?,
            vec!["api", "v2", "tailnet", &credential.resource, "devices"],
            vec![],
        ),
        Provider::Headscale => (
            transport::https_origin(credential.origin.as_deref().unwrap_or_default())?,
            vec!["api", "v1", "node"],
            vec![],
        ),
        Provider::Pangolin => (
            transport::https_origin(credential.origin.as_deref().unwrap_or_default())?,
            vec!["v1", "org", &credential.resource, "sites"],
            vec![("pageSize", "1")],
        ),
        Provider::Resend => {
            return Err(AppError::new(
                "unsupported",
                "A sending-only Resend key is checked when you send a message.",
            ));
        }
        Provider::ResendObserve | Provider::ResendSchedule => (
            transport::https_origin("https://api.resend.com")?,
            vec!["usage"],
            vec![],
        ),
        Provider::R2 => {
            return Err(AppError::new(
                "unsupported",
                "R2 requires a bucket-level S3 check.",
            ));
        }
    };
    let request = client
        .get(transport::endpoint(base, &segments)?)
        .query(&query)
        .bearer_auth(&credential.secret);
    if provider == Provider::Cloudflare {
        transport::cloudflare::<Vec<Value>>(request).await?;
    } else {
        transport::json::<Value>(request).await?;
    }
    Ok(())
}

pub async fn probe_all(profile: Profile) -> Result<Vec<ProbeResult>> {
    let client = transport::client(&profile.proxy)?;
    let mut pending = JoinSet::new();
    if let Some(credential) = profile.credentials.get(&Provider::R2) {
        let profile = profile.clone();
        let bucket = credential.bucket.clone();
        pending.spawn(async move {
            let queue = async {
                let bucket = bucket.as_deref().ok_or_else(|| {
                    AppError::new("unsupported", "R2 requires a bucket-level S3 check.")
                })?;
                super::r2::R2::from_profile(&profile)?.check(bucket).await
            };
            let detail = queue.await.err();
            ProbeResult {
                provider: Provider::R2,
                available: detail.is_none(),
                detail,
            }
        });
    }
    for (provider, credential) in profile.credentials {
        if provider == Provider::R2 {
            continue;
        }
        let client = client.clone();
        pending.spawn(async move {
            let detail = run_probe(&client, provider, &credential).await.err();
            ProbeResult {
                provider,
                available: detail.is_none(),
                detail,
            }
        });
    }
    let mut results = Vec::new();
    while let Some(result) = pending.join_next().await {
        results.push(result.map_err(|_| AppError::internal())?);
    }
    results.sort_by_key(|result| result.provider);
    Ok(results)
}
