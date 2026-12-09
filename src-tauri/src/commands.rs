use tauri::{AppHandle, Manager, State};
use zeroize::Zeroizing;

use crate::{
    core::{
        error::{AppError, Result},
        profile::{
            CloudflareProduct, Credential, Profile, ProfileSummary, Provider, ProxyConfig,
            ScopedTokenChange,
        },
        vault::{Status, Vault},
    },
    providers::ProbeResult,
};

#[tauri::command]
pub async fn vault_status(app: AppHandle) -> Result<Status> {
    let vault = app.state::<Vault>();
    let status = vault.status()?;
    if status.exists && !status.unlocked {
        #[cfg(target_os = "macos")]
        {
            let opened = crate::device_key::restore_local(app.clone()).await?;
            let mut status = vault.status()?;
            status.needs_keychain_migration = !opened && !status.unlocked;
            Ok(status)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let key = crate::device_key::key(&app, false).await?;
            tauri::async_runtime::spawn_blocking(move || {
                let vault = app.state::<Vault>();
                vault.restore(key)?;
                vault.status()
            })
            .await
            .map_err(|_| AppError::internal())?
        }
    } else {
        Ok(status)
    }
}

#[tauri::command]
pub async fn vault_migrate_keychain(app: AppHandle) -> Result<Vec<ProfileSummary>> {
    #[cfg(target_os = "macos")]
    {
        crate::device_key::migrate_keychain(app).await
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        Err(AppError::new(
            "unsupported",
            "Keychain migration is only available on macOS.",
        ))
    }
}

#[tauri::command]
pub async fn vault_initialize(app: AppHandle) -> Result<Vec<ProfileSummary>> {
    let key = crate::device_key::key(&app, true).await?;
    tauri::async_runtime::spawn_blocking(move || app.state::<Vault>().initialize(key, None))
        .await
        .map_err(|_| AppError::internal())?
}

#[tauri::command]
pub async fn vault_migrate(app: AppHandle, password: String) -> Result<Vec<ProfileSummary>> {
    let password = Zeroizing::new(password);
    let key = crate::device_key::key(&app, true).await?;
    tauri::async_runtime::spawn_blocking(move || app.state::<Vault>().migrate(key, password))
        .await
        .map_err(|_| AppError::internal())?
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
pub async fn cf_scoped_token(
    app: AppHandle,
    id: String,
    change: ScopedTokenChange,
) -> Result<ProfileSummary> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Vault>().change_cloudflare_token(&id, change)
    })
    .await
    .map_err(|_| AppError::internal())?
}

#[tauri::command]
pub async fn cf_connect(
    app: AppHandle,
    id: Option<String>,
    account_id: String,
    token: String,
    allow_writes: bool,
) -> Result<ProfileSummary> {
    let credential = Credential {
        secret: token,
        resource: account_id.to_ascii_lowercase(),
        origin: None,
        key_id: None,
        bucket: None,
        allow_writes,
    };
    credential.validate(Provider::Cloudflare)?;
    let mut profile = match &id {
        Some(id) => app.state::<Vault>().profile(id)?,
        None => Profile {
            id: uuid::Uuid::new_v4().to_string(),
            name: "Cloudflare".into(),
            proxy: ProxyConfig::System,
            credentials: Default::default(),
            cloudflare_tokens: Default::default(),
            cloudflare_default: None,
        },
    };
    profile.credentials.insert(Provider::Cloudflare, credential);
    let key = if !app.state::<Vault>().status()?.unlocked {
        Some(crate::device_key::key(&app, true).await?)
    } else {
        None
    };
    tauri::async_runtime::spawn_blocking(move || {
        let vault = app.state::<Vault>();
        if let Some(id) = id {
            let credential = profile
                .credentials
                .remove(&Provider::Cloudflare)
                .ok_or_else(AppError::internal)?;
            vault.set_credential(&id, Provider::Cloudflare, Some(credential))
        } else if let Some(key) = key {
            let summary = ProfileSummary::from(&profile);
            vault.initialize(key, Some(profile))?;
            Ok(summary)
        } else {
            vault.add_profile(profile)
        }
    })
    .await
    .map_err(|_| AppError::internal())?
}

#[tauri::command]
pub async fn tailnet_devices(
    vault: State<'_, Vault>,
    id: String,
    provider: Provider,
) -> Result<Vec<crate::providers::tailnet::Device>> {
    let profile = vault.profile(&id)?;
    crate::providers::tailnet::Tailnet::from_profile(&profile, provider)?
        .devices()
        .await
}

#[tauri::command]
pub async fn tailnet_device(
    vault: State<'_, Vault>,
    id: String,
    provider: Provider,
    device: String,
) -> Result<crate::providers::tailnet::DeviceDetail> {
    let profile = vault.profile(&id)?;
    crate::providers::tailnet::Tailnet::from_profile(&profile, provider)?
        .device(&device)
        .await
}

#[tauri::command]
pub async fn tailnet_device_change(
    vault: State<'_, Vault>,
    id: String,
    provider: Provider,
    device: String,
    change: crate::providers::tailnet::DeviceChange,
) -> Result<Option<crate::providers::tailnet::DeviceDetail>> {
    let profile = vault.profile(&id)?;
    crate::providers::tailnet::Tailnet::from_profile(&profile, provider)?
        .change_device(&device, change)
        .await
}

