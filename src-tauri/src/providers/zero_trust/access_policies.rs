use std::net::IpAddr;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Map, Value, json};

use super::{lifecycle::MUTATION, routes::normalized_hostname, *};

#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct ReusablePolicy {
    id: String,
    name: String,
    decision: String,
    app_count: Option<u32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PolicySnapshot {
    fingerprint: String,
    policy: ReusablePolicy,
    conditions: PolicyRules,
}

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "camelCase")]
pub enum PolicyChange {
    Create {
        name: String,
        decision: String,
        conditions: Conditions,
    },
    Edit {
        policy: String,
        fingerprint: String,
        name: String,
        decision: String,
        conditions: Option<Conditions>,
    },
    Remove {
        policy: String,
        fingerprint: String,
    },
}

#[derive(Deserialize)]
pub struct Conditions {
    include: Vec<Condition>,
    require: Vec<Condition>,
    exclude: Vec<Condition>,
}

#[derive(Deserialize)]
struct Condition {
    kind: String,
    value: String,
}

pub(super) fn invalid() -> AppError {
    AppError::new(
        "validation",
        "Check the Access policy name, decision and conditions.",
    )
}

pub(super) fn stale() -> AppError {
    AppError::new(
        "conflict",
        "The Access policy changed. Refresh its details.",
    )
}

pub(super) fn unconfirmed() -> AppError {
    AppError::new(
        "unknown_outcome",
        "Cloudflare did not confirm the Access policy change. Refresh before trying again.",
    )
}

pub(super) fn exact_id(id: &str) -> Result<()> {
    if !uuid::Uuid::parse_str(id).is_ok_and(|parsed| !parsed.is_nil() && parsed.to_string() == id) {
        return Err(AppError::new(
            "validation",
            "Invalid Zero Trust resource identifier.",
        ));
    }
    Ok(())
}

pub(super) fn fingerprint(raw: &Value) -> Result<String> {
    let serialized = serde_json::to_vec(raw).map_err(|_| AppError::internal())?;
    Ok(URL_SAFE_NO_PAD.encode(ring::digest::digest(&ring::digest::SHA256, &serialized)))
}

fn ip_range(raw: &str) -> bool {
    let Some((ip, prefix)) = raw.split_once('/') else {
        return false;
    };
    ip.parse::<IpAddr>().is_ok_and(|ip| {
        prefix
            .parse::<u8>()
            .is_ok_and(|prefix| prefix <= if ip.is_ipv4() { 32 } else { 128 })
    })
}

impl Condition {
    fn encode(self) -> Result<Value> {
        let value = self.value.trim();
        if value.len() > 253 || value.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return Err(invalid());
        }
        let item = match self.kind.as_str() {
            "email" => {
                let (user, domain) = value.split_once('@').ok_or_else(invalid)?;
                if user.is_empty()
                    || !user.is_ascii()
                    || user.contains(['(', ')', '<', '>', ',', ';', ':', '\\', '"', '[', ']'])
                {
                    return Err(invalid());
                }
                let domain = normalized_hostname(domain)?;
                json!({"email":{"email":format!("{user}@{domain}")}})
            }
            "email_domain" => json!({"email_domain":{"domain":normalized_hostname(value)?}}),
            "ip" if ip_range(value) => json!({"ip":{"ip":value}}),
            "geo" if value.len() == 2 && value.bytes().all(|b| b.is_ascii_alphabetic()) => {
                json!({"geo":{"country_code":value.to_ascii_uppercase()}})
            }
            "group" | "login_method" | "ip_list" | "email_list" => {
                exact_id(value)?;
                json!({(self.kind):{"id":value}})
            }
            "service_token" => {
                exact_id(value)?;
                json!({"service_token":{"token_id":value}})
            }
            "device_posture" => {
                exact_id(value)?;
                json!({"device_posture":{"integration_uid":value}})
            }
            "everyone" | "any_valid_service_token" if value.is_empty() => json!({(self.kind):{}}),
            _ => return Err(invalid()),
        };
        Ok(item)
    }
}

