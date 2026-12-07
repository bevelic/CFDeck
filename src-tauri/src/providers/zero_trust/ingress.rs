use serde_json::{Value, json};

use super::{lifecycle::MUTATION, routes::normalized_hostname, *};

#[derive(Deserialize)]
struct RemoteConfig {
    account_id: Option<String>,
    tunnel_id: Option<String>,
    source: Option<String>,
    version: Option<u64>,
    config: Value,
}

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "camelCase")]
pub enum IngressChange {
    Add { hostname: String, service: String },
    ChangeOrigin { index: usize, service: String },
    Remove { index: usize },
}

#[derive(Serialize)]
pub struct EditableIngress {
    revision: u64,
    rows: Vec<IngressRow>,
}

#[derive(Serialize)]
struct IngressRow {
    index: usize,
    hostname: String,
    path: Option<String>,
    service: Option<String>,
}

fn invalid_config() -> AppError {
    AppError::new(
        "unsupported",
        "Manage this ingress configuration in Cloudflare.",
    )
}

fn valid_service(value: &str) -> bool {
    // 新值只允许不带凭据、查询或路径的 TCP 类源站地址。原有其它规则原样保留。
    let Ok(origin) = Url::parse(value) else {
        return false;
    };
    matches!(
        origin.scheme(),
        "http" | "https" | "tcp" | "ssh" | "rdp" | "smb"
    ) && origin.host().is_some()
        && origin.username().is_empty()
        && origin.password().is_none()
        && matches!(origin.path(), "" | "/")
        && origin.query().is_none()
        && origin.fragment().is_none()
        && !value.chars().any(|c| c.is_whitespace() || c.is_control())
        && safe_origin(value).is_some()
}

impl RemoteConfig {
    fn rules(&mut self) -> Result<&mut Vec<Value>> {
        let config = self.config.as_object_mut().ok_or_else(invalid_config)?;
        let ingress = config.entry("ingress").or_insert_with(|| json!([]));
        let rules = ingress.as_array_mut().ok_or_else(invalid_config)?;
        if rules.is_empty() {
            rules.push(json!({"service":"http_status:404"}));
        }
        // 不重排已有路径规则，也不修改兜底入口。
        if !rules.last().is_some_and(|rule| {
            rule.is_object()
                && rule.get("service").and_then(Value::as_str).is_some()
                && rule["hostname"].as_str().is_none_or(str::is_empty)
                && rule["path"].as_str().is_none_or(str::is_empty)
        }) || rules[..rules.len() - 1].iter().any(|rule| {
            !rule["hostname"]
                .as_str()
                .is_some_and(|host| !host.is_empty())
        }) {
            return Err(invalid_config());
        }
        Ok(rules)
    }

    fn apply(&mut self, change: IngressChange) -> Result<()> {
        let rules = self.rules()?;
        let fallback = rules.len() - 1;
        let invalid = || {
            AppError::new(
                "validation",
                "Enter a valid origin with a supported protocol, hostname and optional port.",
            )
        };
        match change {
            IngressChange::Add { hostname, service } => {
                let hostname = normalized_hostname(&hostname)?;
                let service = service.trim();
                if !valid_service(service) {
                    return Err(invalid());
                }
                if rules.iter().any(|rule| {
                    rule["hostname"]
                        .as_str()
                        .is_some_and(|value| value.eq_ignore_ascii_case(&hostname))
                }) {
                    return Err(AppError::http(409, None));
                }
                // 精确主机名排在匹配它的通配规则之前。其它入口的次序不变。
                let index = rules
                    .iter()
                    .position(|rule| {
                        rule["hostname"]
                            .as_str()
                            .and_then(|value| value.strip_prefix("*."))
                            .is_some_and(|suffix| {
                                hostname
                                    .strip_suffix(&suffix.to_ascii_lowercase())
                                    .is_some_and(|prefix| prefix.ends_with('.'))
                            })
                    })
                    .unwrap_or(fallback);
                rules.insert(index, json!({"hostname":hostname,"service":service}));
            }
            IngressChange::ChangeOrigin { index, service } => {
                if index >= fallback || !valid_service(service.trim()) {
                    return Err(invalid());
                }
                rules[index]["service"] = json!(service.trim());
            }
            IngressChange::Remove { index } => {
                if index >= fallback {
                    return Err(invalid_config());
                }
                rules.remove(index);
            }
        }
        Ok(())
    }
}