#[tauri::command]
pub async fn tailnet_routes(
    vault: State<'_, Vault>,
    id: String,
    provider: Provider,
    device: String,
) -> Result<crate::providers::tailnet::Routes> {
    let profile = vault.profile(&id)?;
    crate::providers::tailnet::Tailnet::from_profile(&profile, provider)?
        .routes(&device)
        .await
}

#[tauri::command]
pub async fn tailnet_exit(
    vault: State<'_, Vault>,
    id: String,
    provider: Provider,
    change: crate::providers::tailnet::ExitChange,
) -> Result<crate::providers::tailnet::Routes> {
    let profile = vault.profile(&id)?;
    crate::providers::tailnet::Tailnet::from_profile(&profile, provider)?
        .change_exit(change)
        .await
}

#[tauri::command]
pub async fn cf_tunnels(
    vault: State<'_, Vault>,
    id: String,
    page: u32,
    name: Option<String>,
    status: Option<String>,
    tunnel: Option<String>,
) -> Result<crate::core::transport::Page<crate::providers::zero_trust::Tunnel>> {
    let profile = vault.profile(&id)?;
    let client =
        crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Tunnel)?;
    if let Some(tunnel) = tunnel {
        client.selected_tunnel(&tunnel).await
    } else {
        client
            .tunnels(page, name.as_deref(), status.as_deref())
            .await
    }
}

#[tauri::command]
pub async fn cf_tunnel_detail(
    vault: State<'_, Vault>,
    id: String,
    tunnel: String,
) -> Result<crate::providers::zero_trust::TunnelDetail> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Tunnel)?
        .tunnel_detail(&tunnel)
        .await
}

#[tauri::command]
pub async fn cf_tunnel_connector(
    vault: State<'_, Vault>,
    id: String,
    tunnel: String,
    connector: String,
) -> Result<crate::providers::zero_trust::Connector> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Tunnel)?
        .tunnel_connector(&tunnel, &connector)
        .await
}

#[tauri::command]
pub async fn cf_reusable_access_policies(
    vault: State<'_, Vault>,
    id: String,
    page: u32,
) -> Result<crate::core::transport::Page<crate::providers::zero_trust::ReusablePolicy>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Access)?
        .reusable_policies(page)
        .await
}

#[tauri::command]
pub async fn cf_managed_access_app(
    vault: State<'_, Vault>,
    id: String,
    app: String,
    delete_preview: bool,
) -> Result<crate::providers::zero_trust::ManagedAccessApp> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Access)?
        .managed_access_app(&app, delete_preview)
        .await
}

#[tauri::command]
pub async fn cf_managed_access_app_change(
    vault: State<'_, Vault>,
    id: String,
    change: crate::providers::zero_trust::AccessAppChange,
) -> Result<()> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Access)?
        .change_access_app(change)
        .await
}

#[tauri::command]
pub async fn cf_reusable_access_policy(
    vault: State<'_, Vault>,
    id: String,
    policy: String,
) -> Result<crate::providers::zero_trust::PolicySnapshot> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Access)?
        .reusable_policy(&policy)
        .await
}

#[tauri::command]
pub async fn cf_reusable_access_policy_change(
    vault: State<'_, Vault>,
    id: String,
    change: crate::providers::zero_trust::PolicyChange,
) -> Result<()> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Access)?
        .change_reusable_policy(change)
        .await
}

#[tauri::command]
pub async fn cf_scoped_access_policy(
    vault: State<'_, Vault>,
    id: String,
    app: String,
    policy: Option<String>,
) -> Result<crate::providers::zero_trust::ScopedPolicyReview> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Access)?
        .scoped_policy_review(&app, policy.as_deref())
        .await
}

#[tauri::command]
pub async fn cf_scoped_access_policy_change(
    vault: State<'_, Vault>,
    id: String,
    app: String,
    change: crate::providers::zero_trust::ScopedPolicyChange,
) -> Result<()> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Access)?
        .change_scoped_policy(&app, change)
        .await
}

#[tauri::command]
pub async fn cf_tunnel_dns_binding(
    vault: State<'_, Vault>,
    id: String,
    tunnel: String,
    zone: String,
    hostname: String,
) -> Result<crate::providers::zero_trust::TunnelBinding> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Tunnel)?
        .tunnel_dns_binding(&tunnel, &zone, &hostname)
        .await
}

#[tauri::command]
pub async fn cf_tunnel_dns_binding_change(
    vault: State<'_, Vault>,
    id: String,
    tunnel: String,
    zone: String,
    hostname: String,
    change: crate::providers::zero_trust::BindingChange,
) -> Result<()> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Tunnel)?
        .tunnel_change_binding(&tunnel, &zone, &hostname, change)
        .await
}

#[tauri::command]
pub async fn cf_tunnel_disconnect(
    vault: State<'_, Vault>,
    id: String,
    tunnel: String,
    connector: String,
    expected_run_at: Option<String>,
) -> Result<()> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Tunnel)?
        .tunnel_disconnect(&tunnel, &connector, expected_run_at.as_deref())
        .await
}

