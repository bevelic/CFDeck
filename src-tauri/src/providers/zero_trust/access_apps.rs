use std::collections::HashSet;

use serde_json::{Map, Value, json};

use super::{
    access_policies::{editable_fields, exact_id, fingerprint},
    lifecycle::MUTATION,
    routes::normalized_hostname,
    *,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedAccessApp {
    fingerprint: String,
    name: String,
    session_duration: String,
    public_hosts: Option<Vec<String>>,
    policies: Vec<PolicyLink>,
    can_replace_links: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PolicyLink {
    id: String,
    name: String,
    reusable: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInput {
    name: String,
    session_hours: Option<u16>,
    hosts: Option<Vec<String>>,
    reusable_policies: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(
    tag = "operation",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AccessAppChange {
    Create {
        input: AppInput,
    },
    Edit {
        app: String,
        fingerprint: String,
        input: AppInput,
    },
    Remove {
        app: String,
        fingerprint: String,
        confirmed_name: String,
    },
}

fn invalid() -> AppError {
    AppError::new(
        "validation",
        "Check the Access app name, hostnames, session duration and policy selection.",
    )
}
fn unsupported() -> AppError {
    AppError::new(
        "unsupported",
        "This Access application has settings CFDeck cannot safely update.",
    )
}
fn stale() -> AppError {
    AppError::new(
        "conflict",
        "The Access application changed. Refresh its details.",
    )
}
fn unknown() -> AppError {
    AppError::new(
        "unknown_outcome",
        "Cloudflare did not confirm the Access application change. Refresh before trying again.",
    )
}

fn editable_hosts(raw: &Value) -> Option<Vec<String>> {
    let values = if let Some(rows) = raw["destinations"]
        .as_array()
        .filter(|rows| !rows.is_empty())
    {
        rows.iter()
            .map(|row| {
                if row["type"] != "public"
                    || row.as_object()?.iter().any(|(key, value)| {
                        !matches!(key.as_str(), "uri" | "type")
                            && !value.is_null()
                            && value.as_object().is_none_or(|obj| !obj.is_empty())
                    })
                {
                    return None;
                }
                row["uri"].as_str()
            })
            .collect::<Option<Vec<_>>>()?
    } else if let Some(rows) = raw["self_hosted_domains"]
        .as_array()
        .filter(|rows| !rows.is_empty())
    {
        rows.iter().map(Value::as_str).collect::<Option<Vec<_>>>()?
    } else {
        vec![raw["domain"].as_str()?]
    };
    let mut hosts = normalize_hosts(values.into_iter().map(str::to_owned).collect()).ok()?;
    if let Some(primary) = raw["domain"]
        .as_str()
        .and_then(|value| normalized_hostname(value).ok())
    {
        let position = hosts.iter().position(|host| host == &primary)?;
        hosts[..=position].rotate_right(1);
    }
    Some(hosts)
}

fn normalize_hosts(values: Vec<String>) -> Result<Vec<String>> {
    if !(1..=20).contains(&values.len()) {
        return Err(invalid());
    }
    let mut seen = HashSet::new();
    values
        .into_iter()
        .map(|value| {
            let host = normalized_hostname(&value)?;
            if !seen.insert(host.clone()) {
                return Err(invalid());
            }
            Ok(host)
        })
        .collect()
}

fn editable_app(raw: &Value) -> Result<Map<String, Value>> {
    let fields = [
        "type",
        "name",
        "domain",
        "destinations",
        "self_hosted_domains",
        "session_duration",
        "allowed_idps",
        "auto_redirect_to_identity",
        "app_launcher_visible",
        "enable_binding_cookie",
        "allow_authenticate_via_warp",
        "allow_iframe",
        "cors_headers",
        "custom_deny_message",
        "custom_deny_url",
        "custom_non_identity_deny_url",
        "custom_pages",
        "eager_redirect_cookie_setting",
        "http_only_cookie_attribute",
        "logo_url",
        "mfa_config",
        "options_preflight_bypass",
        "path_cookie_attribute",
        "read_service_tokens_from_header",
        "same_site_cookie_attribute",
        "service_auth_401_redirect",
        "skip_interstitial",
        "tags",
        "use_clientless_isolation_app_launcher_url",
    ];
    let metadata = ["id", "aud", "created_at", "updated_at", "policies"];
    let mut result = Map::new();
    for (key, value) in raw.as_object().ok_or_else(unsupported)? {
        if !value.is_null() && !metadata.contains(&key.as_str()) {
            if fields.contains(&key.as_str()) {
                result.insert(key.clone(), value.clone());
            } else {
                return Err(unsupported());
            }
        }
    }
    if !result
        .get("domain")
        .is_some_and(|row| row.as_str().is_some_and(|value| !value.is_empty()))
    {
        return Err(unsupported());
    }
    Ok(result)
}

pub(super) fn ordered_policies(raw: &Value) -> Result<Vec<&Value>> {
    let mut rows: Vec<_> = raw["policies"]
        .as_array()
        .ok_or_else(unsupported)?
        .iter()
        .collect();
    if rows.len() > 25
        || rows
            .iter()
            .any(|row| row["id"].as_str().is_none_or(|id| exact_id(id).is_err()))
    {
        return Err(unsupported());
    }
    if rows.len() > 1 && rows.iter().any(|row| row["precedence"].as_u64().is_none()) {
        return Err(unsupported());
    }
    rows.sort_by_key(|row| row["precedence"].as_u64().unwrap_or(1));
    if rows
        .windows(2)
        .any(|pair| pair[0]["precedence"] == pair[1]["precedence"])
    {
        return Err(unsupported());
    }
    Ok(rows)
}

fn named_policy_ids(raw: &Value) -> Result<Vec<String>> {
    ordered_policies(raw)?
        .iter()
        .map(|row| {
            row["id"]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(unsupported)
        })
        .collect()
}

impl Cloudflare<'_> {
    fn managed_app_request(
        &self,
        method: Method,
        app: Option<&str>,
    ) -> Result<reqwest::RequestBuilder> {
        let mut path = vec!["accounts", self.account_id(), "access", "apps"];
        if let Some(app) = app {
            exact_id(app)?;
            path.push(app);
        }
        self.request(method, &path)
    }

    pub(super) async fn managed_app_raw(&self, app: &str) -> Result<Value> {
        let raw: Value =
            transport::cloudflare(self.managed_app_request(Method::GET, Some(app))?).await?;
        if raw["id"].as_str() != Some(app) || raw["type"] != "self_hosted" {
            return Err(unsupported());
        }
        Ok(raw)
    }

    async fn embedded_policies(&self, raw: &Value) -> Result<(Vec<PolicyLink>, Vec<Value>)> {
        let rows = ordered_policies(raw)?;
        let requests = futures_util::future::join_all(
            rows.iter()
                .map(|row| self.reusable_raw(row["id"].as_str().expect("validated ID"))),
        )
        .await;
        let mut links = Vec::with_capacity(rows.len());
        let mut payload = Vec::with_capacity(rows.len());
        for (row, account) in rows.into_iter().zip(requests) {
            if row["account_id"]
                .as_str()
                .is_some_and(|id| id != self.account_id())
            {
                return Err(unsupported());
            }
            let id = row["id"].as_str().ok_or_else(unsupported)?;
            let reusable = match account {
                Ok(_) => true,
                Err(err) if err.status == Some(404) => false,
                Err(err) => return Err(err),
            };
            links.push(PolicyLink {
                id: id.to_owned(),
                name: row["name"].as_str().unwrap_or(id).to_owned(),
                reusable,
            });
            if reusable {
                payload.push(json!({"id":id,"precedence":payload.len()+1}));
            } else {
                let mut policy = editable_fields(row)?;
                if !policy.contains_key("include")
                    || !policy.contains_key("name")
                    || !policy.contains_key("decision")
                {
                    return Err(unsupported());
                }
                policy.insert("id".into(), json!(id));
                policy.insert("precedence".into(), json!(payload.len() + 1));
                payload.push(Value::Object(policy));
            }
        }
        if links.iter().any(|link| link.reusable) && links.iter().any(|link| !link.reusable) {
            return Err(unsupported());
        }
        Ok((links, payload))
    }

    pub async fn managed_access_app(
        &self,
        app: &str,
        delete_preview: bool,
    ) -> Result<ManagedAccessApp> {
        let raw = self.managed_app_raw(app).await?;
        let policies = if delete_preview {
            Vec::new()
        } else {
            editable_app(&raw)?;
            self.embedded_policies(&raw).await?.0
        };
        let can_replace_links = !delete_preview && policies.iter().all(|link| link.reusable);
        Ok(ManagedAccessApp {
            fingerprint: fingerprint(&raw)?,
            name: raw["name"].as_str().unwrap_or_default().to_owned(),
            session_duration: raw["session_duration"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            public_hosts: editable_hosts(&raw),
            policies,
            can_replace_links,
        })
    }

    async fn prepare_access_app(
        &self,
        input: AppInput,
        existing: Option<&Value>,
    ) -> Result<Map<String, Value>> {
        let name = input.name.trim();
        if name.is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
            return Err(invalid());
        }
        let mut payload = if let Some(raw) = existing {
            editable_app(raw)?
        } else {
            let mut map = Map::new();
            map.insert("type".into(), json!("self_hosted"));
            map
        };
        payload.insert("name".into(), json!(name));
        if let Some(hours) = input.session_hours {
            if !(1..=168).contains(&hours) {
                return Err(invalid());
            }
            payload.insert("session_duration".into(), json!(format!("{hours}h")));
        }
        if let Some(hosts) = input.hosts {
            if existing.is_some_and(|raw| editable_hosts(raw).is_none()) {
                return Err(unsupported());
            }
            let hosts = normalize_hosts(hosts)?;
            payload.insert("domain".into(), json!(hosts[0]));
            payload.remove("self_hosted_domains");
            payload.insert(
                "destinations".into(),
                json!(
                    hosts
                        .iter()
                        .map(|host| json!({"type":"public","uri":host}))
                        .collect::<Vec<_>>()
                ),
            );
        } else if existing.is_none() {
            return Err(invalid());
        }
        let policies = match input.reusable_policies {
            Some(ids) => {
                if !(1..=25).contains(&ids.len())
                    || ids.iter().collect::<HashSet<_>>().len() != ids.len()
                {
                    return Err(invalid());
                }
                if let Some(raw) = existing
                    && self
                        .embedded_policies(raw)
                        .await?
                        .0
                        .iter()
                        .any(|link| !link.reusable)
                {
                    return Err(unsupported());
                }
                for result in
                    futures_util::future::join_all(ids.iter().map(|id| self.reusable_raw(id))).await
                {
                    result?;
                }
                ids.into_iter()
                    .enumerate()
                    .map(|(i, id)| json!({"id":id,"precedence":i+1}))
                    .collect()
            }
            None => {
                self.embedded_policies(existing.ok_or_else(invalid)?)
                    .await?
                    .1
            }
        };
        payload.insert("policies".into(), Value::Array(policies));
        Ok(payload)
    }

    async fn verify_app_write(&self, id: &str, payload: &Map<String, Value>) -> Result<()> {
        let app = self.managed_app_raw(id).await.map_err(|_| unknown())?;
        let keys = ["domain", "name", "session_duration", "type"];
        let desired_ids: Vec<_> = payload["policies"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| row["id"].as_str())
            .collect();
        if keys
            .iter()
            .all(|key| payload.get(*key).is_none_or(|v| v == &app[*key]))
            && payload.get("destinations").is_none_or(|expected| {
                expected.as_array().is_some_and(|rows| {
                    app["destinations"].as_array().is_some_and(|observed| {
                        rows.len() == observed.len()
                            && rows.iter().all(|row| {
                                row.as_object().is_some_and(|fields| {
                                    observed.iter().any(|item| {
                                        fields.iter().all(|(key, value)| value == &item[key])
                                    })
                                })
                            })
                    })
                })
            })
            && named_policy_ids(&app).is_ok_and(|observed| observed == desired_ids)
        {
            Ok(())
        } else {
            Err(unknown())
        }
    }

    pub async fn change_access_app(&self, change: AccessAppChange) -> Result<()> {
        self.require_write()?;
        let _guard = MUTATION.lock().await;
        match change {
            AccessAppChange::Create { input } => {
                let payload = self.prepare_access_app(input, None).await?;
                let response: Value = transport::cloudflare(
                    self.managed_app_request(Method::POST, None)?.json(&payload),
                )
                .await
                .map_err(|e| {
                    if e.status.is_some_and(|code| (400..500).contains(&code)) {
                        e
                    } else {
                        unknown()
                    }
                })?;
                self.verify_app_write(response["id"].as_str().ok_or_else(unknown)?, &payload)
                    .await
            }
            AccessAppChange::Edit {
                app,
                fingerprint: old,
                input,
            } => {
                let current = self.managed_app_raw(&app).await?;
                if fingerprint(&current)? != old {
                    return Err(stale());
                }
                let payload = self.prepare_access_app(input, Some(&current)).await?;
                // 读取关联策略可能耗时。提交前再检查应用，防止覆盖较早的变更。
                if fingerprint(&self.managed_app_raw(&app).await?)? != old {
                    return Err(stale());
                }
                let response = transport::cloudflare::<Value>(
                    self.managed_app_request(Method::PUT, Some(&app))?
                        .json(&payload),
                )
                .await;
                if let Err(e) = response
                    && e.status.is_some_and(|code| (400..500).contains(&code))
                {
                    return Err(e);
                }
                self.verify_app_write(&app, &payload).await
            }
            AccessAppChange::Remove {
                app,
                fingerprint: old,
                confirmed_name,
            } => {
                let current = self.managed_app_raw(&app).await?;
                if confirmed_name.is_empty()
                    || current["name"].as_str() != Some(confirmed_name.as_str())
                    || fingerprint(&current)? != old
                {
                    return Err(stale());
                }
                let response = transport::cloudflare::<Value>(
                    self.managed_app_request(Method::DELETE, Some(&app))?,
                )
                .await;
                if let Err(e) = response
                    && e.status
                        .is_some_and(|code| (400..500).contains(&code) && code != 404)
                {
                    return Err(e);
                }
                if self
                    .managed_app_raw(&app)
                    .await
                    .is_err_and(|e| e.status == Some(404))
                {
                    Ok(())
                } else {
                    Err(unknown())
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_edits_preserve_the_primary_host_and_block_advanced_destinations() {
        assert_eq!(editable_hosts(&json!({"domain":"primary.example.test","destinations":[{"type":"public","uri":"extra.example.test"},{"type":"public","uri":"primary.example.test"}]})).unwrap(),vec!["primary.example.test","extra.example.test"]);
        assert!(editable_hosts(&json!({"domain":"public.example.test","destinations":[{"type":"public","uri":"public.example.test/path"},{"type":"private","hostname":"internal"}]})).is_none());
        assert!(
            editable_app(&json!({"domain":"example.test","scim_config":{"enabled":true}})).is_err()
        );
    }
}
