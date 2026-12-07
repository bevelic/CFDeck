use futures_util::future::join4;
use reqwest::Method;
use serde::{Deserialize, Serialize};

use super::cloudflare::{Cloudflare, paginate, validate_id};
use crate::core::{
    error::{AppError, Result},
    transport::{self, Page},
};

#[derive(Deserialize, Serialize)]
pub struct Status {
    enabled: bool,
    status: Option<String>,
}

#[derive(Deserialize, Serialize)]
pub struct Address {
    id: String,
    email: String,
    verified: Option<String>,
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct Action {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    value: Vec<String>,
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct Matcher {
    #[serde(rename = "type")]
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<String>,
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
pub struct Rule {
    id: Option<String>,
    name: Option<String>,
    enabled: Option<bool>,
    source: Option<String>,
    priority: Option<u32>,
    #[serde(default)]
    actions: Vec<Action>,
    #[serde(default)]
    matchers: Vec<Matcher>,
}

#[derive(Serialize)]
struct RuleInput<'a> {
    enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    priority: Option<u32>,
    actions: [Action; 1],
    matchers: [Matcher; 1],
}

#[derive(Deserialize)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "operation"
)]
pub enum Change {
    CreateAlias {
        alias: String,
        named: Option<bool>,
        destination_id: String,
    },
    UpdateRule {
        expected: Rule,
        enabled: bool,
        destination_id: Option<String>,
    },
    DeleteRule {
        expected: Rule,
    },
    CatchAll {
        expected: Rule,
        enabled: bool,
        destination_id: Option<String>,
    },
}

#[derive(Serialize)]
pub struct View {
    status: Result<Status>,
    rules: Result<Page<Rule>>,
    catch_all: Result<Rule>,
    addresses: Result<Page<Address>>,
}