#[tauri::command]
pub async fn cf_tunnel_deployment_token(
    vault: State<'_, Vault>,
    id: String,
    tunnel: String,
) -> Result<String> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Tunnel)?
        .tunnel_deployment_token(&tunnel)
        .await
}

#[tauri::command]
pub async fn cf_tunnel_rotate_token(
    vault: State<'_, Vault>,
    id: String,
    tunnel: String,
    expected_name: String,
) -> Result<String> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Tunnel)?
        .tunnel_rotate_token(&tunnel, &expected_name)
        .await
}

#[tauri::command]
pub async fn cf_tunnel_delete_preview(
    vault: State<'_, Vault>,
    id: String,
    tunnel: String,
) -> Result<crate::providers::zero_trust::DeletePreview> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Tunnel)?
        .tunnel_delete_preview(&id, &tunnel)
        .await
}

#[tauri::command]
pub async fn cf_tunnel_delete(
    vault: State<'_, Vault>,
    id: String,
    tunnel: String,
    confirmation: String,
    acknowledge: bool,
) -> Result<()> {
    let confirmation = uuid::Uuid::parse_str(&confirmation)
        .map_err(|_| AppError::new("validation", "Invalid tunnel confirmation."))?;
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Tunnel)?
        .tunnel_delete(&id, &tunnel, confirmation, acknowledge)
        .await
}

#[tauri::command]
pub async fn cf_tunnel_deleted(
    vault: State<'_, Vault>,
    id: String,
    tunnel: String,
) -> Result<bool> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Tunnel)?
        .tunnel_deleted(&tunnel)
        .await
}

#[tauri::command]
pub async fn cf_tunnel_create(
    vault: State<'_, Vault>,
    id: String,
    name: String,
) -> Result<crate::providers::zero_trust::Tunnel> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Tunnel)?
        .tunnel_create(&name)
        .await
}

#[tauri::command]
pub async fn cf_tunnel_rename(
    vault: State<'_, Vault>,
    id: String,
    tunnel: String,
    previous: String,
    name: String,
) -> Result<crate::providers::zero_trust::Tunnel> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Tunnel)?
        .tunnel_rename(&tunnel, &previous, &name)
        .await
}

#[tauri::command]
pub async fn cf_tunnel_private_routes(
    vault: State<'_, Vault>,
    id: String,
    tunnel: String,
    page: u32,
) -> Result<crate::providers::zero_trust::PrivateRoutes> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Tunnel)?
        .tunnel_private_routes(&tunnel, page)
        .await
}

#[tauri::command]
pub async fn cf_tunnel_route_change(
    vault: State<'_, Vault>,
    id: String,
    tunnel: String,
    change: crate::providers::zero_trust::RouteChange,
) -> Result<()> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Tunnel)?
        .tunnel_route_change(&tunnel, change)
        .await
}

#[tauri::command]
pub async fn cf_virtual_networks(
    vault: State<'_, Vault>,
    id: String,
    page: u32,
    default_only: Option<bool>,
) -> Result<crate::core::transport::Page<crate::providers::zero_trust::VirtualNetwork>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Tunnel)?
        .virtual_networks(page, default_only.unwrap_or(false))
        .await
}

#[tauri::command]
pub async fn cf_virtual_network_change(
    vault: State<'_, Vault>,
    id: String,
    change: crate::providers::zero_trust::NetworkChange,
) -> Result<()> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Tunnel)?
        .virtual_network_change(change)
        .await
}

#[tauri::command]
pub async fn cf_tunnel_editable_ingress(
    vault: State<'_, Vault>,
    id: String,
    tunnel: String,
) -> Result<crate::providers::zero_trust::EditableIngress> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Tunnel)?
        .tunnel_editable_ingress(&tunnel)
        .await
}

#[tauri::command]
pub async fn cf_tunnel_change_ingress(
    vault: State<'_, Vault>,
    id: String,
    tunnel: String,
    revision: u64,
    change: crate::providers::zero_trust::IngressChange,
) -> Result<()> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Tunnel)?
        .tunnel_change_ingress(&tunnel, revision, change)
        .await
}

#[tauri::command]
pub async fn cf_access_apps(
    vault: State<'_, Vault>,
    id: String,
    page: u32,
) -> Result<crate::core::transport::Page<crate::providers::zero_trust::AccessApp>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Access)?
        .access_apps(page)
        .await
}

#[tauri::command]
pub async fn cf_access_policy_detail(
    vault: State<'_, Vault>,
    id: String,
    app: String,
    policy: String,
) -> Result<crate::providers::zero_trust::PolicyRules> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Access)?
        .access_policy_detail(&app, &policy)
        .await
}

#[tauri::command]
pub async fn cf_access_app_detail(
    vault: State<'_, Vault>,
    id: String,
    app: String,
) -> Result<crate::providers::zero_trust::AppDetail> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Access)?
        .access_app_detail(&app)
        .await
}

#[tauri::command]
pub async fn cf_access_policies(
    vault: State<'_, Vault>,
    id: String,
    app: String,
    page: u32,
) -> Result<crate::core::transport::Page<crate::providers::zero_trust::Policy>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Access)?
        .access_policies(&app, page)
        .await
}

#[tauri::command]
pub async fn pangolin_sites(
    vault: State<'_, Vault>,
    id: String,
    page: u32,
) -> Result<crate::core::transport::Page<crate::providers::pangolin::Site>> {
    let profile = vault.profile(&id)?;
    crate::providers::pangolin::Pangolin::from_profile(&profile)?
        .sites(page)
        .await
}

