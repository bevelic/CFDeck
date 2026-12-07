use tauri::{AppHandle, Manager, State};
use zeroize::Zeroizing;

use crate::{
    core::{
        error::{AppError, Result},
        profile::{Credential, Profile, ProfileSummary, Provider, ProxyConfig},
        vault::{Status, Vault},
    },
    providers::ProbeResult,
};

#[tauri::command]
pub async fn vault_status(app: AppHandle) -> Result<Status> {
    let vault = app.state::<Vault>();
    let status = vault.status()?;
    if status.exists && !status.unlocked {
        let key = crate::device_key::key(&app, false).await?;
        tauri::async_runtime::spawn_blocking(move || {
            let vault = app.state::<Vault>();
            vault.restore(key)?;
            vault.status()
        })
        .await
        .map_err(|_| AppError::internal())?
    } else {
        Ok(status)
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
pub async fn cf_set_writes(app: AppHandle, id: String, enabled: bool) -> Result<ProfileSummary> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Vault>().set_cloudflare_writes(&id, enabled)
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
        resource: account_id,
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
        },
    };
    profile.credentials.insert(Provider::Cloudflare, credential);
    // 先验证域名读取权限。连接失败时不创建配置，也不替换现有 Token。
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
        .zones(1)
        .await?;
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
) -> Result<crate::core::transport::Page<crate::providers::zero_trust::Tunnel>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
        .tunnels(page, name.as_deref(), status.as_deref())
        .await
}

#[tauri::command]
pub async fn cf_tunnel_detail(
    vault: State<'_, Vault>,
    id: String,
    tunnel: String,
) -> Result<crate::providers::zero_trust::TunnelDetail> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
        .tunnel_detail(&tunnel)
        .await
}

#[tauri::command]
pub async fn cf_tunnel_delete_preview(
    vault: State<'_, Vault>,
    id: String,
    tunnel: String,
) -> Result<crate::providers::zero_trust::DeletePreview> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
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
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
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
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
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
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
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
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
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
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
        .tunnel_private_routes(&tunnel, page)
        .await
}

#[tauri::command]
pub async fn cf_access_apps(
    vault: State<'_, Vault>,
    id: String,
    page: u32,
) -> Result<crate::core::transport::Page<crate::providers::zero_trust::AccessApp>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
        .access_apps(page)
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
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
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
pub async fn cf_ai_neurons(
    vault: State<'_, Vault>,
    id: String,
) -> Result<crate::providers::workers_ai::DailyNeurons> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
        .neurons_today()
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
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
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
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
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
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
        .gateways(page)
        .await
}

#[tauri::command]
pub async fn cf_gateway_analytics(
    vault: State<'_, Vault>,
    id: String,
    gateway: String,
) -> Result<Option<crate::providers::gateway::Analytics>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
        .gateway_analytics(&gateway)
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
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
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
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
        .gateway_routes(&gateway, page)
        .await
}

#[tauri::command]
pub async fn cf_workers(
    vault: State<'_, Vault>,
    id: String,
) -> Result<Vec<crate::providers::deployments::Worker>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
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
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
        .worker_detail(&script)
        .await
}

#[tauri::command]
pub async fn cf_pages_projects(
    vault: State<'_, Vault>,
    id: String,
    page: u32,
) -> Result<crate::core::transport::Page<crate::providers::deployments::Project>> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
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
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
        .pages_detail(&project, deployment_page, domain_page)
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
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
        .pages_retry(&project, &deployment)
        .await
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
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
        .email_routing(&zone, rules_page, addresses_page)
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
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
        .email_change(&zone, change)
        .await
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
pub async fn cf_domain_search(
    vault: State<'_, Vault>,
    query: String,
    include_records: bool,
) -> Result<crate::providers::domain_search::SearchResult> {
    crate::providers::domain_search::search(&vault, &query, include_records).await
}

#[tauri::command]
pub async fn cf_record(
    vault: State<'_, Vault>,
    id: String,
    zone: String,
    record: String,
) -> Result<crate::providers::cloudflare::DnsRecord> {
    let profile = vault.profile(&id)?;
    crate::providers::cloudflare::Cloudflare::from_profile(&profile)?
        .record(&zone, &record)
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
) -> Result<Vec<crate::providers::redirect_rules::RuleSummary>> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::cloudflare::Cloudflare::from_profile(&profile)?;
    crate::providers::redirect_rules::rules(&client).await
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
pub async fn r2_storage_snapshot(
    vault: State<'_, Vault>,
    id: String,
) -> Result<Option<crate::providers::r2_analytics::Snapshot>> {
    let profile = vault.profile(&id)?;
    crate::providers::r2_analytics::storage_snapshot(&profile).await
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
    key: String,
) -> Result<()> {
    let profile = vault.profile(&id)?;
    let client = crate::providers::r2::R2::from_profile(&profile)?;
    client.delete(&bucket, &key).await
}