impl Conditions {
    pub(super) fn apply(self, payload: &mut Map<String, Value>) -> Result<()> {
        if self.include.is_empty()
            || self.include.len() + self.require.len() + self.exclude.len() > 100
        {
            return Err(invalid());
        }
        for (key, rows) in [
            ("include", self.include),
            ("require", self.require),
            ("exclude", self.exclude),
        ] {
            payload.insert(
                key.into(),
                Value::Array(
                    rows.into_iter()
                        .map(Condition::encode)
                        .collect::<Result<Vec<_>>>()?,
                ),
            );
        }
        Ok(())
    }
}

// PUT takes a full policy. Preserve every known writable field, and refuse future fields
// rather than risk resetting a condition or approval requirement that we cannot round-trip.
pub(super) fn editable_fields(raw: &Value) -> Result<Map<String, Value>> {
    let write = [
        "name",
        "decision",
        "include",
        "require",
        "exclude",
        "policy_resolution_account_id",
        "approval_groups",
        "approval_required",
        "connection_rules",
        "isolation_required",
        "mfa_config",
        "purpose_justification_prompt",
        "purpose_justification_required",
        "session_duration",
    ];
    let read_only = [
        "id",
        "created_at",
        "updated_at",
        "account_id",
        "app_count",
        "reusable",
        "precedence",
    ];
    let mut fields = Map::new();
    for (key, value) in raw.as_object().ok_or_else(invalid)? {
        if write.contains(&key.as_str()) {
            if !value.is_null() {
                fields.insert(key.clone(), value.clone());
            }
        } else if !read_only.contains(&key.as_str()) {
            return Err(AppError::new(
                "unsupported",
                "This Access policy has settings CFDeck cannot safely update.",
            ));
        }
    }
    Ok(fields)
}

pub(super) fn write_identity(
    payload: &mut Map<String, Value>,
    name: &str,
    decision: &str,
) -> Result<()> {
    let name = name.trim();
    if name.is_empty()
        || name.len() > 256
        || name.chars().any(char::is_control)
        || !matches!(decision, "allow" | "deny" | "non_identity" | "bypass")
    {
        return Err(invalid());
    }
    payload.insert("name".into(), json!(name));
    payload.insert("decision".into(), json!(decision));
    Ok(())
}

pub(super) fn confirmed(raw: &Value, expected: &Map<String, Value>) -> bool {
    expected.iter().all(|(key, value)| {
        if matches!(key.as_str(), "include" | "require" | "exclude") {
            let actual = raw[key].as_array().map_or(&[][..], Vec::as_slice);
            value.as_array().is_some_and(|expected| {
                let sorted = |rows: &[Value]| {
                    let mut values: Vec<_> = rows.iter().map(Value::to_string).collect();
                    values.sort_unstable();
                    values
                };
                sorted(expected) == sorted(actual)
            })
        } else {
            raw[key] == *value
        }
    })
}

