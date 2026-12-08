use reqwest::{Method, RequestBuilder};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{cloudflare::Cloudflare, r2::validate_bucket};
use crate::core::{
    error::{AppError, Result},
    profile::{CloudflareProduct, Profile, Provider},
    transport,
};

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Domain {
    domain: String,
    enabled: bool,
    status: DomainStatus,
}

#[derive(Deserialize, Serialize)]
struct DomainStatus {
    ownership: String,
    ssl: String,
}

#[derive(Deserialize)]
struct Domains {
    domains: Vec<Domain>,
}

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "camelCase")]
pub enum Change {
    Attach {
        zone: String,
        domain: String,
    },
    Detach {
        domain: String,
        previous: bool,
    },
    Access {
        domain: String,
        previous: bool,
        enabled: bool,
    },
}

fn client<'a>(profile: &'a Profile, bucket: &str) -> Result<Cloudflare<'a>> {
    validate_bucket(bucket)?;
    let client = Cloudflare::for_product(profile, CloudflareProduct::R2)?;
    if !profile
        .credentials
        .get(&Provider::R2)
        .is_some_and(|r2| r2.resource.eq_ignore_ascii_case(client.account_id()))
    {
        return Err(AppError::new(
            "validation",
            "R2 and Cloudflare must use the same account for custom domains.",
        ));
    }
    Ok(client)
}

fn request(
    client: &Cloudflare<'_>,
    method: Method,
    bucket: &str,
    domain: Option<&str>,
) -> Result<RequestBuilder> {
    let mut segments = vec![
        "accounts",
        client.account_id(),
        "r2",
        "buckets",
        bucket,
        "domains",
        "custom",
    ];
    segments.extend(domain);
    // S3 浏览器当前只连默认管辖区；控制面必须指向相同的存储桶。
    Ok(client
        .request(method, &segments)?
        .header("cf-r2-jurisdiction", "default"))
}

fn domain_name(raw: &str) -> Result<String> {
    let name = raw.trim().trim_end_matches('.').to_ascii_lowercase();
    if name.len() > 253
        || !name.contains('.')
        || name.split('.').any(|label| {
            label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        || name.parse::<std::net::IpAddr>().is_ok()
    {
        return Err(AppError::new(
            "validation",
            "Enter a valid hostname without a scheme, port or path.",
        ));
    }
    Ok(name)
}

fn in_zone(host: &str, zone: &str) -> bool {
    let zone = zone.to_ascii_lowercase();
    host == zone
        || host
            .strip_suffix(&zone)
            .is_some_and(|prefix| prefix.ends_with('.'))
}

async fn fetch(client: &Cloudflare<'_>, bucket: &str) -> Result<Vec<Domain>> {
    let result: Domains =
        transport::cloudflare(request(client, Method::GET, bucket, None)?).await?;
    Ok(result.domains)
}

pub async fn list(profile: &Profile, bucket: &str) -> Result<Vec<Domain>> {
    fetch(&client(profile, bucket)?, bucket).await
}

pub async fn change(profile: &Profile, bucket: &str, change: Change) -> Result<()> {
    let client = client(profile, bucket)?;
    client.require_write()?;
    let (domain, enabled, write) = match change {
        Change::Attach { zone, domain } => {
            let domain = domain_name(&domain)?;
            let selected = client.owned_zone(&zone).await?;
            if !in_zone(&domain, &selected.name) {
                return Err(AppError::new(
                    "validation",
                    "Use the selected zone or a subdomain of it.",
                ));
            }
            if fetch(&client, bucket)
                .await?
                .iter()
                .any(|item| item.domain.eq_ignore_ascii_case(&domain))
            {
                return Err(AppError::http(409, None));
            }
            let write = request(&client, Method::POST, bucket, None)?
                .json(&json!({"domain": domain, "enabled": true, "zoneId": zone, "minTLS": "1.2"}));
            (domain, true, write)
        }
        Change::Detach { domain, previous } => {
            return detach(&client, bucket, &domain, previous).await;
        }
        Change::Access {
            domain,
            previous,
            enabled,
        } => {
            let domain = domain_name(&domain)?;
            let current: Domain =
                transport::cloudflare(request(&client, Method::GET, bucket, Some(&domain))?)
                    .await?;
            if current.enabled != previous || current.domain != domain || previous == enabled {
                return Err(AppError::http(409, None));
            }
            let write = request(&client, Method::PUT, bucket, Some(&domain))?
                .json(&json!({"enabled": enabled}));
            (domain, enabled, write)
        }
    };
    let write_result = transport::cloudflare::<Value>(write).await;
    if write_result
        .as_ref()
        .is_err_and(|failure| failure.status.is_some_and(|s| s < 500))
    {
        return write_result.map(|_| ());
    }
    // 回读只确认设置是否生效；证书与所有权由 Cloudflare 异步准备。
    let observed =
        transport::cloudflare::<Domain>(request(&client, Method::GET, bucket, Some(&domain))?)
            .await;
    if observed.is_ok_and(|item| item.domain == domain && item.enabled == enabled) {
        Ok(())
    } else {
        Err(AppError::new(
            "unknown_outcome",
            "Cloudflare did not confirm the domain change. Refresh before trying again.",
        ))
    }
}

async fn detach(
    client: &Cloudflare<'_>,
    bucket: &str,
    raw_domain: &str,
    previous: bool,
) -> Result<()> {
    let domain = domain_name(raw_domain)?;
    let current: Domain =
        transport::cloudflare(request(client, Method::GET, bucket, Some(&domain))?).await?;
    if current.domain != domain || current.enabled != previous {
        return Err(AppError::http(409, None));
    }
    let result =
        transport::cloudflare::<Value>(request(client, Method::DELETE, bucket, Some(&domain))?)
            .await;
    if let Err(error) = result
        && error
            .status
            .is_some_and(|status| (400..500).contains(&status) && status != 404)
    {
        return Err(error);
    }
    // 回读桶的完整域名列表。只有目标域名不再出现，才确认解绑。
    if fetch(client, bucket).await.is_ok_and(|items| {
        !items
            .iter()
            .any(|item| item.domain.eq_ignore_ascii_case(&domain))
    }) {
        Ok(())
    } else {
        Err(AppError::new(
            "unknown_outcome",
            "Cloudflare did not confirm the domain change. Refresh before trying again.",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_dns_label_boundaries() {
        assert_eq!(
            domain_name(" Files.Example.COM. ").unwrap(),
            "files.example.com"
        );
        for invalid in [
            "file",
            "https://files.example.com",
            "files.example.com:443",
            "*.example.com",
            "file_.example.com",
            "127.0.0.1",
        ] {
            assert!(domain_name(invalid).is_err(), "{invalid}");
        }
        assert!(in_zone("files.example.com", "Example.com"));
        assert!(in_zone("example.com", "example.com"));
        assert!(!in_zone("stealexample.com", "example.com"));
        assert!(!in_zone("example.com.invalid", "example.com"));
    }

    #[test]
    fn parses_custom_domain_status_and_camel_case_changes() {
        let fixture = json!({"domains":[{"domain":"files.example.com","enabled":true,"status":{"ownership":"active","ssl":"initializing"},"zoneId":"fixture","minTLS":"1.2"}]});
        let domains: Domains = serde_json::from_value(fixture).unwrap();
        assert_eq!(domains.domains[0].status.ssl, "initializing");
        assert!(matches!(
            serde_json::from_value::<Change>(
                json!({"operation":"access","domain":"files.example.com","previous":true,"enabled":false})
            ),
            Ok(Change::Access {
                previous: true,
                enabled: false,
                ..
            })
        ));
    }
}