#[tauri::command]
pub async fn pangolin_resources(
    vault: State<'_, Vault>,
    id: String,
    page: u32,
) -> Result<crate::core::transport::Page<crate::providers::pangolin::Resource>> {
    let profile = vault.profile(&id)?;
    crate::providers::pangolin::Pangolin::from_profile(&profile)?
        .resources(page)
        .await
}

#[tauri::command]
pub async fn pangolin_domains(
    vault: State<'_, Vault>,
    id: String,
) -> Result<Vec<crate::providers::pangolin::Domain>> {
    let profile = vault.profile(&id)?;
    crate::providers::pangolin::Pangolin::from_profile(&profile)?
        .domains()
        .await
}

#[tauri::command]
pub async fn pangolin_public_detail(
    vault: State<'_, Vault>,
    id: String,
    resource: u64,
    page: u32,
) -> Result<crate::providers::pangolin::PublicDetail> {
    let profile = vault.profile(&id)?;
    crate::providers::pangolin::Pangolin::from_profile(&profile)?
        .public_detail(resource, page)
        .await
}

#[tauri::command]
pub async fn pangolin_public_change(
    vault: State<'_, Vault>,
    id: String,
    change: crate::providers::pangolin::PublicChange,
) -> Result<Option<crate::providers::pangolin::Resource>> {
    let profile = vault.profile(&id)?;
    crate::providers::pangolin::Pangolin::from_profile(&profile)?
        .public_change(change)
        .await
}

#[tauri::command]
pub async fn pangolin_private_resources(
    vault: State<'_, Vault>,
    id: String,
    page: u32,
) -> Result<crate::core::transport::Page<crate::providers::pangolin::PrivateResource>> {
    let profile = vault.profile(&id)?;
    crate::providers::pangolin::Pangolin::from_profile(&profile)?
        .private_resources(page)
        .await
}

#[tauri::command]
pub async fn cf_ai_neurons(
    vault: State<'_, Vault>,
    id: String,
) -> Result<crate::providers::workers_ai::DailyNeurons> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::WorkersAi)?
        .neurons_today()
        .await
}

#[tauri::command]
pub async fn cf_ai_catalog(
    vault: State<'_, Vault>,
    id: String,
    search: String,
    page: u32,
) -> Result<crate::core::transport::Page<crate::providers::workers_ai::CatalogModel>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::WorkersAi)?
        .model_catalog(&search, page)
        .await
}

#[tauri::command]
pub async fn cf_ai_embed(
    vault: State<'_, Vault>,
    id: String,
    text: String,
) -> Result<crate::providers::workers_ai::EmbeddingResult> {
    let text = zeroize::Zeroizing::new(text);
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::WorkersAi)?
        .embed_text(&text)
        .await
}

#[tauri::command]
pub async fn cf_ai_transcribe(
    app: AppHandle,
    request: tauri::ipc::Request<'_>,
) -> Result<crate::providers::workers_ai::Transcript> {
    let tauri::ipc::InvokeBody::Raw(audio) = request.body() else {
        return Err(AppError::new(
            "validation",
            "The file could not be transferred to the app.",
        ));
    };
    let profile = app
        .state::<Vault>()
        .profile(r2_header(&request, "x-cfdeck-profile")?)?;
    let audio = crate::providers::workers_ai::private_audio(audio)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::WorkersAi)?
        .transcribe(&audio)
        .await
}

#[tauri::command]
pub async fn cf_gateways(
    vault: State<'_, Vault>,
    id: String,
    page: u32,
) -> Result<crate::core::transport::Page<crate::providers::gateway::Gateway>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::AiGateway)?
        .gateways(page)
        .await
}

#[tauri::command]
pub async fn cf_gateway_analytics(
    vault: State<'_, Vault>,
    id: String,
    gateway: String,
    range: Option<crate::providers::gateway::AnalyticsRange>,
) -> Result<Option<crate::providers::gateway::Analytics>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::AiGateway)?
        .gateway_analytics(&gateway, range.unwrap_or_default())
        .await
}

#[tauri::command]
pub async fn cf_gateway_logs(
    vault: State<'_, Vault>,
    id: String,
    gateway: String,
    page: u32,
) -> Result<crate::providers::gateway::Logs> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::AiGateway)?
        .gateway_logs(&gateway, page)
        .await
}

#[tauri::command]
pub async fn cf_gateway_routes(
    vault: State<'_, Vault>,
    id: String,
    gateway: String,
    page: u32,
) -> Result<crate::core::transport::Page<crate::providers::gateway::Route>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::AiGateway)?
        .gateway_routes(&gateway, page)
        .await
}

#[tauri::command]
pub async fn cf_gateway_history(
    vault: State<'_, Vault>,
    id: String,
    gateway: String,
    route: String,
    kind: crate::providers::gateway::HistoryKind,
    page: u32,
) -> Result<crate::providers::gateway::HistoryBatch> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::AiGateway)?
        .gateway_history(&gateway, &route, kind, page)
        .await
}

