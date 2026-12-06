use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime, Wry, plugin::PluginHandle};

use crate::core::error::{AppError, Result};

const CACHE: &str = "cfdeck-shared-v1";
const LIMIT: u64 = 16 * 1024 * 1024;
struct NativeShare<R: Runtime>(PluginHandle<R>);

#[derive(Deserialize, Serialize)]
pub struct Inbox {
    files: Vec<Shared>,
    rejected: u32,
}

#[derive(Deserialize, Serialize)]
struct Shared {
    id: String,
    name: String,
    mime: String,
    size: u64,
}

pub fn plugin() -> tauri::plugin::TauriPlugin<Wry> {
    tauri::plugin::Builder::new("cfdeck-share")
        .setup(|app, api| {
            app.manage(NativeShare(api.register_android_plugin(
                "io.github.bevelic.cfdeck",
                "ShareInboxPlugin",
            )?));
            Ok(())
        })
        .build()
}

pub async fn inbox(app: &AppHandle) -> Result<Inbox> {
    app.state::<NativeShare<Wry>>()
        .0
        .run_mobile_plugin_async("snapshot", ())
        .await
        .map_err(|_| unavailable())
}

pub async fn discard(app: &AppHandle, id: &str) -> Result<()> {
    validate_id(id)?;
    app.state::<NativeShare<Wry>>()
        .0
        .run_mobile_plugin_async("discard", serde_json::json!({ "id": id }))
        .await
        .map_err(|_| unavailable())
}

pub async fn tap(app: &AppHandle) -> Result<()> {
    app.state::<NativeShare<Wry>>()
        .0
        .run_mobile_plugin_async("tap", ())
        .await
        .map_err(|_| unavailable())
}

pub async fn vault_key(app: &AppHandle, proposed: Option<&str>) -> Result<String> {
    #[derive(Deserialize)]
    struct ProtectedKey {
        key: String,
    }
    Ok(app
        .state::<NativeShare<Wry>>()
        .0
        .run_mobile_plugin_async::<ProtectedKey>(
            "vaultKey",
            serde_json::json!({ "proposed": proposed }),
        )
        .await
        .map_err(|_| crate::device_key::unavailable())?
        .key)
}

pub async fn read(app: &AppHandle, id: String) -> Result<tauri::ipc::Response> {
    use std::io::Read;
    validate_id(&id)?;
    let file = app
        .path()
        .app_cache_dir()
        .map_err(|_| unavailable())?
        .join(CACHE)
        .join(id);
    let data = tauri::async_runtime::spawn_blocking(move || {
        let metadata = std::fs::symlink_metadata(&file).map_err(|_| unavailable())?;
        if !metadata.is_file() || metadata.len() > LIMIT || metadata.len() == 0 {
            return Err(unavailable());
        }
        let mut result = Vec::new();
        // 仅从应用私有的分享暂存目录读入，IPC 不接受任意文件路径。
        std::fs::File::open(&file)
            .map_err(|_| unavailable())?
            .take(LIMIT + 1)
            .read_to_end(&mut result)
            .map_err(|_| unavailable())?;
        if result.len() as u64 > LIMIT || result.is_empty() {
            return Err(unavailable());
        }
        Ok(result)
    })
    .await
    .map_err(|_| unavailable())??;
    Ok(tauri::ipc::Response::new(data))
}

fn validate_id(id: &str) -> Result<()> {
    if uuid::Uuid::parse_str(id).is_ok_and(|uuid| uuid.hyphenated().to_string() == id) {
        Ok(())
    } else {
        Err(unavailable())
    }
}

fn unavailable() -> AppError {
    AppError::new("share", "The shared file is no longer available.")
}

#[tauri::command]
pub async fn native_share_list(app: AppHandle) -> Result<Inbox> {
    inbox(&app).await
}

#[tauri::command]
pub async fn native_share_read(app: AppHandle, id: String) -> Result<tauri::ipc::Response> {
    read(&app, id).await
}

#[tauri::command]
pub async fn native_share_discard(app: AppHandle, id: String) -> Result<()> {
    discard(&app, &id).await
}

#[tauri::command]
pub async fn native_haptic(app: AppHandle) -> Result<()> {
    tap(&app).await
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
enum LocalAccess {
    NotRequired,
    Granted,
    Denied,
}

#[derive(Deserialize, Serialize)]
pub struct LocalNetwork {
    state: LocalAccess,
}

#[tauri::command]
pub async fn native_local_network(app: AppHandle, request: bool) -> Result<LocalNetwork> {
    let command = if request {
        "localNetworkRequest"
    } else {
        "localNetworkStatus"
    };
    app.state::<NativeShare<Wry>>()
        .0
        .run_mobile_plugin_async(command, ())
        .await
        .map_err(|_| {
            AppError::new(
                "permissions",
                "Android local network permission could not be checked.",
            )
        })
}
