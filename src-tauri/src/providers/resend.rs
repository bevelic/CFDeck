use futures_util::future::join3;
use reqwest::{Method, RequestBuilder};
use serde::{Deserialize, Serialize};

use crate::core::{
    error::{AppError, Result},
    profile::{Profile, Provider},
    transport,
};

#[derive(Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
struct UsagePeriod {
    used: u64,
    limit: Option<u64>,
    sent: u64,
    received: u64,
    resets_at: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Usage {
    daily: UsagePeriod,
    monthly: UsagePeriod,
}

#[derive(Deserialize)]
struct UsageResponse {
    emails: Usage,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
struct RequestLog {
    id: String,
    created_at: String,
    endpoint: String,
    method: String,
    response_status: u16,
}

#[derive(Deserialize)]
struct SentMail {
    id: String,
    created_at: String,
    last_event: Option<String>,
    to: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SentSummary {
    id: String,
    created_at: String,
    last_event: Option<String>,
    recipient_count: usize,
}

#[derive(Deserialize)]
struct Page<T> {
    has_more: bool,
    data: Vec<T>,
}

#[derive(Serialize)]
struct Items<T> {
    items: Vec<T>,
    cursor: Option<String>,
}

#[derive(Serialize)]
pub struct Overview {
    usage: Result<Usage>,
    logs: Result<Items<RequestLog>>,
    sent: Result<Items<SentSummary>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Send {
    from: String,
    to: String,
    subject: String,
    text: String,
    request_id: uuid::Uuid,
}

#[derive(Serialize, Deserialize)]
pub struct Accepted {
    id: String,
}

fn request(
    profile: &Profile,
    provider: Provider,
    method: Method,
    path: &[&str],
) -> Result<RequestBuilder> {
    let credential = profile.credentials.get(&provider).ok_or_else(|| {
        AppError::new(
            "not_configured",
            "Connect the appropriate Resend credential in settings.",
        )
    })?;
    let url = transport::endpoint(transport::https_origin("https://api.resend.com")?, path)?;
    Ok(transport::client(&profile.proxy)?
        .request(method, url)
        .bearer_auth(&credential.secret))
}

fn page(request: RequestBuilder, cursor: Option<&str>) -> Result<RequestBuilder> {
    let request = request.query(&[("limit", 20)]);
    let Some(cursor) = cursor else {
        return Ok(request);
    };
    uuid::Uuid::parse_str(cursor)
        .map_err(|_| AppError::new("validation", "Invalid Resend pagination cursor."))?;
    Ok(request.query(&[("after", cursor)]))
}

async fn usage(profile: &Profile) -> Result<Usage> {
    let result: UsageResponse = transport::json(request(
        profile,
        Provider::ResendObserve,
        Method::GET,
        &["usage"],
    )?)
    .await?;
    Ok(result.emails)
}

async fn logs(profile: &Profile, cursor: Option<&str>) -> Result<Items<RequestLog>> {
    let result: Page<RequestLog> = transport::json(page(
        request(profile, Provider::ResendObserve, Method::GET, &["logs"])?,
        cursor,
    )?)
    .await?;
    let cursor = if result.has_more {
        result.data.last().map(|log| log.id.clone())
    } else {
        None
    };
    // 查询字符串可能含用户输入；仅向界面返回路径。
    let items = result
        .data
        .into_iter()
        .map(|mut log| {
            log.endpoint = log
                .endpoint
                .split(['?', '#'])
                .next()
                .unwrap_or_default()
                .chars()
                .take(180)
                .collect();
            log
        })
        .collect();
    Ok(Items { items, cursor })
}

async fn sent(profile: &Profile, cursor: Option<&str>) -> Result<Items<SentSummary>> {
    let result: Page<SentMail> = transport::json(page(
        request(profile, Provider::ResendObserve, Method::GET, &["emails"])?,
        cursor,
    )?)
    .await?;
    let cursor = if result.has_more {
        result.data.last().map(|mail| mail.id.clone())
    } else {
        None
    };
    let items = result
        .data
        .into_iter()
        .map(|mail| SentSummary {
            id: mail.id,
            created_at: mail.created_at,
            last_event: mail.last_event,
            recipient_count: mail.to.len(),
        })
        .collect();
    Ok(Items { items, cursor })
}

pub async fn observe(
    profile: &Profile,
    log_cursor: Option<&str>,
    mail_cursor: Option<&str>,
) -> Overview {
    let (usage, logs, sent) = join3(
        usage(profile),
        logs(profile, log_cursor),
        sent(profile, mail_cursor),
    )
    .await;
    Overview { usage, logs, sent }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct MessageStatus {
    id: String,
    created_at: String,
    last_event: Option<String>,
    scheduled_at: Option<String>,
}

pub async fn message_status(profile: &Profile, message: &str) -> Result<MessageStatus> {
    uuid::Uuid::parse_str(message)
        .map_err(|_| AppError::new("validation", "Invalid Resend message identifier."))?;
    // 白名单投影，正文、主题、收件人不会经 IPC 返回。
    let status: MessageStatus = transport::json(request(
        profile,
        Provider::ResendObserve,
        Method::GET,
        &["emails", message],
    )?)
    .await?;
    if status.id != message {
        return Err(AppError::new(
            "response",
            "Resend did not return the selected message.",
        ));
    }
    Ok(status)
}

pub(crate) fn valid_domain(value: &str) -> bool {
    value.len() <= 253
        && value.contains('.')
        && value.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
}

fn address_domain(value: &str) -> Option<&str> {
    let (local, domain) = value.split_once('@')?;
    if value.len() <= 254
        && (1..=64).contains(&local.len())
        && valid_domain(domain)
        && !local.starts_with('.')
        && !local.ends_with('.')
        && !local.contains("..")
        && local
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".!#$%&'*+-/=?^_`{|}~".contains(&c))
    {
        Some(domain)
    } else {
        None
    }
}

fn validate_msg(input: &Send, sending_domain: &str) -> Result<()> {
    let Some(domain) = address_domain(&input.from) else {
        return Err(invalid_message());
    };
    if address_domain(&input.to).is_none()
        || input.subject.trim().is_empty()
        || input.subject.len() > 250
        || input.subject.chars().any(char::is_control)
        || input.text.trim().is_empty()
        || input.text.len() > 8 * 1024
        || input
            .text
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\r' | '\n' | '\t'))
        || input.request_id.is_nil()
    {
        return Err(invalid_message());
    }
    if !sending_domain.is_empty() && !domain.eq_ignore_ascii_case(sending_domain) {
        return Err(AppError::new(
            "validation",
            "Use an address on the sending domain configured in settings.",
        ));
    }
    Ok(())
}

fn invalid_message() -> AppError {
    AppError::new(
        "validation",
        "Check the sender, recipient, subject and message.",
    )
}

pub async fn send(profile: &Profile, input: Send) -> Result<Accepted> {
    let credential = profile.credentials.get(&Provider::Resend).ok_or_else(|| {
        AppError::new(
            "not_configured",
            "Connect the appropriate Resend credential in settings.",
        )
    })?;
    if !credential.allow_writes {
        return Err(AppError::new(
            "permission",
            "Enable confirmed writes for this credential in settings.",
        ));
    }
    validate_msg(&input, &credential.resource)?;
    let body = serde_json::json!({"from":input.from,"to":[input.to],"subject":input.subject,"text":input.text});
    let response: Accepted = transport::json(
        request(profile, Provider::Resend, Method::POST, &["emails"])?
            .header("Idempotency-Key", format!("cfdeck/{}", input.request_id))
            .json(&body),
    )
    .await?;
    uuid::Uuid::parse_str(&response.id).map_err(|_| {
        AppError::new(
            "unknown_outcome",
            "Resend did not confirm this message. Retry the same request.",
        )
    })?;
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_plain_addresses_and_never_ignores_the_configured_sender_domain() {
        let mut input = Send {
            from: "alerts@example.com".to_owned(),
            to: "inbox@example.net".to_owned(),
            subject: "Status".to_owned(),
            text: "CFDeck alert".to_owned(),
            request_id: uuid::Uuid::new_v4(),
        };
        assert!(validate_msg(&input, "EXAMPLE.COM").is_ok());
        assert!(validate_msg(&input, "example.net").is_err());
        input.to = "inbox@example.net\nBcc: other@example.net".to_owned();
        assert!(validate_msg(&input, "example.com").is_err());
    }

    #[test]
    fn reads_actual_limits_and_preserves_the_absence_of_a_daily_cap() {
        let period: UsagePeriod = serde_json::from_value(serde_json::json!({
            "used": 9, "limit": null, "sent": 7, "received": 2, "resets_at": "2026-12-06T00:00:00Z"
        }))
        .unwrap();
        assert_eq!(period.limit, None);
        assert_eq!(period.sent, 7);
    }
}