#[tauri::command]
pub async fn cf_workers(
    vault: State<'_, Vault>,
    id: String,
) -> Result<Vec<crate::providers::deployments::Worker>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Workers)?
        .workers()
        .await
}

#[tauri::command]
pub async fn cf_worker_detail(
    vault: State<'_, Vault>,
    id: String,
    script: String,
) -> Result<crate::providers::deployments::WorkerDetail> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Workers)?
        .worker_detail(&script)
        .await
}

#[tauri::command]
pub async fn cf_worker_versions(
    vault: State<'_, Vault>,
    id: String,
    script: String,
    page: u32,
) -> Result<Vec<crate::providers::deployments::WorkerRelease>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Workers)?
        .worker_versions(&script, page)
        .await
}

#[tauri::command]
pub async fn cf_worker_bindings(
    vault: State<'_, Vault>,
    id: String,
    script: String,
    version: uuid::Uuid,
) -> Result<Vec<crate::providers::deployments::WorkerBinding>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Workers)?
        .worker_bindings(&script, version)
        .await
}

#[tauri::command]
pub async fn cf_worker_rollback(
    vault: State<'_, Vault>,
    id: String,
    script: String,
    version: uuid::Uuid,
    expected_current: uuid::Uuid,
) -> Result<crate::providers::deployments::WorkerDeployment> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Workers)?
        .worker_rollback(&script, version, expected_current)
        .await
}

#[tauri::command]
pub async fn cf_worker_zone_routes(
    vault: State<'_, Vault>,
    id: String,
    script: String,
    zone: String,
) -> Result<Vec<crate::providers::deployments::WorkerRoute>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Workers)?
        .worker_zone_routes(&zone, &script)
        .await
}

#[tauri::command]
pub async fn cf_pages_projects(
    vault: State<'_, Vault>,
    id: String,
    page: u32,
) -> Result<crate::core::transport::Page<crate::providers::deployments::Project>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Pages)?
        .pages_projects(page)
        .await
}

#[tauri::command]
pub async fn cf_pages_detail(
    vault: State<'_, Vault>,
    id: String,
    project: String,
    deployment_page: u32,
    domain_page: u32,
) -> Result<crate::providers::deployments::PagesDetail> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Pages)?
        .pages_detail(&project, deployment_page, domain_page)
        .await
}

#[tauri::command]
pub async fn cf_pages_rollback(
    vault: State<'_, Vault>,
    id: String,
    project: String,
    deployment: String,
    expected_current: String,
) -> Result<crate::providers::deployments::PagesDeployment> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Pages)?
        .pages_rollback(&project, &deployment, &expected_current)
        .await
}

#[tauri::command]
pub async fn cf_pages_domain_change(
    vault: State<'_, Vault>,
    id: String,
    project: String,
    change: crate::providers::deployments::PagesDomainChange,
) -> Result<()> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Pages)?
        .pages_domain_change(&project, change)
        .await
}

#[tauri::command]
pub async fn cf_pages_retry(
    vault: State<'_, Vault>,
    id: String,
    project: String,
    deployment: String,
) -> Result<crate::providers::deployments::PagesDeployment> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Pages)?
        .pages_retry(&project, &deployment)
        .await
}

#[tauri::command]
pub async fn resend_message_status(
    vault: State<'_, Vault>,
    id: String,
    message: String,
) -> Result<crate::providers::resend::MessageStatus> {
    let profile = vault.profile(&id)?;
    crate::providers::resend::message_status(&profile, &message).await
}

#[tauri::command]
pub async fn resend_change_schedule(
    vault: State<'_, Vault>,
    id: String,
    message: String,
    change: crate::providers::resend::ScheduleChange,
) -> Result<crate::providers::resend::MessageStatus> {
    let profile = vault.profile(&id)?;
    crate::providers::resend::change_schedule(&profile, &message, change).await
}

#[tauri::command]
pub async fn resend_observe(
    vault: State<'_, Vault>,
    id: String,
    log_cursor: Option<String>,
    mail_cursor: Option<String>,
) -> Result<crate::providers::resend::Overview> {
    let profile = vault.profile(&id)?;
    Ok(
        crate::providers::resend::observe(&profile, log_cursor.as_deref(), mail_cursor.as_deref())
            .await,
    )
}

#[tauri::command]
pub async fn resend_send(
    vault: State<'_, Vault>,
    id: String,
    input: crate::providers::resend::Send,
) -> Result<crate::providers::resend::Accepted> {
    let profile = vault.profile(&id)?;
    crate::providers::resend::send(&profile, input).await
}

#[tauri::command]
pub async fn cf_email_routing(
    vault: State<'_, Vault>,
    id: String,
    zone: String,
    rules_page: u32,
    addresses_page: u32,
) -> Result<crate::providers::email_routing::View> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(
        &profile,
        CloudflareProduct::EmailRouting,
    )?
    .email_routing(&zone, rules_page, addresses_page)
    .await
}

#[tauri::command]
pub async fn cf_email_add_address(
    vault: State<'_, Vault>,
    id: String,
    zone: String,
    email: String,
) -> Result<crate::providers::email_routing::Address> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(
        &profile,
        CloudflareProduct::EmailRouting,
    )?
    .email_add_address(&zone, &email)
    .await
}