impl Cloudflare<'_> {
    async fn editable_config(&self, tunnel: &str) -> Result<RemoteConfig> {
        let target = self.verified_tunnel(tunnel).await?;
        if target.config_src.as_deref() != Some("cloudflare") {
            return Err(local_config());
        }
        let config: RemoteConfig =
            transport::cloudflare(self.tunnel_request(Method::GET, tunnel, &["configurations"])?)
                .await?;
        if config
            .account_id
            .as_deref()
            .is_some_and(|id| id != self.account_id())
            || config.tunnel_id.as_deref().is_some_and(|id| id != tunnel)
            || config.source.as_deref() == Some("local")
            || config.version.is_none()
        {
            return Err(invalid_config());
        }
        Ok(config)
    }

    pub async fn tunnel_editable_ingress(&self, tunnel: &str) -> Result<EditableIngress> {
        let mut config = self.editable_config(tunnel).await?;
        let revision = config.version.ok_or_else(invalid_config)?;
        let rows = config
            .rules()?
            .iter()
            .enumerate()
            .filter_map(|(index, rule)| {
                let hostname = rule["hostname"]
                    .as_str()
                    .filter(|name| !name.is_empty())?
                    .to_owned();
                Some(IngressRow {
                    index,
                    hostname,
                    path: rule["path"].as_str().map(str::to_owned),
                    service: rule["service"].as_str().and_then(safe_origin),
                })
            })
            .collect();
        Ok(EditableIngress { revision, rows })
    }

    pub async fn tunnel_change_ingress(
        &self,
        tunnel: &str,
        expected: u64,
        change: IngressChange,
    ) -> Result<()> {
        self.require_write()?;
        let _guard = MUTATION
            .try_lock()
            .map_err(|_| AppError::new("busy", "Another tunnel change is in progress."))?;
        let mut config = self.editable_config(tunnel).await?;
        if config.version != Some(expected) {
            return Err(AppError::http(409, None));
        }
        config.apply(change)?;
        let requested = config.config.as_object_mut().ok_or_else(invalid_config)?;
        // 此字段为只读。其他已存在的顶层参数、源站选项及路由不变。
        requested.remove("warp-routing");
        let result = transport::cloudflare::<Value>(
            self.tunnel_request(Method::PUT, tunnel, &["configurations"])?
                .json(&json!({"config":config.config})),
        )
        .await;
        if let Err(error) = result
            && error
                .status
                .is_some_and(|status| (400..500).contains(&status))
        {
            return Err(error);
        }
        let checked = self.editable_config(tunnel).await;
        if checked.is_ok_and(|mut observed| {
            if let Some(config) = observed.config.as_object_mut() {
                config.remove("warp-routing");
            }
            observed.version.is_some_and(|version| version > expected)
                && observed.config == config.config
        }) {
            Ok(())
        } else {
            Err(AppError::new(
                "unknown_outcome",
                "Cloudflare did not confirm the ingress change. Refresh before trying again.",
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_path_and_origin_options_and_does_not_edit_the_catch_all() {
        let mut config = RemoteConfig {
            account_id: None,
            tunnel_id: None,
            source: None,
            version: Some(5),
            config: json!({"originRequest":{"connectTimeout":5},"ingress":[
                {"hostname":"api.example.net","path":"/admin","service":"http://localhost:3000","originRequest":{"httpHostHeader":"test"}},
                {"hostname":"*.example.net","service":"http://localhost:3001"},
                {"service":"http_status:404"},
            ]}),
        };
        let original = config.config.clone();
        config
            .apply(IngressChange::Add {
                hostname: "www.example.net".to_owned(),
                service: "https://localhost:443".to_owned(),
            })
            .unwrap();
        assert_eq!(config.config["ingress"][0], original["ingress"][0]);
        assert_eq!(config.config["ingress"][2], original["ingress"][1]);
        assert_eq!(config.config["ingress"][3], original["ingress"][2]);
        assert_eq!(config.config["originRequest"], original["originRequest"]);
        assert!(config.apply(IngressChange::Remove { index: 3 }).is_err());
        assert!(!valid_service("https://user:secret@localhost"));
        assert!(!valid_service("https://localhost/internal"));
    }
}
