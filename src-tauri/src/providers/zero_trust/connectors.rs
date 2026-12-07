use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::json;
use zeroize::{ZeroizeOnDrop, Zeroizing};

use super::{lifecycle::MUTATION, *};

// cloudflared's public TunnelToken contract encodes {a: account, t: tunnel, s: secret}.
#[derive(Deserialize, ZeroizeOnDrop)]
struct TokenPayload {
    #[serde(rename = "a")]
    account: String,
    #[serde(rename = "t")]
    tunnel: String,
    #[serde(rename = "s")]
    secret: String,
}

fn invalid_token() -> AppError {
    AppError::new(
        "response",
        "Cloudflare did not return a verified deployment token.",
    )
}

fn scoped_token(token: &str, account: &str, tunnel: &str) -> Result<TokenPayload> {
    if token.len() > 4096 {
        return Err(invalid_token());
    }
    let bytes = Zeroizing::new(STANDARD.decode(token).map_err(|_| invalid_token())?);
    let payload: TokenPayload = serde_json::from_slice(&bytes).map_err(|_| invalid_token())?;
    if payload.account != account || payload.tunnel != tunnel || payload.secret.is_empty() {
        return Err(invalid_token());
    }
    Ok(payload)
}

fn exact_connector(id: &str) -> Result<uuid::Uuid> {
    uuid::Uuid::parse_str(id)
        .ok()
        .filter(|parsed| parsed.to_string() == id && !parsed.is_nil())
        .ok_or_else(|| AppError::new("validation", "Select a valid connector ID."))
}

fn rotation_unknown() -> AppError {
    AppError::new(
        "unknown_outcome",
        "Cloudflare did not confirm the new token. Retrieve the current token and check your connectors before rotating again.",
    )
}