#[tauri::command]
pub async fn cf_email_change(
    vault: State<'_, Vault>,
    id: String,
    zone: String,
    change: crate::providers::email_routing::Change,
) -> Result<crate::providers::email_routing::Rule> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(
        &profile,
        CloudflareProduct::EmailRouting,
    )?
    .email_change(&zone, change)
    .await
}

#[tauri::command]
pub async fn cf_zones(
    vault: State<'_, Vault>,
    id: String,
    page: u32,
    product: Option<CloudflareProduct>,
) -> Result<crate::core::transport::Page<crate::providers::cloudflare::Zone>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(
        &profile,
        product.unwrap_or(CloudflareProduct::Domains),
    )?
    .zones(page)
    .await
}

#[tauri::command]
pub async fn cf_domain_search(
    vault: State<'_, Vault>,
    query: String,
    include_records: bool,
    include_tunnels: bool,
) -> Result<crate::providers::domain_search::SearchResult> {
    crate::providers::domain_search::search(&vault, &query, include_records, include_tunnels).await
}

#[tauri::command]
pub async fn cf_record(
    vault: State<'_, Vault>,
    id: String,
    zone: String,
    record: String,
) -> Result<crate::providers::cloudflare::DnsRecord> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Domains)?
        .record(&zone, &record)
        .await
}

#[tauri::command]
pub async fn cf_dns(
    vault: State<'_, Vault>,
    id: String,
    zone: String,
    page: u32,
    filter: Option<crate::providers::cloudflare::DnsFilter>,
) -> Result<crate::core::transport::Page<crate::providers::cloudflare::DnsRecord>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Domains)?
        .dns(&zone, page, filter)
        .await
}

#[tauri::command]
pub async fn cf_dns_search(
    vault: State<'_, Vault>,
    id: String,
    filter: crate::providers::cloudflare::DnsFilter,
) -> Result<crate::providers::cloudflare::DnsSearchResult> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Domains)?
        .search_dns(filter)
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
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Domains)?
        .change_dns(&zone, change)
        .await
}

#[tauri::command]
pub async fn cf_dns_export(
    app: AppHandle,
    vault: State<'_, Vault>,
    id: String,
    zone: String,
) -> Result<bool> {
    let profile = vault.profile(&id)?;
    let (name, data) = crate::providers::cloudflare::Cloudflare::for_product(
        &profile,
        CloudflareProduct::Domains,
    )?
    .export_zone(&zone)
    .await?;
    crate::native::save_artifact(
        app,
        download_name(&format!("{name}.zone")),
        std::io::Cursor::new(data),
        || AppError::new("io", "The DNS zone file could not be saved."),
    )
    .await
}

#[tauri::command]
pub async fn cf_dns_batch(
    vault: State<'_, Vault>,
    id: String,
    zone: String,
    targets: Vec<crate::providers::cloudflare::BatchTarget>,
    change: crate::providers::cloudflare::BatchChange,
) -> Result<Vec<crate::providers::cloudflare::BatchItemResult>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Domains)?
        .batch_dns(&zone, targets, change)
        .await
}

#[tauri::command]
pub async fn cf_dns_import_preview(
    vault: State<'_, Vault>,
    id: String,
    zone: String,
    text: String,
) -> Result<crate::providers::cloudflare::ImportPreview> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Domains)?
        .preview_zone_import(&zone, &text)
        .await
}

#[tauri::command]
pub async fn cf_dns_import(
    vault: State<'_, Vault>,
    id: String,
    zone: String,
    text: String,
    fingerprint: String,
) -> Result<crate::providers::cloudflare::ImportResult> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::Domains)?
        .apply_zone_import(&zone, &text, &fingerprint)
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
    let client = crate::providers::cloudflare::Cloudflare::for_product(
        &profile,
        CloudflareProduct::Domains,
    )?;
    crate::providers::certificates::ssl(&client, &zone, edge_page, origin_page).await
}

#[tauri::command]
pub async fn cf_ssl_change(
    vault: State<'_, Vault>,
    id: String,
    zone: String,
    confirmed_name: String,
    change: crate::providers::certificates::SslChange,
) -> Result<()> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::cloudflare::Cloudflare::for_product(
        &profile,
        CloudflareProduct::Domains,
    )?;
    crate::providers::certificates::ssl_change(&client, &zone, &confirmed_name, change).await
}

#[tauri::command]
pub async fn cf_registration(
    vault: State<'_, Vault>,
    id: String,
    domain: String,
) -> Result<crate::providers::certificates::Registration> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::cloudflare::Cloudflare::for_product(
        &profile,
        CloudflareProduct::Registrar,
    )?;
    crate::providers::certificates::registration(&client, &domain).await
}

#[tauri::command]
pub async fn cf_registrations(
    vault: State<'_, Vault>,
    id: String,
    cursor: Option<String>,
) -> Result<crate::core::transport::CursorPage<crate::providers::certificates::Registration>> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::cloudflare::Cloudflare::for_product(
        &profile,
        CloudflareProduct::Registrar,
    )?;
    crate::providers::certificates::registrations(&client, cursor.as_deref()).await
}

