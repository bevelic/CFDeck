use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use super::error::{AppError, Result};

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    Cloudflare,
    Tailscale,
    Headscale,
    Pangolin,
    Resend,
    ResendObserve,
    ResendSchedule,
    R2,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum CloudflareProduct {
    Domains,
    Registrar,
    Redirects,
    Tunnel,
    Access,
    R2,
    EmailRouting,
    Workers,
    Pages,
    AiGateway,
    WorkersAi,
}

#[derive(Clone, Default, Deserialize, Serialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase", tag = "mode")]
pub enum ProxyConfig {
    #[default]
    System,
    Direct,
    Custom {
        url: String,
        username: Option<String>,
        password: Option<String>,
    },
}

#[derive(Clone, Deserialize, Serialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase")]
pub struct Credential {
    pub secret: String,
    pub resource: String,
    pub origin: Option<String>,
    pub key_id: Option<String>,
    #[serde(default)]
    pub bucket: Option<String>,
    pub allow_writes: bool,
}

impl Credential {
    pub fn validate(&self, provider: Provider) -> Result<()> {
        if self.secret.is_empty()
            || self.secret.len() > 4096
            || self
                .secret
                .chars()
                .any(|c| c.is_whitespace() || c.is_control())
            || self.resource.len() > 255
            || self.resource.chars().any(char::is_control)
        {
            return Err(AppError::new(
                "validation",
                "Check the credential and resource values.",
            ));
        }
        if matches!(provider, Provider::Cloudflare | Provider::R2)
            && !(self.resource.len() == 32 && self.resource.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err(AppError::new(
                "validation",
                "Enter the 32-character Cloudflare account ID.",
            ));
        }
        if matches!(provider, Provider::Headscale | Provider::Pangolin) {
            super::transport::https_origin(self.origin.as_deref().unwrap_or_default())?;
        }
        if provider == Provider::R2 {
            if let Some(origin) = self.origin.as_deref() {
                super::transport::https_origin(origin)?;
            }
            if let Some(bucket) = self.bucket.as_deref()
                && (bucket.is_empty() || bucket.len() > 63 || bucket.chars().any(char::is_control))
            {
                return Err(AppError::new("validation", "Enter a valid R2 bucket name."));
            }
        }
        if matches!(provider, Provider::Tailscale | Provider::Pangolin) && self.resource.is_empty()
        {
            return Err(AppError::new(
                "validation",
                "Enter the tailnet or organization identifier.",
            ));
        }
        if provider == Provider::Resend
            && !self.resource.is_empty()
            && !crate::providers::resend::valid_domain(&self.resource)
        {
            return Err(AppError::new(
                "validation",
                "Enter only the Resend sending domain.",
            ));
        }
        if provider == Provider::ResendObserve && self.allow_writes {
            return Err(AppError::new(
                "validation",
                "A Resend observation credential is only used for reading.",
            ));
        }
        if provider == Provider::R2
            && self
                .key_id
                .as_ref()
                .is_none_or(|id| id.trim().is_empty() || id.len() > 128)
        {
            return Err(AppError::new("validation", "Enter the R2 access key ID."));
        }
        Ok(())
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub proxy: ProxyConfig,
    pub credentials: BTreeMap<Provider, Credential>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cloudflare_tokens: BTreeMap<String, ScopedToken>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloudflare_default: Option<DefaultTokenPolicy>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DefaultTokenPolicy {
    pub label: Option<String>,
    // None 保留旧版行为：所有未分配专用 Token 的功能都能使用默认 Token。
    pub products: Option<Vec<CloudflareProduct>>,
}

impl DefaultTokenPolicy {
    fn allows(policy: Option<&Self>, product: CloudflareProduct) -> bool {
        policy
            .and_then(|policy| policy.products.as_ref())
            .is_none_or(|products| products.contains(&product))
    }

    fn normalize(&mut self) -> Result<()> {
        self.label = self
            .label
            .take()
            .map(|label| label.trim().to_owned())
            .filter(|label| !label.is_empty());
        if self
            .label
            .as_ref()
            .is_some_and(|label| !valid_token_label(label))
        {
            return Err(AppError::new(
                "validation",
                "Enter a token name of up to 80 characters.",
            ));
        }
        if let Some(products) = self.products.as_mut() {
            products.sort_unstable();
            products.dedup();
            if products.is_empty() {
                return Err(AppError::new(
                    "validation",
                    "Select at least one Cloudflare feature.",
                ));
            }
        }
        Ok(())
    }
}

fn valid_token_label(label: &str) -> bool {
    !label.is_empty() && label.chars().count() <= 80 && !label.chars().any(char::is_control)
}

#[derive(Clone, Deserialize, Serialize)]
pub struct ScopedToken {
    pub label: String,
    pub products: Vec<CloudflareProduct>,
    pub credential: Credential,
}

#[derive(Deserialize)]
#[serde(
    tag = "operation",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ScopedTokenChange {
    SaveDefault {
        account_id: String,
        secret: String,
        policy: DefaultTokenPolicy,
        allow_writes: bool,
    },
    Save {
        token_id: Option<String>,
        label: String,
        account_id: String,
        secret: String,
        products: Vec<CloudflareProduct>,
        allow_writes: bool,
    },
    Remove {
        token_id: String,
    },
}

impl Profile {
    pub fn cloudflare_credential(&self, product: CloudflareProduct) -> Option<&Credential> {
        self.cloudflare_tokens
            .values()
            .find(|token| token.products.contains(&product))
            .map(|token| &token.credential)
            .or_else(|| {
                self.credentials.get(&Provider::Cloudflare).filter(|_| {
                    DefaultTokenPolicy::allows(self.cloudflare_default.as_ref(), product)
                })
            })
    }

    pub fn cloudflare_account(&self) -> Option<&str> {
        self.credentials
            .get(&Provider::Cloudflare)
            .or_else(|| {
                self.cloudflare_tokens
                    .values()
                    .next()
                    .map(|token| &token.credential)
            })
            .or_else(|| self.credentials.get(&Provider::R2))
            .map(|credential| credential.resource.as_str())
    }

    pub fn require_cloudflare_account(&self, account: &str) -> Result<()> {
        if self
            .cloudflare_account()
            .is_some_and(|current| !current.eq_ignore_ascii_case(account))
        {
            return Err(AppError::new(
                "validation",
                "Use the same Cloudflare account ID for this profile. Create another profile for a different account.",
            ));
        }
        Ok(())
    }

    pub fn change_cloudflare_token(&mut self, change: ScopedTokenChange) -> Result<()> {
        let (token_id, label, account_id, secret, mut products, allow_writes) = match change {
            ScopedTokenChange::SaveDefault {
                account_id,
                secret,
                policy,
                allow_writes,
            } => {
                return self.save_cloudflare_default(
                    &account_id,
                    zeroize::Zeroizing::new(secret),
                    policy,
                    allow_writes,
                );
            }
            ScopedTokenChange::Save {
                token_id,
                label,
                account_id,
                secret,
                products,
                allow_writes,
            } => (
                token_id,
                label,
                account_id,
                zeroize::Zeroizing::new(secret),
                products,
                allow_writes,
            ),
            ScopedTokenChange::Remove { token_id } => {
                self.cloudflare_tokens
                    .remove(&token_id)
                    .ok_or_else(missing_token)?;
                return Ok(());
            }
        };
        let label = label.trim();
        products.sort_unstable();
        products.dedup();
        if !valid_token_label(label) || products.is_empty() {
            return Err(AppError::new(
                "validation",
                "Name the token and select at least one Cloudflare feature.",
            ));
        }
        self.require_cloudflare_account(&account_id)?;
        let existing = token_id
            .as_ref()
            .map(|id| self.cloudflare_tokens.get(id).ok_or_else(missing_token))
            .transpose()?;
        if self.cloudflare_tokens.iter().any(|(id, token)| {
            Some(id) != token_id.as_ref()
                && token
                    .products
                    .iter()
                    .any(|product| products.contains(product))
        }) {
            return Err(AppError::new(
                "conflict",
                "Each Cloudflare feature can use only one dedicated token. Remove its existing assignment before moving it.",
            ));
        }
        let credential = Credential {
            secret: if secret.is_empty() {
                existing
                    .map(|token| token.credential.secret.clone())
                    .unwrap_or_default()
            } else {
                secret.to_string()
            },
            resource: account_id.to_ascii_lowercase(),
            origin: None,
            key_id: None,
            bucket: None,
            allow_writes,
        };
        credential.validate(Provider::Cloudflare)?;
        let id = token_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        self.cloudflare_tokens.insert(
            id,
            ScopedToken {
                label: label.into(),
                products,
                credential,
            },
        );
        Ok(())
    }

    fn save_cloudflare_default(
        &mut self,
        account: &str,
        secret: zeroize::Zeroizing<String>,
        mut policy: DefaultTokenPolicy,
        allow_writes: bool,
    ) -> Result<()> {
        self.require_cloudflare_account(account)?;
        policy.normalize()?;
        let credential = Credential {
            secret: if secret.is_empty() {
                self.credentials
                    .get(&Provider::Cloudflare)
                    .ok_or_else(missing_token)?
                    .secret
                    .clone()
            } else {
                secret.to_string()
            },
            resource: account.to_ascii_lowercase(),
            origin: None,
            key_id: None,
            bucket: None,
            allow_writes,
        };
        credential.validate(Provider::Cloudflare)?;
        self.credentials.insert(Provider::Cloudflare, credential);
        self.cloudflare_default = Some(policy);
        Ok(())
    }
}

fn missing_token() -> AppError {
    AppError::new("not_found", "This Cloudflare token is no longer saved.")
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CredentialSummary {
    pub provider: Provider,
    pub resource: String,
    pub origin: Option<String>,
    pub bucket: Option<String>,
    pub allow_writes: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSummary {
    pub id: String,
    pub name: String,
    pub proxy_mode: &'static str,
    pub credentials: Vec<CredentialSummary>,
    pub cloudflare_tokens: Vec<ScopedTokenSummary>,
    pub cloudflare_default: Option<DefaultTokenPolicy>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopedTokenSummary {
    pub id: String,
    pub label: String,
    pub products: Vec<CloudflareProduct>,
    pub resource: String,
    pub allow_writes: bool,
}

impl ProfileSummary {
    pub fn has_cloudflare_product(&self, product: CloudflareProduct) -> bool {
        (self
            .credentials
            .iter()
            .any(|item| item.provider == Provider::Cloudflare)
            && DefaultTokenPolicy::allows(self.cloudflare_default.as_ref(), product))
            || self
                .cloudflare_tokens
                .iter()
                .any(|token| token.products.contains(&product))
    }
}

impl From<&Profile> for ProfileSummary {
    fn from(profile: &Profile) -> Self {
        Self {
            id: profile.id.clone(),
            name: profile.name.clone(),
            proxy_mode: match &profile.proxy {
                ProxyConfig::System => "system",
                ProxyConfig::Direct => "direct",
                ProxyConfig::Custom { .. } => "custom",
            },
            credentials: profile
                .credentials
                .iter()
                .map(|(provider, cred)| CredentialSummary {
                    provider: *provider,
                    resource: cred.resource.clone(),
                    origin: cred.origin.clone(),
                    bucket: cred.bucket.clone(),
                    allow_writes: cred.allow_writes,
                })
                .collect(),
            cloudflare_tokens: profile
                .cloudflare_tokens
                .iter()
                .map(|(id, token)| ScopedTokenSummary {
                    id: id.clone(),
                    label: token.label.clone(),
                    products: token.products.clone(),
                    resource: token.credential.resource.clone(),
                    allow_writes: token.credential.allow_writes,
                })
                .collect(),
            cloudflare_default: profile.cloudflare_default.clone(),
        }
    }
}
