use tauri::AppHandle;
use zeroize::Zeroizing;

use crate::core::error::{AppError, Result};

pub type DeviceKey = Zeroizing<[u8; 32]>;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{migrate_keychain, restore_local};

pub fn unavailable() -> AppError {
    #[cfg(target_os = "macos")]
    let message = "CFDeck could not access the local encryption key. Check its file permissions and try again.";
    #[cfg(not(target_os = "macos"))]
    let message = "CFDeck could not access the system credential store. Check that it is available and try again.";
    AppError::new("device_storage", message)
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "android"))]
fn directory(app: &AppHandle) -> Result<std::path::PathBuf> {
    use tauri::Manager;
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|_| unavailable())?
        .join("vault"))
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "android"))]
fn lock(directory: &std::path::Path) -> Result<std::fs::File> {
    use std::fs::{self, OpenOptions};
    fs::create_dir_all(directory).map_err(|_| unavailable())?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(directory.join("device-key.lock"))
        .map_err(|_| unavailable())?;
    lock.try_lock().map_err(|_| unavailable())?;
    Ok(lock)
}

#[cfg(target_os = "macos")]
pub async fn key(app: &AppHandle, create: bool) -> Result<DeviceKey> {
    use tauri::Manager;
    let directory = directory(app)?;
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _lock = lock(&directory)?;
        macos::local_key(
            &directory,
            create,
            app.state::<crate::core::vault::Vault>().status()?.exists,
        )
    })
    .await
    .map_err(|_| unavailable())?
}

#[cfg(any(target_os = "windows", target_os = "android"))]
pub async fn key(app: &AppHandle, create: bool) -> Result<DeviceKey> {
    let directory = directory(app)?;
    // 序列化读后创建，避免两个进程各生成一把密钥。
    let _lock = tauri::async_runtime::spawn_blocking(move || lock(&directory))
        .await
        .map_err(|_| unavailable())??;
    platform_key(app, create).await
}

#[cfg(target_os = "macos")]
fn migration_required() -> AppError {
    AppError::new(
        "keychain_migration",
        "Move your saved accounts to local storage before continuing.",
    )
}

#[cfg(target_os = "windows")]
async fn platform_key(app: &AppHandle, create: bool) -> Result<DeviceKey> {
    let service = app.config().identifier.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let entry =
            keyring::Entry::new(&service, "CFDeck profiles v2").map_err(|_| unavailable())?;
        match entry.get_secret() {
            Ok(raw) => {
                let raw = Zeroizing::new(raw);
                let key = raw.as_slice().try_into().map_err(|_| unavailable())?;
                Ok(Zeroizing::new(key))
            }
            Err(keyring::Error::NoEntry) if create => {
                let key = Zeroizing::new(crate::core::vault_file::random::<32>()?);
                entry.set_secret(key.as_ref()).map_err(|_| unavailable())?;
                Ok(key)
            }
            _ => Err(unavailable()),
        }
    })
    .await
    .map_err(|_| unavailable())?
}

#[cfg(target_os = "android")]
async fn platform_key(app: &AppHandle, create: bool) -> Result<DeviceKey> {
    let proposed = if create {
        let material = Zeroizing::new(crate::core::vault_file::random::<32>()?);
        Some(Zeroizing::new(hex::encode(material.as_ref())))
    } else {
        None
    };
    let value = Zeroizing::new(
        crate::native_share::vault_key(app, proposed.as_deref().map(String::as_str)).await?,
    );
    let mut key = Zeroizing::new([0; 32]);
    hex::decode_to_slice(value.as_str(), &mut *key).map_err(|_| unavailable())?;
    Ok(key)
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "android")))]
pub async fn key(_app: &AppHandle, _create: bool) -> Result<DeviceKey> {
    Err(unavailable())
}
