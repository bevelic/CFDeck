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

#[tauri::command]
pub async fn cf_zones(
    vault: State<'_, Vault>,
    id: String,
    page: u32,
) -> Result<crate::core::transport::Page<crate::providers::cloudflare::Zone>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
        .zones(page)
        .await
}

#[tauri::command]
pub async fn cf_dns(
    vault: State<'_, Vault>,
    id: String,
    zone: String,
    page: u32,
) -> Result<crate::core::transport::Page<crate::providers::cloudflare::DnsRecord>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
        .dns(&zone, page)
        .await
}

#[tauri::command]
pub async fn cf_dns_change(
    vault: State<'_, Vault>,
    id: String,
    zone: String,
    change: crate::providers::cloudflare::DnsChange,
) -> Result<Option<crate::providers::cloudflare::DnsRecord>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
        .change_dns(&zone, change)
        .await
}

#[tauri::command]
pub async fn cf_ssl(
    vault: State<'_, Vault>,
    id: String,
    zone: String,
    edge_page: u32,
    origin_page: u32,
) -> Result<crate::providers::certificates::Ssl> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::cloudflare::Cloudflare::from_profile(&profile)?;
    crate::providers::certificates::ssl(&client, &zone, edge_page, origin_page).await
}

#[tauri::command]
pub async fn cf_registrations(
    vault: State<'_, Vault>,
    id: String,
    cursor: Option<String>,
) -> Result<crate::core::transport::CursorPage<crate::providers::certificates::Registration>> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::cloudflare::Cloudflare::from_profile(&profile)?;
    crate::providers::certificates::registrations(&client, cursor.as_deref()).await
}

#[tauri::command]
pub async fn cf_redirect_lists(
    vault: State<'_, Vault>,
    id: String,
) -> Result<Vec<crate::providers::redirects::RedirectList>> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::cloudflare::Cloudflare::from_profile(&profile)?;
    crate::providers::redirects::lists(&client).await
}

#[tauri::command]
pub async fn cf_redirect_items(
    vault: State<'_, Vault>,
    id: String,
    list: String,
    cursor: Option<String>,
) -> Result<crate::core::transport::CursorPage<crate::providers::redirects::RedirectItem>> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::cloudflare::Cloudflare::from_profile(&profile)?;
    crate::providers::redirects::items(&client, &list, cursor.as_deref()).await
}

#[tauri::command]
pub async fn cf_redirect_rules(
    vault: State<'_, Vault>,
    id: String,
) -> Result<crate::providers::redirects::RedirectRuleset> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::cloudflare::Cloudflare::from_profile(&profile)?;
    crate::providers::redirects::rules(&client).await
}

#[tauri::command]
pub async fn cf_redirect_change(
    vault: State<'_, Vault>,
    id: String,
    change: crate::providers::redirects::Change,
) -> Result<crate::providers::redirects::ChangeResult> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::cloudflare::Cloudflare::from_profile(&profile)?;
    crate::providers::redirects::change(&client, change).await
}

#[tauri::command]
pub async fn cf_redirect_status(
    vault: State<'_, Vault>,
    id: String,
    operation: String,
) -> Result<crate::providers::redirects::Operation> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::cloudflare::Cloudflare::from_profile(&profile)?;
    crate::providers::redirects::operation(&client, &operation).await
}

#[tauri::command]
pub async fn r2_objects(
    vault: State<'_, Vault>,
    id: String,
    bucket: String,
    prefix: String,
    cursor: Option<String>,
) -> Result<crate::providers::r2::ObjectPage> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::r2::R2::from_profile(&profile)?;
    client.list(&bucket, &prefix, cursor.as_deref()).await
}

#[tauri::command]
pub async fn r2_put(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<()> {
    use tauri::ipc::InvokeBody;
    let header = |name| {
        request
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .ok_or_else(|| AppError::new("validation", "The file metadata could not be read."))
    };
    let id = header("x-cfdeck-profile")?.to_owned();
    let bucket = header("x-cfdeck-bucket")?.to_owned();
    let key = percent_encoding::percent_decode_str(header("x-cfdeck-key")?)
        .decode_utf8()
        .map_err(|_| AppError::new("validation", "The file metadata could not be read."))?
        .into_owned();
    let media = header("x-cfdeck-media")?.to_owned();
    let InvokeBody::Raw(body) = request.body() else {
        return Err(AppError::new(
            "validation",
            "The file could not be transferred to the app.",
        ));
    };
    if body.len() > crate::providers::r2::BLOCK_BYTES {
        return Err(AppError::new(
            "validation",
            "Use multipart upload for files over 8 MiB.",
        ));
    }
    let profile = app.state::<Vault>().profile(&id)?;
    let body = body.clone();
    let client = crate::providers::r2::R2::from_profile(&profile)?;
    client.put(&bucket, &key, &media, body).await
}

#[tauri::command]
pub async fn r2_delete(
    vault: State<'_, Vault>,
    id: String,
    bucket: String,
    key: String,
) -> Result<()> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::r2::R2::from_profile(&profile)?;
    client.delete(&bucket, &key).await
}