impl Cloudflare<'_> {
    fn reusable_request(
        &self,
        method: Method,
        policy: Option<&str>,
    ) -> Result<reqwest::RequestBuilder> {
        let mut path = vec!["accounts", self.account_id(), "access", "policies"];
        if let Some(policy) = policy {
            exact_id(policy)?;
            path.push(policy);
        }
        self.request(method, &path)
    }

    pub async fn reusable_policies(&self, page: u32) -> Result<Page<ReusablePolicy>> {
        transport::cloudflare_page(paginate(self.reusable_request(Method::GET, None)?, page)?).await
    }

    pub(super) async fn reusable_raw(&self, policy: &str) -> Result<Value> {
        let raw: Value =
            transport::cloudflare(self.reusable_request(Method::GET, Some(policy))?).await?;
        if raw["id"].as_str() != Some(policy)
            || raw["reusable"].as_bool() != Some(true)
            || raw["account_id"]
                .as_str()
                .is_some_and(|id| id != self.account_id())
        {
            return Err(AppError::new(
                "response",
                "Cloudflare did not confirm the selected Access resource.",
            ));
        }
        Ok(raw)
    }

    pub async fn reusable_policy(&self, id: &str) -> Result<PolicySnapshot> {
        let raw = self.reusable_raw(id).await?;
        let rules = |kind: &str| selector_overview(raw[kind].as_array().cloned());
        let conditions = PolicyRules {
            include: rules("include"),
            require: rules("require"),
            exclude: rules("exclude"),
        };
        let fingerprint = fingerprint(&raw)?;
        let policy = serde_json::from_value(raw).map_err(|_| invalid())?;
        Ok(PolicySnapshot {
            fingerprint,
            policy,
            conditions,
        })
    }

    pub async fn change_reusable_policy(&self, change: PolicyChange) -> Result<()> {
        self.require_write()?;
        let _guard = MUTATION.lock().await;
        match change {
            PolicyChange::Create {
                name,
                decision,
                conditions,
            } => {
                let mut payload = Map::new();
                write_identity(&mut payload, &name, &decision)?;
                conditions.apply(&mut payload)?;
                let result: Value = transport::cloudflare(
                    self.reusable_request(Method::POST, None)?.json(&payload),
                )
                .await
                .map_err(|e| {
                    if e.status.is_some_and(|v| (400..500).contains(&v)) {
                        e
                    } else {
                        unconfirmed()
                    }
                })?;
                let id = result["id"].as_str().ok_or_else(unconfirmed)?;
                if self
                    .reusable_raw(id)
                    .await
                    .is_ok_and(|raw| confirmed(&raw, &payload))
                {
                    Ok(())
                } else {
                    Err(unconfirmed())
                }
            }
            PolicyChange::Edit {
                policy,
                fingerprint: old,
                name,
                decision,
                conditions,
            } => {
                let raw = self.reusable_raw(&policy).await?;
                if fingerprint(&raw)? != old {
                    return Err(stale());
                }
                let mut payload = editable_fields(&raw)?;
                write_identity(&mut payload, &name, &decision)?;
                if let Some(conditions) = conditions {
                    conditions.apply(&mut payload)?;
                }
                let result = transport::cloudflare::<Value>(
                    self.reusable_request(Method::PUT, Some(&policy))?
                        .json(&payload),
                )
                .await;
                if let Err(e) = result
                    && e.status.is_some_and(|v| (400..500).contains(&v))
                {
                    return Err(e);
                }
                if self
                    .reusable_raw(&policy)
                    .await
                    .is_ok_and(|raw| confirmed(&raw, &payload))
                {
                    Ok(())
                } else {
                    Err(unconfirmed())
                }
            }
            PolicyChange::Remove {
                policy,
                fingerprint: old,
            } => {
                let raw = self.reusable_raw(&policy).await?;
                if fingerprint(&raw)? != old {
                    return Err(stale());
                }
                if raw["app_count"].as_u64() != Some(0) {
                    return Err(AppError::new(
                        "conflict",
                        "Remove this policy from every Access app before deleting it.",
                    ));
                }
                let result = transport::cloudflare::<Value>(
                    self.reusable_request(Method::DELETE, Some(&policy))?,
                )
                .await;
                if let Err(e) = result
                    && e.status
                        .is_some_and(|v| (400..500).contains(&v) && v != 404)
                {
                    return Err(e);
                }
                if self
                    .reusable_raw(&policy)
                    .await
                    .is_err_and(|e| e.status == Some(404))
                {
                    Ok(())
                } else {
                    Err(unconfirmed())
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_edits_preserve_existing_selectors_and_approval_rules() {
        let raw = json!({"id":"fixture","account_id":"fixture","reusable":true,"name":"before","decision":"allow","include":[{"external_evaluation":{"evaluate_url":"https://verify.example.test"}}],"approval_required":true,"app_count":2});
        let mut write = editable_fields(&raw).unwrap();
        write_identity(&mut write, "after", "allow").unwrap();
        assert_eq!(write["include"], raw["include"]);
        assert_eq!(write["approval_required"], true);
        assert!(!write.contains_key("app_count"));
        assert!(editable_fields(&json!({"unrecognized_rules": true})).is_err());
        assert!(
            Condition {
                kind: "email".into(),
                value: "x@other@example.test".into()
            }
            .encode()
            .is_err()
        );
        assert_eq!(
            Condition {
                kind: "geo".into(),
                value: "jp".into()
            }
            .encode()
            .unwrap(),
            json!({"geo":{"country_code":"JP"}})
        );
    }
}