impl Cloudflare<'_> {
    async fn routing_status(&self, zone: &str) -> Result<Status> {
        transport::cloudflare(self.request(Method::GET, &["zones", zone, "email", "routing"])?)
            .await
    }

    async fn catch_all(&self, zone: &str) -> Result<Rule> {
        transport::cloudflare(self.request(
            Method::GET,
            &["zones", zone, "email", "routing", "rules", "catch_all"],
        )?)
        .await
    }

    pub async fn email_routing(
        &self,
        zone: &str,
        rules_page: u32,
        addresses_page: u32,
    ) -> Result<View> {
        self.owned_zone(zone).await?;
        let rules = paginate(
            self.request(Method::GET, &["zones", zone, "email", "routing", "rules"])?,
            rules_page,
        )?;
        let addresses = paginate(
            self.request(
                Method::GET,
                &[
                    "accounts",
                    self.account_id(),
                    "email",
                    "routing",
                    "addresses",
                ],
            )?,
            addresses_page,
        )?;
        let (status, rules, catch_all, addresses) = join4(
            self.routing_status(zone),
            transport::cloudflare_page(rules),
            self.catch_all(zone),
            transport::cloudflare_page(addresses),
        )
        .await;
        Ok(View {
            status,
            rules,
            catch_all,
            addresses,
        })
    }

    pub async fn email_add_address(&self, zone: &str, email: &str) -> Result<Address> {
        self.require_write()?;
        self.owned_zone(zone).await?;
        if !valid_mailbox(email) {
            return Err(AppError::new(
                "validation",
                "Enter a valid forwarding address.",
            ));
        }
        let path = [
            "accounts",
            self.account_id(),
            "email",
            "routing",
            "addresses",
        ];
        let created: Address = transport::cloudflare(
            self.request(Method::POST, &path)?
                .json(&serde_json::json!({"email": email})),
        )
        .await?;
        validate_id(&created.id)?;
        let current: Address = transport::cloudflare(self.request(
            Method::GET,
            &[path[0], path[1], path[2], path[3], path[4], &created.id],
        )?)
        .await?;
        if current.id != created.id || !current.email.eq_ignore_ascii_case(email) {
            return Err(AppError::new(
                "unknown_outcome",
                "Cloudflare did not confirm the forwarding address. Refresh before trying again.",
            ));
        }
        Ok(current)
    }

    async fn verified_destination(&self, id: &str) -> Result<String> {
        validate_id(id)?;
        let target: Address = transport::cloudflare(self.request(
            Method::GET,
            &[
                "accounts",
                self.account_id(),
                "email",
                "routing",
                "addresses",
                id,
            ],
        )?)
        .await?;
        if target.id != id
            || !target
                .verified
                .as_deref()
                .is_some_and(|when| !when.is_empty())
            || !valid_mailbox(&target.email)
        {
            return Err(AppError::new(
                "validation",
                "Choose a verified forwarding address.",
            ));
        }
        Ok(target.email)
    }

    pub async fn email_change(&self, zone: &str, change: Change) -> Result<Rule> {
        self.require_write()?;
        let owned = self.owned_zone(zone).await?;
        let status = self.routing_status(zone).await?;
        if !status.enabled {
            return Err(AppError::new(
                "validation",
                "Enable Email Routing in Cloudflare before editing rules.",
            ));
        }
        match change {
            Change::CreateAlias {
                alias,
                named,
                destination_id,
            } => {
                if !if named.unwrap_or(false) {
                    valid_named_alias(&alias, &owned.name)
                } else {
                    valid_alias(&alias, &owned.name)
                } {
                    return Err(AppError::new(
                        "validation",
                        "Enter a valid alias in the selected zone.",
                    ));
                }
                let destination = self.verified_destination(&destination_id).await?;
                let body = RuleInput {
                    enabled: true,
                    name: Some(&alias),
                    source: None,
                    priority: None,
                    actions: [action(Some(destination))],
                    matchers: [Matcher {
                        kind: "literal".to_owned(),
                        field: Some("to".to_owned()),
                        value: Some(alias.clone()),
                    }],
                };
                let created: Rule = transport::cloudflare(
                    self.request(Method::POST, &["zones", zone, "email", "routing", "rules"])?
                        .json(&body),
                )
                .await?;
                let Some(id) = created.id.as_deref().filter(|id| validate_id(id).is_ok()) else {
                    return Err(unconfirmed());
                };
                let confirmed: Rule = transport::cloudflare(self.request(
                    Method::GET,
                    &["zones", zone, "email", "routing", "rules", id],
                )?)
                .await
                .map_err(|_| unconfirmed())?;
                confirm(confirmed, &body)
            }
            Change::UpdateRule {
                expected,
                enabled,
                destination_id,
            } => {
                let (id, current) = self
                    .checked_forwarding_rule(zone, &owned.name, &expected)
                    .await?;
                let destination = match destination_id {
                    Some(id) => action(Some(self.verified_destination(&id).await?)),
                    None => current.actions[0].clone(),
                };
                let body = RuleInput {
                    enabled,
                    name: current.name.as_deref(),
                    source: current.source.as_deref(),
                    priority: current.priority,
                    actions: [destination],
                    matchers: [current.matchers[0].clone()],
                };
                let path = ["zones", zone, "email", "routing", "rules", id];
                let _: Rule =
                    transport::cloudflare(self.request(Method::PUT, &path)?.json(&body)).await?;
                let observed: Rule = transport::cloudflare(self.request(Method::GET, &path)?)
                    .await
                    .map_err(|_| unconfirmed())?;
                if observed.id.as_deref() != Some(id) {
                    return Err(unconfirmed());
                }
                confirm(observed, &body)
            }
            Change::DeleteRule { expected } => {
                let (id, _) = self
                    .checked_forwarding_rule(zone, &owned.name, &expected)
                    .await?;
                let path = ["zones", zone, "email", "routing", "rules", id];
                let deleted: Rule =
                    transport::cloudflare(self.request(Method::DELETE, &path)?).await?;
                if deleted.id.as_deref() != Some(id) {
                    return Err(unconfirmed());
                }
                let observed =
                    transport::cloudflare::<Rule>(self.request(Method::GET, &path)?).await;
                if observed.is_err_and(|error| error.status == Some(404)) {
                    Ok(deleted)
                } else {
                    Err(unconfirmed())
                }
            }
            Change::CatchAll {
                expected,
                enabled,
                destination_id,
            } => {
                let destination = match destination_id {
                    Some(id) => Some(self.verified_destination(&id).await?),
                    None => None,
                };
                let current = self.catch_all(zone).await?;
                // Cloudflare 没有为此 PUT 公布条件写入；比较编辑前的值，并保护 Worker 规则。
                if current != expected {
                    return Err(AppError::http(409, None));
                }
                if !can_edit_catch_all(&current) {
                    return Err(AppError::new(
                        "validation",
                        "Manage this catch-all rule in Cloudflare.",
                    ));
                }
                let body = RuleInput {
                    enabled,
                    name: current.name.as_deref(),
                    source: current.source.as_deref(),
                    priority: current.priority,
                    actions: [action(destination)],
                    matchers: [Matcher {
                        kind: "all".to_owned(),
                        field: None,
                        value: None,
                    }],
                };
                let _: Rule = transport::cloudflare(
                    self.request(
                        Method::PUT,
                        &["zones", zone, "email", "routing", "rules", "catch_all"],
                    )?
                    .json(&body),
                )
                .await?;
                confirm(
                    self.catch_all(zone).await.map_err(|_| unconfirmed())?,
                    &body,
                )
            }
        }
    }
    async fn checked_forwarding_rule<'a>(
        &self,
        zone: &str,
        domain: &str,
        expected: &'a Rule,
    ) -> Result<(&'a str, Rule)> {
        let id = expected
            .id
            .as_deref()
            .ok_or_else(|| AppError::new("validation", "Invalid email routing rule identifier."))?;
        validate_id(id)?;
        let path = ["zones", zone, "email", "routing", "rules", id];
        let current: Rule = transport::cloudflare(self.request(Method::GET, &path)?).await?;
        if current != *expected {
            return Err(AppError::http(409, None));
        }
        if !editable_forwarding_rule(&current, domain) {
            return Err(AppError::new(
                "validation",
                "Manage this email rule in Cloudflare.",
            ));
        }
        Ok((id, current))
    }
}