#[tauri::command]
pub async fn cf_redirect_lists(
    vault: State<'_, Vault>,
    id: String,
) -> Result<Vec<crate::providers::redirects::RedirectList>> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::cloudflare::Cloudflare::for_product(
        &profile,
        CloudflareProduct::Redirects,
    )?;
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
    let client = crate::providers::cloudflare::Cloudflare::for_product(
        &profile,
        CloudflareProduct::Redirects,
    )?;
    crate::providers::redirects::items(&client, &list, cursor.as_deref()).await
}

#[tauri::command]
pub async fn cf_redirect_rules(
    vault: State<'_, Vault>,
    id: String,
) -> Result<Vec<crate::providers::redirect_rules::RuleSummary>> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::cloudflare::Cloudflare::for_product(
        &profile,
        CloudflareProduct::Redirects,
    )?;
    crate::providers::redirect_rules::rules(&client).await
}

#[tauri::command]
pub async fn cf_redirect_change(
    vault: State<'_, Vault>,
    id: String,
    change: crate::providers::redirects::Change,
) -> Result<crate::providers::redirects::ChangeResult> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::cloudflare::Cloudflare::for_product(
        &profile,
        CloudflareProduct::Redirects,
    )?;
    crate::providers::redirects::change(&client, change).await
}

#[tauri::command]
pub async fn cf_redirect_status(
    vault: State<'_, Vault>,
    id: String,
    operation: String,
    verification: Option<crate::providers::redirects::EditVerification>,
) -> Result<crate::providers::redirects::Operation> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::cloudflare::Cloudflare::for_product(
        &profile,
        CloudflareProduct::Redirects,
    )?;
    crate::providers::redirects::operation(&client, &operation, verification).await
}

#[tauri::command]
pub async fn r2_storage_snapshot(
    vault: State<'_, Vault>,
    id: String,
) -> Result<Option<crate::providers::r2_analytics::Snapshot>> {
    let profile = vault.profile(&id)?;
    crate::providers::r2_analytics::storage_snapshot(&profile).await
}

#[tauri::command]
pub async fn r2_buckets(
    vault: State<'_, Vault>,
    id: String,
    cursor: Option<String>,
    filter: Option<String>,
) -> Result<crate::core::transport::CursorPage<crate::providers::r2_buckets::Bucket>> {
    let profile = vault.profile(&id)?;
    let client =
        crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::R2)?;
    crate::providers::r2_buckets::list(&client, cursor.as_deref(), filter.as_deref()).await
}

#[tauri::command]
pub async fn r2_bucket_change(
    vault: State<'_, Vault>,
    id: String,
    change: crate::providers::r2_buckets::BucketChange,
) -> Result<()> {
    let profile = vault.profile(&id)?;
    let client =
        crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::R2)?;
    crate::providers::r2_buckets::change(&client, change).await
}

#[tauri::command]
pub async fn r2_cors(
    vault: State<'_, Vault>,
    id: String,
    bucket: String,
) -> Result<crate::providers::r2_cors::Review> {
    let profile = vault.profile(&id)?;
    let client =
        crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::R2)?;
    crate::providers::r2_cors::review(&client, &bucket).await
}

#[tauri::command]
pub async fn r2_cors_change(
    vault: State<'_, Vault>,
    id: String,
    bucket: String,
    change: crate::providers::r2_cors::Change,
) -> Result<()> {
    let profile = vault.profile(&id)?;
    let client =
        crate::providers::cloudflare::Cloudflare::for_product(&profile, CloudflareProduct::R2)?;
    crate::providers::r2_cors::change(&client, &bucket, change).await
}

#[tauri::command]
pub async fn r2_domains(
    vault: State<'_, Vault>,
    id: String,
    bucket: String,
) -> Result<Vec<crate::providers::r2_domains::Domain>> {
    let profile = vault.profile(&id)?;
    crate::providers::r2_domains::list(&profile, &bucket).await
}

