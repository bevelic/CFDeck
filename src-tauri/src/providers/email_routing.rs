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

#[derive(Deserialize, Serialize, PartialEq, Eq)]
pub struct Action {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    value: Vec<String>,
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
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
        destination_id: String,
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
    rules: Result<Page<Vec<Rule>>>,
    catch_all: Result<Rule>,
    addresses: Result<Page<Vec<Address>>>,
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
            )?
            .query(&[("verified", true)]),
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
                destination_id,
            } => {
                if !valid_alias(&alias, &owned.name) {
                    return Err(AppError::new(
                        "validation",
                        "Generate an alias in the selected zone.",
                    ));
                }
                let destination = self.verified_destination(&destination_id).await?;
                let body = RuleInput {
                    enabled: true,
                    name: Some(&alias),
                    source: None,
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
