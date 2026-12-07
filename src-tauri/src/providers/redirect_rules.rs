use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::cloudflare::{Cloudflare, validate_id};
use crate::core::{
    error::{AppError, Result},
    transport,
};

const PHASE: &str = "http_request_redirect";
const KEY: &str = "http.request.full_uri";

#[derive(Deserialize)]
struct Ruleset {
    id: String,
    phase: String,
    kind: String,
    #[serde(default)]
    rules: Vec<Rule>,
}

#[derive(Deserialize)]
struct Rule {
    id: String,
    version: Option<String>,
    #[serde(rename = "ref")]
    reference: Option<String>,
    description: Option<String>,
    enabled: Option<bool>,
    expression: Option<String>,
    action: String,
    action_parameters: Option<Value>,
    // 额外的规则字段可能改变行为；遇到无法完整保留的字段时禁止编辑。
    #[serde(flatten)]
    extra: serde_json::Map<String, Value>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleSummary {
    id: String,
    description: Option<String>,
    enabled: Option<bool>,
    revision: Option<String>,
    list: String,
    editable: bool,
}

impl Rule {
    fn list(&self) -> Option<&str> {
        (self.action == "redirect")
            .then_some(self.action_parameters.as_ref()?)?
            .pointer("/from_list/name")?
            .as_str()
    }

    fn managed(&self, list: &str, reference: &str) -> bool {
        self.reference.as_deref() == Some(reference)
            && reference
                .strip_prefix("cfdeck_")
                .is_some_and(|id| validate_id(id).is_ok())
            && self.list() == Some(list)
            && self.version.is_some()
            && self.expression.as_deref() == Some(&expression(list))
            && self.action_parameters.as_ref() == Some(&action_parameters(list))
            && self.extra.keys().all(|key| key == "last_updated")
    }
}

fn expression(list: &str) -> String {
    format!("{KEY} in ${list}")
}

fn action_parameters(list: &str) -> Value {
    json!({"from_list":{"name":list,"key":KEY}})
}

fn definition(list: &str, reference: &str, description: &str, enabled: bool) -> Value {
    json!({
        "ref": reference, "description": description, "enabled": enabled, "action": "redirect",
        "expression": expression(list), "action_parameters": action_parameters(list)
    })
}

async fn entrypoint(client: &Cloudflare<'_>) -> Result<Option<Ruleset>> {
    let result = transport::cloudflare::<Ruleset>(client.request(
        Method::GET,
        &[
            "accounts",
            client.account_id(),
            "rulesets",
            "phases",
            PHASE,
            "entrypoint",
        ],
    )?)
    .await;
    match result {
        Ok(set) if set.kind == "root" && set.phase == PHASE => {
            validate_id(&set.id)?;
            Ok(Some(set))
        }
        Ok(_) => Err(AppError::new(
            "response",
            "Cloudflare returned an unexpected result.",
        )),
        Err(error) if error.status == Some(404) => Ok(None),
        Err(error) => Err(error),
    }
}

pub async fn rules(client: &Cloudflare<'_>) -> Result<Vec<RuleSummary>> {
    let Some(set) = entrypoint(client).await? else {
        return Ok(Vec::new());
    };
    Ok(set
        .rules
        .into_iter()
        .filter_map(|rule| {
            let list = rule.list()?.to_owned();
            let editable = rule
                .reference
                .as_ref()
                .is_some_and(|reference| rule.managed(&list, reference));
            Some(RuleSummary {
                editable,
                list,
                id: rule.id,
                description: rule.description,
                enabled: rule.enabled,
                revision: rule.version,
            })
        })
        .collect())
}

pub enum RuleChange {
    Attach,
    Detach {
        id: String,
        revision: String,
    },
    Access {
        id: String,
        revision: String,
        enabled: bool,
    },
}

pub async fn change(
    client: &Cloudflare<'_>,
    list_id: &str,
    list: &str,
    change: RuleChange,
) -> Result<()> {
    validate_id(list_id)?;
    if list.is_empty()
        || list.len() > 50
        || !list.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Err(AppError::new("validation", "Select a Bulk Redirect list."));
    }

