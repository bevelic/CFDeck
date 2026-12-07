use serde_json::{Value, json};

use super::{lifecycle::MUTATION, *};

#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct VirtualNetwork {
    id: String,
    name: String,
    comment: String,
    is_default_network: bool,
    #[serde(skip_serializing)]
    deleted_at: Option<String>,
}

#[derive(Deserialize)]
#[serde(
    tag = "operation",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum NetworkChange {
    Create {
        name: String,
        comment: String,
    },
    Edit {
        expected: NetworkSnapshot,
        name: String,
        comment: String,
    },
    MakeDefault {
        expected: NetworkSnapshot,
        former_default: String,
    },
    Remove {
        expected: NetworkSnapshot,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkSnapshot {
    id: String,
    name: String,
    comment: String,
    is_default_network: bool,
}

impl NetworkSnapshot {
    fn matches(&self, row: &VirtualNetwork) -> bool {
        self.id == row.id
            && self.name == row.name
            && self.comment == row.comment
            && self.is_default_network == row.is_default_network
            && row.deleted_at.is_none()
    }
}

fn fields<'a>(name: &'a str, comment: &'a str) -> Result<(&'a str, &'a str)> {
    let valid = |value: &str| value.len() <= 256 && !value.chars().any(char::is_control);
    let (name, comment) = (name.trim(), comment.trim());
    if !valid(name) || !valid(comment) || name.is_empty() {
        return Err(AppError::new(
            "validation",
            "Enter a virtual network name and optional comment, each up to 256 bytes.",
        ));
    }
    Ok((name, comment))
}

fn unknown() -> AppError {
    AppError::new(
        "unknown_outcome",
        "Cloudflare did not confirm the virtual network change. Refresh before trying again.",
    )
}

impl Cloudflare<'_> {
    fn vnet_request(
        &self,
        method: Method,
        network: Option<&str>,
    ) -> Result<reqwest::RequestBuilder> {
        let mut path = vec!["accounts", self.account_id(), "teamnet", "virtual_networks"];
        if let Some(network) = network {
            valid_uuid(network)?;
            path.push(network);
        }
        self.request(method, &path)
    }

    async fn read_vnet(&self, id: &str) -> Result<VirtualNetwork> {
        let row: VirtualNetwork =
            transport::cloudflare(self.vnet_request(Method::GET, Some(id))?).await?;
        if row.id != id {
            return Err(unknown());
        }
        Ok(row)
    }

    pub async fn virtual_networks(
        &self,
        page: u32,
        default_only: bool,
    ) -> Result<Page<VirtualNetwork>> {
        let mut request = self
            .vnet_request(Method::GET, None)?
            .query(&[("is_deleted", false)]);
        if default_only {
            request = request.query(&[("is_default_network", true)]);
        }
        transport::cloudflare_page(paginate(request, page)?).await
    }

    pub async fn virtual_network_change(&self, change: NetworkChange) -> Result<()> {
        self.require_write()?;
        let _guard = MUTATION
            .try_lock()
            .map_err(|_| AppError::new("busy", "Another tunnel change is in progress."))?;
        match change {
            NetworkChange::Create { name, comment } => {
                let (name, comment) = fields(&name, &comment)?;
                let created: VirtualNetwork =
                    transport::cloudflare(self.vnet_request(Method::POST, None)?.json(&json!({
                        "name":name,"comment":comment,"is_default_network":false
                    })))
                    .await?;
                let current = self.read_vnet(&created.id).await.map_err(|_| unknown())?;
                if current.name != name
                    || current.comment != comment
                    || current.deleted_at.is_some()
                    || current.is_default_network
                {
                    return Err(unknown());
                }
            }
            NetworkChange::Edit {
                expected,
                name,
                comment,
            } => {
                let (name, comment) = fields(&name, &comment)?;
                if !expected.matches(&self.read_vnet(&expected.id).await?) {
                    return Err(AppError::http(409, None));
                }
                let _: VirtualNetwork = transport::cloudflare(
                    self.vnet_request(Method::PATCH, Some(&expected.id))?
                        .json(&json!({"name":name,"comment":comment})),
                )
                .await?;
                let current = self.read_vnet(&expected.id).await.map_err(|_| unknown())?;
                if current.name != name
                    || current.comment != comment
                    || current.deleted_at.is_some()
                    || current.is_default_network != expected.is_default_network
                {
                    return Err(unknown());
                }
            }
            NetworkChange::MakeDefault {
                expected,
                former_default,
            } => {
                if expected.is_default_network
                    || !expected.matches(&self.read_vnet(&expected.id).await?)
                {
                    return Err(AppError::http(409, None));
                }
                let old = self.read_vnet(&former_default).await?;
                if !old.is_default_network || old.deleted_at.is_some() || old.id == expected.id {
                    return Err(AppError::http(409, None));
                }
                let _: VirtualNetwork = transport::cloudflare(
                    self.vnet_request(Method::PATCH, Some(&expected.id))?
                        .json(&json!({"is_default_network":true})),
                )
                .await?;
                let (current, old) = join(
                    self.read_vnet(&expected.id),
                    self.read_vnet(&former_default),
                )
                .await;
                if !current.is_ok_and(|row| row.deleted_at.is_none() && row.is_default_network)
                    || !old.is_ok_and(|row| row.deleted_at.is_none() && !row.is_default_network)
                {
                    return Err(unknown());
                }
            }
            NetworkChange::Remove { expected } => {
                if !expected.matches(&self.read_vnet(&expected.id).await?) {
                    return Err(AppError::http(409, None));
                }
                if expected.is_default_network {
                    return Err(AppError::new(
                        "validation",
                        "Set a different default before deleting this virtual network.",
                    ));
                }
                // 核实没有活跃 CIDR 路由，不把删除虚拟网络作为批量移除路由的方式。
                let routes: Page<Value> = transport::cloudflare_page(
                    self.request(
                        Method::GET,
                        &["accounts", self.account_id(), "teamnet", "routes"],
                    )?
                    .query(&[
                        ("virtual_network_id", expected.id.as_str()),
                        ("is_deleted", "false"),
                        ("per_page", "1"),
                        ("page", "1"),
                    ]),
                )
                .await?;
                if !routes.items.is_empty() || routes.total_pages.is_some_and(|pages| pages > 1) {
                    return Err(AppError::new(
                        "conflict",
                        "Move or remove the CIDR routes before deleting this virtual network.",
                    ));
                }
                let deleted: Result<VirtualNetwork> =
                    transport::cloudflare(self.vnet_request(Method::DELETE, Some(&expected.id))?)
                        .await;
                if let Err(error) = deleted
                    && error.status.is_some_and(|code| (400..500).contains(&code))
                {
                    return Err(error);
                }
                let observed: Page<VirtualNetwork> = transport::cloudflare_page(
                    self.vnet_request(Method::GET, None)?
                        .query(&[("id", expected.id.as_str()), ("is_deleted", "true")]),
                )
                .await
                .map_err(|_| unknown())?;
                if !observed.items.iter().any(|row| {
                    row.id == expected.id
                        && row.deleted_at.as_ref().is_some_and(|time| !time.is_empty())
                }) {
                    return Err(unknown());
                }
            }
        }
        Ok(())
    }
}