#[tauri::command]
pub async fn r2_domain_change(
    vault: State<'_, Vault>,
    id: String,
    bucket: String,
    change: crate::providers::r2_domains::Change,
) -> Result<()> {
    let profile = vault.profile(&id)?;
    crate::providers::r2_domains::change(&profile, &bucket, change).await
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
pub async fn r2_object_info(
    vault: State<'_, Vault>,
    id: String,
    bucket: String,
    key: String,
) -> Result<crate::providers::r2::ObjectInfo> {
    let profile = vault.profile(&id)?;
    crate::providers::r2::R2::from_profile(&profile)?
        .object_info(&bucket, &key)
        .await
}

#[tauri::command]
pub async fn r2_download(
    app: AppHandle,
    vault: State<'_, Vault>,
    id: String,
    bucket: String,
    key: String,
    etag: String,
) -> Result<bool> {
    use crate::providers::r2::{R2, download_io};
    use std::io::Seek;

    static DOWNLOADS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let _permit = DOWNLOADS
        .try_acquire()
        .map_err(|_| AppError::new("validation", "Another R2 download is in progress."))?;
    let cache = app.path().app_cache_dir().map_err(|_| download_io())?;
    tokio::fs::create_dir_all(&cache)
        .await
        .map_err(|_| download_io())?;
    // 匿名临时文件在释放句柄后清理；完成前不让用户选中可能被部分写入的目标。
    let mut buffer = tempfile::tempfile_in(cache).map_err(|_| download_io())?;
    let output = buffer.try_clone().map_err(|_| download_io())?;
    let profile = vault.profile(&id)?;
    R2::from_profile(&profile)?
        .download(&bucket, &key, &etag, tokio::fs::File::from_std(output))
        .await?;

    buffer.rewind().map_err(|_| download_io())?;
    crate::native::save_artifact(app, download_name(&key), buffer, download_io).await
}

fn download_name(key: &str) -> String {
    let candidate: String = key
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .chars()
        .take(100)
        .map(|symbol| {
            if symbol.is_control() || "<>:\\|?*\"".contains(symbol) {
                '_'
            } else {
                symbol
            }
        })
        .collect();
    let candidate = candidate.trim_matches(['.', ' ']);
    let base = candidate
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    if candidate.is_empty() {
        "r2-object".to_string()
    } else if matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (base.starts_with("COM") || base.starts_with("LPT")) && base.len() == 4
    {
        format!("_{candidate}")
    } else {
        candidate.to_string()
    }
}

struct R2Input {
    id: String,
    bucket: String,
    key: String,
    body: Vec<u8>,
}

fn r2_header<'r>(request: &'r tauri::ipc::Request<'_>, name: &str) -> Result<&'r str> {
    request
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .ok_or_else(|| AppError::new("validation", "The file metadata could not be read."))
}

fn r2_decode(value: &str) -> Result<String> {
    percent_encoding::percent_decode_str(value)
        .decode_utf8()
        .map(|value| value.into_owned())
        .map_err(|_| AppError::new("validation", "The file metadata could not be read."))
}

fn r2_input(request: &tauri::ipc::Request<'_>) -> Result<R2Input> {
    use tauri::ipc::InvokeBody;
    let InvokeBody::Raw(body) = request.body() else {
        return Err(AppError::new(
            "validation",
            "The file could not be transferred to the app.",
        ));
    };
    if body.len() > crate::providers::r2::BLOCK_BYTES {
        return Err(AppError::new(
            "validation",
            "An upload block cannot exceed 8 MiB.",
        ));
    }
    Ok(R2Input {
        id: r2_header(request, "x-cfdeck-profile")?.to_owned(),
        bucket: r2_header(request, "x-cfdeck-bucket")?.to_owned(),
        key: r2_decode(r2_header(request, "x-cfdeck-key")?)?,
        body: body.clone(),
    })
}

#[tauri::command]
pub async fn r2_put(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<()> {
    let input = r2_input(&request)?;
    let media = r2_header(&request, "x-cfdeck-media")?.to_owned();
    let profile = app.state::<Vault>().profile(&input.id)?;
    let client = crate::providers::r2::R2::from_profile(&profile)?;
    client
        .put(&input.bucket, &input.key, &media, input.body)
        .await
}

#[tauri::command]
pub async fn r2_begin(
    vault: State<'_, Vault>,
    id: String,
    bucket: String,
    key: String,
    media: String,
) -> Result<crate::providers::r2::UploadTicket> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::r2::R2::from_profile(&profile)?;
    client.begin(&bucket, &key, &media).await
}

#[tauri::command]
pub async fn r2_part(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<String> {
    let input = r2_input(&request)?;
    let upload_id = r2_decode(r2_header(&request, "x-cfdeck-upload")?)?;
    let number = r2_header(&request, "x-cfdeck-part")?
        .parse::<u32>()
        .map_err(|_| AppError::new("validation", "The multipart upload data is invalid."))?;
    let profile = app.state::<Vault>().profile(&input.id)?;
    let client = crate::providers::r2::R2::from_profile(&profile)?;
    client
        .part(&input.bucket, &input.key, &upload_id, number, input.body)
        .await
}

#[tauri::command]
pub async fn r2_complete(
    vault: State<'_, Vault>,
    id: String,
    bucket: String,
    key: String,
    ticket: crate::providers::r2::UploadTicket,
    parts: Vec<crate::providers::r2::Part>,
) -> Result<()> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::r2::R2::from_profile(&profile)?;
    client.complete(&bucket, &key, ticket, parts).await
}

#[tauri::command]
pub async fn r2_verify(
    vault: State<'_, Vault>,
    id: String,
    bucket: String,
    key: String,
    marker: String,
) -> Result<bool> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::r2::R2::from_profile(&profile)?;
    client.verify(&bucket, &key, &marker).await
}

#[tauri::command]
pub async fn r2_abort(
    vault: State<'_, Vault>,
    id: String,
    bucket: String,
    key: String,
    upload_id: String,
) -> Result<()> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::r2::R2::from_profile(&profile)?;
    client.abort(&bucket, &key, &upload_id).await
}

#[tauri::command]
pub async fn r2_delete(
    vault: State<'_, Vault>,
    id: String,
    bucket: String,
    targets: Vec<crate::providers::r2::ObjectVersion>,
) -> Result<Vec<crate::providers::r2::Removal>> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::r2::R2::from_profile(&profile)?;
    client.remove_selected(&bucket, targets).await
}

#[tauri::command]
pub async fn r2_copy(
    vault: State<'_, Vault>,
    id: String,
    bucket: String,
    source: crate::providers::r2::ObjectVersion,
    destination: String,
) -> Result<()> {
    let profile = vault.profile(&id)?;
    crate::providers::r2::R2::from_profile(&profile)?
        .copy_object(&bucket, source, &destination)
        .await
}