fn action(destination: Option<String>) -> Action {
    match destination {
        Some(email) => Action {
            kind: "forward".to_owned(),
            value: vec![email],
        },
        None => Action {
            kind: "drop".to_owned(),
            value: vec![],
        },
    }
}

fn valid_mailbox(value: &str) -> bool {
    if value.len() > 90 || value.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    value.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty() && !domain.is_empty() && !domain.contains('@')
    })
}

fn valid_alias(value: &str, zone_name: &str) -> bool {
    if !valid_mailbox(value) {
        return false;
    }
    let (local, domain) = value.split_once('@').expect("validated mailbox");
    let Some((prefix, suffix)) = local.split_once('.') else {
        return false;
    };
    domain.eq_ignore_ascii_case(zone_name)
        && (1..=24).contains(&prefix.len())
        && !prefix.starts_with('-')
        && !prefix.ends_with('-')
        && prefix
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        && (5..=16).contains(&suffix.len())
        && suffix
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

fn valid_named_alias(value: &str, zone_name: &str) -> bool {
    if !valid_mailbox(value) {
        return false;
    }
    let (local, domain) = value.split_once('@').expect("validated mailbox");
    domain.eq_ignore_ascii_case(zone_name)
        && local.len() <= 64
        && local.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'+'))
        })
}

fn editable_forwarding_rule(rule: &Rule, zone_name: &str) -> bool {
    rule.enabled.is_some()
        && matches!(rule.source.as_deref(), None | Some("api"))
        && matches!(rule.actions.as_slice(), [a] if a.kind == "forward" && a.value.len() == 1 && valid_mailbox(&a.value[0]))
        && matches!(rule.matchers.as_slice(), [m] if m.kind == "literal" && m.field.as_deref() == Some("to")
            && m.value.as_deref().is_some_and(|mail| valid_named_alias(mail,zone_name)))
}

fn can_edit_catch_all(rule: &Rule) -> bool {
    matches!(rule.actions.as_slice(), [a] if matches!(a.kind.as_str(), "drop" | "forward"))
        && matches!(rule.matchers.as_slice(), [m] if m.kind == "all")
        && rule.enabled.is_some()
        && matches!(rule.source.as_deref(), None | Some("api"))
}

fn unconfirmed() -> AppError {
    AppError::new(
        "unknown_outcome",
        "Cloudflare did not confirm the change. Check the rules before trying again.",
    )
}

fn confirm(rule: Rule, expected: &RuleInput<'_>) -> Result<Rule> {
    if rule.enabled != Some(expected.enabled)
        || expected
            .priority
            .is_some_and(|priority| rule.priority != Some(priority))
        || rule.actions != expected.actions
        || rule.matchers != expected.matchers
    {
        return Err(unconfirmed());
    }
    Ok(rule)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constrains_alias_to_zone_and_protects_email_worker_rules() {
        assert!(valid_alias("shop.1538b@harbor.example", "harbor.example"));
        assert!(!valid_alias("shop.1538b@evil.example", "harbor.example"));
        assert!(!valid_alias(
            "shop.1538b@harbor.example\n",
            "harbor.example"
        ));
        let provider_result = |kind: &str| {
            serde_json::from_value(serde_json::json!({
                "enabled": true, "actions": [{"type": kind}], "matchers": [{"type": "all"}]
            }))
            .unwrap()
        };
        assert!(can_edit_catch_all(&provider_result("drop")));
        assert!(!can_edit_catch_all(&provider_result("worker")));
        assert!(!can_edit_catch_all(&provider_result("future-action")));
    }
}