impl Cloudflare<'_> {
    fn disconnect_request(
        &self,
        tunnel: &str,
        connector: uuid::Uuid,
    ) -> Result<reqwest::RequestBuilder> {
        // Cloudflare removes *all* connectors if client_id is omitted.
        Ok(self
            .tunnel_request(Method::DELETE, tunnel, &["connections"])?
            .query(&[("client_id", connector.to_string())]))
    }

    pub(super) async fn tunnel_connectors(&self, tunnel: &str) -> Result<Vec<Connector>> {
        transport::cloudflare(self.tunnel_request(Method::GET, tunnel, &["connections"])?).await
    }

    pub async fn tunnel_connector(&self, tunnel: &str, connector: &str) -> Result<Connector> {
        let _ = exact_connector(connector)?;
        let result: Connector = transport::cloudflare(self.tunnel_request(
            Method::GET,
            tunnel,
            &["connectors", connector],
        )?)
        .await?;
        if result.id.as_deref() != Some(connector) {
            return Err(AppError::new(
                "response",
                "Cloudflare did not confirm the selected connector.",
            ));
        }
        Ok(result)
    }

    pub async fn tunnel_disconnect(
        &self,
        tunnel: &str,
        connector: &str,
        expected_run_at: Option<&str>,
    ) -> Result<()> {
        self.require_write()?;
        let connector_id = exact_connector(connector)?;
        let _guard = MUTATION.lock().await;
        self.verified_tunnel(tunnel).await?;
        let current = self.tunnel_connector(tunnel, connector).await?;
        if current.run_at.as_deref() != expected_run_at {
            return Err(AppError::new(
                "conflict",
                "Connector state changed. Refresh tunnel details.",
            ));
        }
        let request = self.disconnect_request(tunnel, connector_id)?;
        let result = transport::cloudflare::<serde_json::Value>(request).await;
        if let Err(e) = result
            && e.status
                .is_some_and(|status| (400..500).contains(&status) && status != 404)
        {
            return Err(e);
        }
        if self.tunnel_connectors(tunnel).await.is_ok_and(|rows| {
            rows.iter().all(|row| {
                row.id.as_deref().is_some_and(|id| {
                    exact_connector(id).is_ok_and(|parsed| parsed != connector_id)
                })
            })
        }) {
            return Ok(());
        }
        Err(AppError::new(
            "unknown_outcome",
            "The connector is still listed or could not be checked. Refresh before taking further action.",
        ))
    }

    async fn remote_tunnel(&self, tunnel: &str) -> Result<Tunnel> {
        let current = self.verified_tunnel(tunnel).await?;
        if current.config_src.as_deref() == Some("cloudflare") {
            Ok(current)
        } else {
            Err(super::local_config())
        }
    }

    async fn read_deployment_token(&self, tunnel: &str) -> Result<Zeroizing<String>> {
        let request = self.tunnel_request(Method::GET, tunnel, &["token"])?;
        let token = Zeroizing::new(transport::cloudflare::<String>(request).await?);
        scoped_token(&token, self.account_id(), tunnel)?;
        Ok(token)
    }

    pub async fn tunnel_deployment_token(&self, tunnel: &str) -> Result<String> {
        self.require_write()?;
        self.remote_tunnel(tunnel).await?;
        self.read_deployment_token(tunnel)
            .await
            .map(|token| token.to_string())
    }

    pub async fn tunnel_rotate_token(&self, tunnel: &str, expected_name: &str) -> Result<String> {
        self.require_write()?;
        let _guard = MUTATION.lock().await;
        let current = self.remote_tunnel(tunnel).await?;
        if current.name != expected_name {
            return Err(AppError::new(
                "conflict",
                "Tunnel state changed or the preview expired. Check again.",
            ));
        }
        self.read_deployment_token(tunnel).await?;
        let mut entropy = Zeroizing::new([0u8; 32]);
        getrandom::fill(&mut *entropy).map_err(|_| AppError::internal())?;
        let secret = Zeroizing::new(STANDARD.encode(entropy.as_slice()));
        let request = self
            .tunnel_request(Method::PATCH, tunnel, &[])?
            .json(&json!({"tunnel_secret": secret.as_str()}));
        let result = transport::cloudflare::<Tunnel>(request).await;
        if let Err(e) = result
            && e.status.is_some_and(|status| (400..500).contains(&status))
        {
            return Err(e);
        }
        let token = self
            .read_deployment_token(tunnel)
            .await
            .map_err(|_| rotation_unknown())?;
        let scope =
            scoped_token(&token, self.account_id(), tunnel).map_err(|_| rotation_unknown())?;
        if scope.secret != *secret {
            return Err(rotation_unknown());
        }
        Ok(token.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deployment_token_must_match_both_account_and_tunnel() {
        let token = STANDARD.encode(br#"{"a":"account-a","t":"tunnel-a","s":"test-only"}"#);
        assert!(scoped_token(&token, "account-a", "tunnel-a").is_ok());
        assert!(scoped_token(&token, "account-b", "tunnel-a").is_err());
        assert!(scoped_token(&token, "account-a", "tunnel-b").is_err());
        assert!(scoped_token("not-a-deployment-token", "account-a", "tunnel-a").is_err());
        assert!(exact_connector("").is_err());
        assert!(exact_connector("00000000-0000-0000-0000-000000000000").is_err());
    }

    #[test]
    fn disconnect_always_filters_by_one_connector() {
        let credential = crate::core::profile::Credential {
            secret: "fixture".into(),
            resource: "fixture-account".into(),
            origin: None,
            key_id: None,
            bucket: None,
            allow_writes: true,
        };
        let client = Cloudflare::fixture(Url::parse("http://127.0.0.1:1").unwrap(), &credential);
        let tunnel = "c830be5b-cd24-4ab7-8002-de55c4b626b7";
        let connector = "0998433b-b845-4683-8c7f-a80e6de456bd";
        let request = client
            .disconnect_request(tunnel, exact_connector(connector).unwrap())
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(request.method(), Method::DELETE);
        assert_eq!(
            request.url().path(),
            format!("/client/v4/accounts/fixture-account/cfd_tunnel/{tunnel}/connections")
        );
        assert_eq!(
            request.url().query(),
            Some(format!("client_id={connector}").as_str())
        );
    }
}
