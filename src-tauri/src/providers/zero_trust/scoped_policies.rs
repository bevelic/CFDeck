use serde_json::{Map, Value, json};

use super::{
    access_apps::ordered_policies,
    access_policies::{
        Conditions, confirmed, editable_fields, exact_id, fingerprint, invalid, stale, unconfirmed,
        write_identity,
    },
    lifecycle::MUTATION,
    *,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopedPolicyReview {
    app_name: String,
    fingerprint: String,
    order: Vec<PolicyPosition>,
    current: Option<EditablePolicy>,
}

#[derive(Serialize)]
struct PolicyPosition {
    id: String,
    name: String,
    precedence: i32,
}

#[derive(Serialize)]
struct EditablePolicy {
    policy: Policy,
    conditions: PolicyRules,
    editable: bool,
}

#[derive(Deserialize)]
#[serde(
    tag = "operation",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ScopedPolicyChange {
    Create {
        fingerprint: String,
        name: String,
        decision: String,
        precedence: i32,
        conditions: Conditions,
    },
    Edit {
        policy: String,
        fingerprint: String,
        name: String,
        decision: String,
        precedence: i32,
        conditions: Option<Conditions>,
    },
    Remove {
        policy: String,
        fingerprint: String,
        confirmed_name: String,
    },
}

fn shared() -> AppError {
    AppError::new(
        "unsupported",
        "Edit this shared policy under Reusable Access policies.",
    )
}

fn position_available(order: &[PolicyPosition], policy: Option<&str>, value: i32) -> Result<()> {
    if value < 1
        || order
            .iter()
            .any(|row| Some(row.id.as_str()) != policy && row.precedence == value)
    {
        return Err(AppError::new(
            "conflict",
            "Use a positive precedence number not used by another policy in this app.",
        ));
    }
    Ok(())
}

fn read_order(raw: &Value) -> Result<Vec<PolicyPosition>> {
    ordered_policies(raw)?
        .iter()
        .map(|row| {
            let id = row["id"].as_str().ok_or_else(invalid)?.to_owned();
            let precedence = row["precedence"]
                .as_i64()
                .and_then(|v| i32::try_from(v).ok())
                .filter(|v| *v > 0)
                .ok_or_else(|| {
                    AppError::new(
                        "unsupported",
                        "Could not verify the order of the Access app policies.",
                    )
                })?;
            Ok(PolicyPosition {
                name: row["name"].as_str().unwrap_or(&id).to_owned(),
                id,
                precedence,
            })
        })
        .collect()
}

impl Cloudflare<'_> {
    fn app_policy_request(
        &self,
        method: Method,
        app: &str,
        policy: Option<&str>,
    ) -> Result<reqwest::RequestBuilder> {
        exact_id(app)?;
        let mut path = vec![
            "accounts",
            self.account_id(),
            "access",
            "apps",
            app,
            "policies",
        ];
        if let Some(policy) = policy {
            exact_id(policy)?;
            path.push(policy);
        }
        self.request(method, &path)
    }

    async fn scoped_raw(&self, app: &str, policy: &str) -> Result<Value> {
        exact_id(policy)?;
        // 应用端点也能返回被引用的共享策略，必须独立确认它不属于账号策略。
        match self.reusable_raw(policy).await {
            Ok(_) => return Err(shared()),
            Err(e) if e.status == Some(404) => (),
            Err(e) => return Err(e),
        }
        let raw: Value =
            transport::cloudflare(self.app_policy_request(Method::GET, app, Some(policy))?).await?;
        if raw["id"].as_str() != Some(policy)
            || raw["reusable"].as_bool() == Some(true)
            || raw["account_id"]
                .as_str()
                .is_some_and(|account| account != self.account_id())
        {
            return Err(shared());
        }
        Ok(raw)
    }

    async fn scoped_review(
        &self,
        app: &str,
        policy: Option<&str>,
    ) -> Result<(ScopedPolicyReview, Option<Value>)> {
        let app_data = self.managed_app_raw(app).await?;
        let app_name = app_data["name"].as_str().ok_or_else(invalid)?.to_owned();
        let order = read_order(&app_data)?;
        let raw = if let Some(policy) = policy {
            let listed = order
                .iter()
                .find(|row| row.id == policy)
                .ok_or_else(stale)?;
            let raw = self.scoped_raw(app, policy).await?;
            if raw["precedence"].as_i64() != Some(i64::from(listed.precedence)) {
                return Err(stale());
            }
            Some(raw)
        } else {
            None
        };
        let fingerprint = fingerprint(&json!([self.account_id(), app, &app_name, &order, &raw]))?;
        let current = raw
            .as_ref()
            .map(|raw| {
                let policy: Policy = serde_json::from_value(raw.clone()).map_err(|_| invalid())?;
                if policy.id.is_none() || policy.name.is_none() || policy.decision.is_none() {
                    return Err(invalid());
                }
                let rules = |key: &str| selector_overview(raw[key].as_array().cloned());
                Ok(EditablePolicy {
                    policy,
                    conditions: PolicyRules {
                        include: rules("include"),
                        require: rules("require"),
                        exclude: rules("exclude"),
                    },
                    editable: editable_fields(raw).is_ok()
                        && raw["include"]
                            .as_array()
                            .is_some_and(|rules| !rules.is_empty()),
                })
            })
            .transpose()?;
        Ok((
            ScopedPolicyReview {
                app_name,
                fingerprint,
                order,
                current,
            },
            raw,
        ))
    }

    pub async fn scoped_policy_review(
        &self,
        app: &str,
        policy: Option<&str>,
    ) -> Result<ScopedPolicyReview> {
        self.require_write()?;
        Ok(self.scoped_review(app, policy).await?.0)
    }

    pub async fn change_scoped_policy(&self, app: &str, change: ScopedPolicyChange) -> Result<()> {
        self.require_write()?;
        let _guard = MUTATION.lock().await;
        let (method, policy, payload) = match change {
            ScopedPolicyChange::Create {
                fingerprint: old,
                name,
                decision,
                precedence,
                conditions,
            } => {
                let (view, _) = self.scoped_review(app, None).await?;
                if view.fingerprint != old {
                    return Err(stale());
                }
                position_available(&view.order, None, precedence)?;
                let mut payload = Map::new();
                write_identity(&mut payload, &name, &decision)?;
                conditions.apply(&mut payload)?;
                payload.insert("precedence".into(), json!(precedence));
                (Method::POST, None, Some(payload))
            }
            ScopedPolicyChange::Edit {
                policy,
                fingerprint: old,
                name,
                decision,
                precedence,
                conditions,
            } => {
                let (view, raw) = self.scoped_review(app, Some(&policy)).await?;
                if view.fingerprint != old || view.current.is_none_or(|current| !current.editable) {
                    return Err(stale());
                }
                position_available(&view.order, Some(&policy), precedence)?;
                let mut payload = editable_fields(raw.as_ref().ok_or_else(stale)?)?;
                write_identity(&mut payload, &name, &decision)?;
                if let Some(conditions) = conditions {
                    conditions.apply(&mut payload)?;
                }
                payload.insert("precedence".into(), json!(precedence));
                (Method::PUT, Some(policy), Some(payload))
            }
            ScopedPolicyChange::Remove {
                policy,
                fingerprint: old,
                confirmed_name,
            } => {
                let (view, raw) = self.scoped_review(app, Some(&policy)).await?;
                if view.fingerprint != old
                    || raw.as_ref().and_then(|row| row["name"].as_str())
                        != Some(confirmed_name.trim())
                {
                    return Err(stale());
                }
                (Method::DELETE, Some(policy), None)
            }
        };
        let mut request = self.app_policy_request(method.clone(), app, policy.as_deref())?;
        if let Some(payload) = &payload {
            request = request.json(payload);
        }
        let reply: Result<Value> = transport::cloudflare(request).await;
        let returned = match reply {
            Ok(raw) => Some(raw),
            Err(e)
                if e.status.is_some_and(|v| {
                    (400..500).contains(&v) && (method != Method::DELETE || v != 404)
                }) =>
            {
                return Err(e);
            }
            Err(_) => None,
        };
        let policy = policy
            .as_deref()
            .or_else(|| returned.as_ref().and_then(|raw| raw["id"].as_str()))
            .ok_or_else(unconfirmed)?;
        if method == Method::DELETE {
            let absent = self
                .scoped_raw(app, policy)
                .await
                .is_err_and(|e| e.status == Some(404));
            let removed = self
                .managed_app_raw(app)
                .await
                .and_then(|raw| read_order(&raw))
                .is_ok_and(|order| !order.iter().any(|row| row.id == policy));
            if absent && removed {
                return Ok(());
            }
        } else if let Some(payload) = &payload
            && self
                .scoped_review(app, Some(policy))
                .await
                .is_ok_and(|(_, raw)| raw.is_some_and(|raw| confirmed(&raw, payload)))
        {
            return Ok(());
        }
        Err(unconfirmed())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_policy_precedence_is_unique_for_the_whole_application() {
        let order = read_order(&json!({"policies":[
            {"id":"2fd550f8-0000-4000-8000-000000000002","name":"deny","precedence":20},
            {"id":"2fd550f8-0000-4000-8000-000000000001","name":"allow","precedence":10}
        ]}))
        .unwrap();
        assert!(position_available(&order, Some(&order[0].id), 10).is_ok());
        assert!(position_available(&order, Some(&order[0].id), 20).is_err());
        assert!(position_available(&order, None, 10).is_err());
        assert!(position_available(&order, None, 15).is_ok());
        assert!(read_order(&json!({"policies":[{"id":order[0].id}]})).is_err());
    }
}
