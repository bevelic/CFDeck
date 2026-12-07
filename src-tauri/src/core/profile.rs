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
        }
    }
}
