use futures_util::future::join3;
use reqwest::{Method, RequestBuilder};
use serde::{Deserialize, Serialize};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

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
    scheduled_at: Option<String>,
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

fn read_provider(profile: &Profile) -> Provider {
    if profile.credentials.contains_key(&Provider::ResendObserve) {
        Provider::ResendObserve
    } else {
        Provider::ResendSchedule
    }
}

async fn usage(profile: &Profile) -> Result<Usage> {
    let result: UsageResponse = transport::json(request(
        profile,
        read_provider(profile),
        Method::GET,
        &["usage"],
    )?)
    .await?;
    Ok(result.emails)
}

async fn logs(profile: &Profile, cursor: Option<&str>) -> Result<Items<RequestLog>> {
    let result: Page<RequestLog> = transport::json(page(
        request(profile, read_provider(profile), Method::GET, &["logs"])?,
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
        request(profile, read_provider(profile), Method::GET, &["emails"])?,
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
    status_with(profile, read_provider(profile), message).await
}

async fn status_with(
    profile: &Profile,
    provider: Provider,
    message: &str,
) -> Result<MessageStatus> {
    uuid::Uuid::parse_str(message)
        .map_err(|_| AppError::new("validation", "Invalid Resend message identifier."))?;
    // 白名单投影，正文、主题、收件人不会经 IPC 返回。
    let status: MessageStatus = transport::json(request(
        profile,
        provider,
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

#[derive(Deserialize)]
#[serde(
    tag = "operation",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ScheduleChange {
    Reschedule { at: String, expected: String },
    Cancel { expected: String },
}

static SCHEDULE_WRITE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn future_time(value: &str, now: OffsetDateTime) -> Result<OffsetDateTime> {
    OffsetDateTime::parse(value, &Rfc3339)
        .ok()
        .filter(|at| *at > now && *at - now <= time::Duration::days(30))
        .ok_or_else(|| {
            AppError::new(
                "validation",
                "Choose a future time within the next 30 days.",
            )
        })
}

fn unchanged_schedule(status: &MessageStatus, expected: &str) -> bool {
    status.last_event.as_deref() == Some("scheduled")
        && status.scheduled_at.as_deref().is_some_and(|at| {
            let current = OffsetDateTime::parse(at, &Rfc3339).ok();
            current.is_some() && current == OffsetDateTime::parse(expected, &Rfc3339).ok()
        })
}

pub async fn change_schedule(
    profile: &Profile,
    message: &str,
    change: ScheduleChange,
) -> Result<MessageStatus> {
    let provider = Provider::ResendSchedule;
    let credential = profile.credentials.get(&provider).ok_or_else(|| {
        AppError::new(
            "not_configured",
            "Connect a Resend scheduling credential in settings.",
        )
    })?;
    if !credential.allow_writes {
        return Err(AppError::new(
            "permission",
            "Enable confirmed writes for this credential in settings.",
        ));
    }
    let _guard = SCHEDULE_WRITE
        .try_lock()
        .map_err(|_| AppError::new("busy", "Another Resend schedule change is in progress."))?;
    let now = OffsetDateTime::now_utc();
    let (expected, next) = match &change {
        ScheduleChange::Cancel { expected } => (expected, None),
        ScheduleChange::Reschedule { at, expected } => {
            (expected, Some((at, future_time(at, now)?)))
        }
    };
    let previous = future_time(expected, now)?;
    let current = status_with(profile, provider, message).await?;
    if !unchanged_schedule(&current, expected) || next.is_some_and(|(_, next)| next == previous) {
        return Err(AppError::new(
            "conflict",
            "The message schedule changed or the new time is unchanged. Refresh the message status.",
        ));
    }
    // Resend 的 sending_access 不能改期或取消；独立凭证专供这两项写操作。
    let request = match next {
        Some((at, _)) => request(profile, provider, Method::PATCH, &["emails", message])?
            .json(&serde_json::json!({"scheduled_at":at})),
        None => request(
            profile,
            provider,
            Method::POST,
            &["emails", message, "cancel"],
        )?,
    };
    if let Err(error) = transport::json::<Accepted>(request).await
        && error
            .status
            .is_some_and(|status| (400..500).contains(&status) && !matches!(status, 408 | 409))
    {
        return Err(error);
    }
    let current = status_with(profile, provider, message).await;
    current.ok().filter(|status| match next {
        Some((at, _)) => unchanged_schedule(status, at),
        None => status.last_event.as_deref() == Some("canceled"),
    }).ok_or_else(|| AppError::new("unknown_outcome", "Resend did not confirm the schedule change. Refresh the status before trying again."))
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
    if let Some(at) = &input.scheduled_at {
        future_time(at, OffsetDateTime::now_utc())?;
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
    let mut body = serde_json::json!({"from":input.from,"to":[input.to],"subject":input.subject,"text":input.text});
    if let Some(at) = input.scheduled_at {
        body["scheduled_at"] = serde_json::Value::String(at);
    }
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
    fn schedule_guard_compares_instants_and_requires_a_scheduled_event() {
        let now = OffsetDateTime::parse("2026-12-08T12:00:00Z", &Rfc3339).unwrap();
        let mut status: MessageStatus = serde_json::from_value(serde_json::json!({
            "id":"fixture", "created_at":"2026-12-08T12:00:00Z", "last_event":"scheduled",
            "scheduled_at":"2026-12-09T12:00:00Z", "to":["private@example.net"], "text":"secret fixture"
        })).unwrap();
        assert!(future_time("2027-01-07T12:00:00Z", now).is_ok());
        assert!(future_time("2027-01-07T12:00:01Z", now).is_err());
        assert!(future_time("2026-12-08T12:00:00Z", now).is_err());
        assert!(!unchanged_schedule(&status, "2026-12-09T13:00:00Z"));
        assert!(unchanged_schedule(&status, "2026-12-09T20:00:00+08:00"));
        status.last_event = Some("sent".into());
        assert!(!unchanged_schedule(&status, "2026-12-09T20:00:00+08:00"));
    }

    #[test]
    fn sending_and_observation_keys_cannot_modify_the_schedule() {
        use crate::core::profile::Credential;
        let observation = Credential {
            secret: "fixture".into(),
            resource: String::new(),
            origin: None,
            key_id: None,
            bucket: None,
            allow_writes: false,
        };
        let mut profile = Profile {
            id: "fixture".into(),
            name: "fixture".into(),
            proxy: Default::default(),
            cloudflare_tokens: Default::default(),
            cloudflare_default: None,
            credentials: [
                (Provider::ResendObserve, observation.clone()),
                (Provider::Resend, observation.clone()),
            ]
            .into(),
        };
        tauri::async_runtime::block_on(async {
            let change = || ScheduleChange::Cancel {
                expected: String::new(),
            };
            let missing = change_schedule(&profile, "fixture", change())
                .await
                .err()
                .unwrap();
            assert_eq!(missing.kind, "not_configured");
            profile
                .credentials
                .insert(Provider::ResendSchedule, observation);
            let read_only = change_schedule(&profile, "fixture", change())
                .await
                .err()
                .unwrap();
            assert_eq!(read_only.kind, "permission");
        });
    }

    #[test]
    fn checks_plain_addresses_and_never_ignores_the_configured_sender_domain() {
        let mut input = Send {
            from: "alerts@example.com".to_owned(),
            to: "inbox@example.net".to_owned(),
            subject: "Status".to_owned(),
            text: "CFDeck alert".to_owned(),
            request_id: uuid::Uuid::new_v4(),
            scheduled_at: None,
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