    let reference = format!("cfdeck_{list_id}");
    let description = format!("CFDeck: {list}");
    let set = entrypoint(client).await?;
    let (request, expected, rule_id) = match change {
        RuleChange::Attach => {
            let rule = definition(list, &reference, &description, true);
            let req = if let Some(set) = set {
                if set.rules.iter().any(|rule| {
                    rule.list() == Some(list) || rule.reference.as_deref() == Some(&reference)
                }) {
                    return Err(AppError::http(409, None));
                }
                client
                    .request(
                        Method::POST,
                        &[
                            "accounts",
                            client.account_id(),
                            "rulesets",
                            &set.id,
                            "rules",
                        ],
                    )?
                    .json(&rule)
            } else {
                // POST 只创建不存在的账户阶段入口；永远不 PUT 整组规则。
                client
                    .request(Method::POST, &["accounts", client.account_id(), "rulesets"])?
                    .json(&json!({
                        "name":"Bulk Redirects", "kind":"root", "phase":PHASE, "rules":[rule]
                    }))
            };
            (req, true, None)
        }
        RuleChange::Detach { id, revision } => {
            validate_id(&id)?;
            let set = set.ok_or_else(|| AppError::http(409, None))?;
            let current = set
                .rules
                .iter()
                .find(|rule| rule.id == id)
                .ok_or_else(|| AppError::http(409, None))?;
            if !current.managed(list, &reference) || current.version.as_deref() != Some(&revision) {
                return Err(AppError::http(409, None));
            }
            let _: Value = transport::cloudflare(client.request(
                Method::DELETE,
                &[
                    "accounts",
                    client.account_id(),
                    "rulesets",
                    &set.id,
                    "rules",
                    &id,
                ],
            )?)
            .await?;
            if entrypoint(client).await.is_ok_and(|observed| {
                observed.is_some_and(|state| {
                    state.id == set.id && !state.rules.iter().any(|rule| rule.id == id)
                })
            }) {
                return Ok(());
            }
            return Err(AppError::new(
                "unknown_outcome",
                "Cloudflare did not confirm the rule change. Refresh before trying again.",
            ));
        }
        RuleChange::Access {
            id,
            revision,
            enabled,
        } => {
            validate_id(&id)?;
            let set = set.ok_or_else(|| AppError::http(409, None))?;
            let current = set
                .rules
                .iter()
                .find(|rule| rule.id == id)
                .ok_or_else(|| AppError::http(409, None))?;
            if !current.managed(list, &reference)
                || current.version.as_deref() != Some(&revision)
                || current.enabled == Some(enabled)
            {
                return Err(AppError::http(409, None));
            }
            let req = client
                .request(
                    Method::PATCH,
                    &[
                        "accounts",
                        client.account_id(),
                        "rulesets",
                        &set.id,
                        "rules",
                        &id,
                    ],
                )?
                .json(&definition(
                    list,
                    &reference,
                    current.description.as_deref().unwrap_or(&description),
                    enabled,
                ));
            (req, enabled, Some(id))
        }
    };

    let sent = transport::cloudflare::<Value>(request).await;
    if sent
        .as_ref()
        .is_err_and(|problem| problem.status.is_some_and(|status| status < 500))
    {
        return sent.map(|_| ());
    }
    if entrypoint(client).await.is_ok_and(|observed| {
        observed.is_some_and(|set| {
            set.rules.iter().any(|rule| {
                rule_id.as_ref().is_none_or(|id| &rule.id == id)
                    && rule.managed(list, &reference)
                    && rule.enabled == Some(expected)
            })
        })
    }) {
        Ok(())
    } else {
        Err(AppError::new(
            "unknown_outcome",
            "Cloudflare did not confirm the rule change. Refresh before trying again.",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_only_complete_managed_rules() {
        let reference = "cfdeck_00000000000000000000000000000001";
        let mut wire = definition("example_redirects", reference, "Description", false);
        wire["last_updated"] = json!("2026-12-06T00:00:00Z");
        wire["id"] = json!("00000000000000000000000000000002");
        wire["version"] = json!("3");
        let managed = |wire| {
            serde_json::from_value::<Rule>(wire)
                .unwrap()
                .managed("example_redirects", reference)
        };
        assert!(managed(wire.clone()));
        assert_eq!(
            wire["expression"],
            "http.request.full_uri in $example_redirects"
        );
        let mut changed = wire.clone();
        changed["logging"] = json!({"enabled":true});
        assert!(!managed(changed));
        let mut changed = wire.clone();
        changed["action_parameters"]["from_list"]["key"] = json!("http.request.uri");
        assert!(!managed(changed));
        wire["expression"] = json!("http.host eq \"example.org\"");
        assert!(!managed(wire));
    }
}
