use tauri::AppHandle;
use zeroize::Zeroizing;

use crate::core::error::{AppError, Result};

pub type DeviceKey = Zeroizing<[u8; 32]>;

pub fn unavailable() -> AppError {
    AppError::new(
        "device_storage",
        "CFDeck could not access the system credential store. Check that it is available and try again.",
    )
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "android"))]
pub async fn key(app: &AppHandle, create: bool) -> Result<DeviceKey> {
    use std::fs::{self, File};
    use tauri::Manager;

    let directory = app
        .path()
        .app_local_data_dir()
        .map_err(|_| unavailable())?
        .join("vault");
    // 序列化读后创建，避免两个进程各生成一把密钥，其中一把被覆盖。
    let _lock = tauri::async_runtime::spawn_blocking(move || {
        fs::create_dir_all(&directory).map_err(|_| unavailable())?;
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(directory.join("device-key.lock"))
            .map_err(|_| unavailable())?;
        lock.try_lock().map_err(|_| unavailable())?;
        Ok(lock)
    })
    .await
    .map_err(|_| unavailable())??;
    platform_key(app, create).await
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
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
