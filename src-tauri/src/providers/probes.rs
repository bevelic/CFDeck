use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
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
    token_id: Option<String>,
    available: bool,
    detail: Option<AppError>,
}

async fn run_probe(client: &Client, provider: Provider, credential: &Credential) -> Result<()> {
    let (base, segments, query): (Url, Vec<&str>, Vec<(&str, &str)>) = match provider {
        Provider::Cloudflare => return check_cloudflare_token(client, credential).await,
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
    transport::json::<Value>(request).await?;
    Ok(())
}

#[derive(Deserialize)]
struct TokenStatus {
    status: String,
}

async fn check_cloudflare_token(client: &Client, credential: &Credential) -> Result<()> {
    let base = transport::https_origin("https://api.cloudflare.com")?;
    let check = |path: &[&str]| {
        Ok(client
            .get(transport::endpoint(base.clone(), path)?)
            .bearer_auth(&credential.secret))
    };
    let path = ["client", "v4", "user", "tokens", "verify"];
    let status = match transport::cloudflare::<TokenStatus>(check(&path)?).await {
        Ok(status) => status,
        Err(error)
            if matches!(error.status, Some(400 | 401 | 403 | 404))
                || error.kind == "upstream" && error.status.is_none() =>
        {
            transport::cloudflare::<TokenStatus>(check(&[
                "client",
                "v4",
                "accounts",
                &credential.resource,
                "tokens",
                "verify",
            ])?)
            .await?
        }
        Err(error) => return Err(error),
    };
    if status.status != "active" {
        return Err(AppError::new(
            "auth",
            "Cloudflare reports that this token is not active.",
        ));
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
                token_id: None,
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
                token_id: None,
                available: detail.is_none(),
                detail,
            }
        });
    }
    for (id, token) in profile.cloudflare_tokens {
        let client = client.clone();
        pending.spawn(async move {
            let detail = check_cloudflare_token(&client, &token.credential)
                .await
                .err();
            ProbeResult {
                provider: Provider::Cloudflare,
                token_id: Some(id),
                available: detail.is_none(),
                detail,
            }
        });
    }
    let mut results = Vec::new();
    while let Some(result) = pending.join_next().await {
        results.push(result.map_err(|_| AppError::internal())?);
    }
    results.sort_by(|a, b| (a.provider, &a.token_id).cmp(&(b.provider, &b.token_id)));
    Ok(results)
}
