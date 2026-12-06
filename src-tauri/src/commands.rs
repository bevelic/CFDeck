use tauri::{AppHandle, Manager, State};
use zeroize::Zeroizing;

use crate::{
    core::{
        error::{AppError, Result},
        profile::{Credential, ProfileSummary, Provider, ProxyConfig},
        vault::{Status, Vault},
    },
    providers::ProbeResult,
};

#[tauri::command]
pub fn vault_status(vault: State<'_, Vault>) -> Result<Status> {
    vault.status()
}

#[tauri::command]
pub async fn vault_unlock(app: AppHandle, password: String) -> Result<Vec<ProfileSummary>> {
    let password = Zeroizing::new(password);
    tauri::async_runtime::spawn_blocking(move || app.state::<Vault>().unlock(password))
        .await
        .map_err(|_| AppError::internal())?
}

#[tauri::command]
pub fn vault_lock(vault: State<'_, Vault>) -> Result<()> {
    vault.lock()
}

#[tauri::command]
pub fn profile_list(vault: State<'_, Vault>) -> Result<Vec<ProfileSummary>> {
    vault.profiles()
}

#[tauri::command]
pub async fn profile_create(app: AppHandle, name: String) -> Result<ProfileSummary> {
    tauri::async_runtime::spawn_blocking(move || app.state::<Vault>().create_profile(&name))
        .await
        .map_err(|_| AppError::internal())?
}

#[tauri::command]
pub async fn profile_remove(app: AppHandle, id: String) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || app.state::<Vault>().remove_profile(&id))
        .await
        .map_err(|_| AppError::internal())?
}

#[tauri::command]
pub async fn profile_credential(
    app: AppHandle,
    id: String,
    provider: Provider,
    credential: Option<Credential>,
) -> Result<ProfileSummary> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Vault>()
            .set_credential(&id, provider, credential)
    })
    .await
    .map_err(|_| AppError::internal())?
}

#[tauri::command]
pub async fn profile_proxy(
    app: AppHandle,
    id: String,
    config: ProxyConfig,
) -> Result<ProfileSummary> {
    tauri::async_runtime::spawn_blocking(move || app.state::<Vault>().set_proxy(&id, config))
        .await
        .map_err(|_| AppError::internal())?
}

#[tauri::command]
pub async fn profile_probe(vault: State<'_, Vault>, id: String) -> Result<Vec<ProbeResult>> {
    let profile = vault.profile(&id)?;
    crate::providers::probe_all(profile).await
}
