use std::{
    fs::{OpenOptions, Permissions},
    io::{ErrorKind, Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::Path,
};

use tauri::{AppHandle, Manager};
use zeroize::Zeroizing;

use super::{DeviceKey, directory, lock, migration_required, unavailable};
use crate::core::{
    error::{AppError, Result},
    profile::ProfileSummary,
    vault::Vault,
    vault_file,
};

const LOCAL_KEY: &str = "profiles-v2.key";

fn read_local_key(directory: &Path) -> Result<Option<DeviceKey>> {
    let mut file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(directory.join(LOCAL_KEY))
    {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(unavailable()),
    };
    let meta = file.metadata().map_err(|_| unavailable())?;
    // 只读取当前账号拥有的私有普通文件，拒绝符号链接和过宽的权限。
    if !meta.is_file() || meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o077 != 0 {
        return Err(unavailable());
    }
    let mut key = Zeroizing::new([0; 32]);
    file.read_exact(&mut *key).map_err(|_| unavailable())?;
    if file.read(&mut [0]).map_err(|_| unavailable())? != 0 {
        return Err(unavailable());
    }
    Ok(Some(key))
}

// 调用方持有设备密钥锁。使用临时文件和禁止覆盖的原子发布，防止中途中断破坏旧配置。
fn save_local_key(directory: &Path, key: &[u8; 32]) -> Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(directory).map_err(|_| unavailable())?;
    temp.as_file()
        .set_permissions(Permissions::from_mode(0o600))
        .map_err(|_| unavailable())?;
    temp.write_all(key).map_err(|_| unavailable())?;
    temp.as_file().sync_all().map_err(|_| unavailable())?;
    temp.persist_noclobber(directory.join(LOCAL_KEY))
        .map_err(|_| unavailable())?;
    Ok(())
}

pub(super) fn local_key(directory: &Path, create: bool, has_snapshot: bool) -> Result<DeviceKey> {
    if let Some(key) = read_local_key(directory)? {
        return Ok(key);
    }
    if has_snapshot {
        return Err(migration_required());
    }
    if !create {
        return Err(unavailable());
    }
    let key = Zeroizing::new(vault_file::random::<32>()?);
    save_local_key(directory, &key)?;
    Ok(key)
}

pub async fn restore_local(app: AppHandle) -> Result<bool> {
    let directory = directory(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let Some(key) = read_local_key(&directory)? else {
            return Ok(false);
        };
        app.state::<Vault>().restore(key)?;
        Ok(true)
    })
    .await
    .map_err(|_| unavailable())?
}

fn migrate(
    vault: &Vault,
    directory: &Path,
    load_old: impl FnOnce() -> Result<DeviceKey>,
) -> Result<Vec<ProfileSummary>> {
    let _lock = lock(directory)?;
    if !vault.status()?.exists {
        return Err(AppError::new(
            "not_found",
            "There are no saved accounts to move from Keychain.",
        ));
    }
    if let Some(key) = read_local_key(directory)? {
        return vault.restore(key);
    }
    vault.restore_with(load_old()?, |key| save_local_key(directory, key))
}

pub async fn migrate_keychain(app: AppHandle) -> Result<Vec<ProfileSummary>> {
    let directory = directory(&app)?;
    let service = app.config().identifier.clone();
    tauri::async_runtime::spawn_blocking(move || {
        migrate(&app.state::<Vault>(), &directory, || {
            let failed = |_| AppError::new("keychain_migration", "Could not read the old key. Allow access to the login Keychain and try again. Your saved accounts have not changed.");
            let entry = keyring::Entry::new(&service, "CFDeck profiles v2").map_err(failed)?;
            let raw = Zeroizing::new(entry.get_secret().map_err(failed)?);
            let key = raw.as_slice().try_into().map_err(|_| unavailable())?;
            Ok(Zeroizing::new(key))
        })
    })
    .await
    .map_err(|_| unavailable())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn fresh_setup_reuses_private_local_key() {
        let dir = tempfile::tempdir().unwrap();
        let directory = dir.path();
        assert!(read_local_key(directory).unwrap().is_none());
        let key = local_key(directory, true, false).unwrap();
        assert_eq!(
            fs::metadata(directory.join(LOCAL_KEY)).unwrap().mode() & 0o777,
            0o600
        );
        let vault = Vault::new(directory.into());
        vault.initialize(key.clone(), None).unwrap();
        vault.create_profile("Saved account").unwrap();
        drop(vault);

        let vault = Vault::new(directory.into());
        let existing = read_local_key(directory).unwrap().unwrap();
        assert_eq!(*key, *existing);
        assert_eq!(vault.restore(existing).unwrap()[0].name, "Saved account");
    }

    #[test]
    fn keychain_migration_is_explicit_and_preserves_the_snapshot_on_failure() {
        let dir = tempfile::tempdir().unwrap();
        let directory = dir.path();
        let key = || Zeroizing::new([42; 32]);
        let vault = Vault::new(directory.into());
        vault.initialize(key(), None).unwrap();
        vault.create_profile("Original account").unwrap();
        drop(vault);
        let accounts_file = directory.join("profiles-v2.vault");
        let before = fs::read(&accounts_file).unwrap();

        let vault = Vault::new(directory.into());
        assert!(read_local_key(directory).unwrap().is_none());
        assert_eq!(
            local_key(directory, true, true).unwrap_err().kind,
            "keychain_migration"
        );
        assert!(migrate(&vault, directory, || Err(unavailable())).is_err());
        assert!(migrate(&vault, directory, || Ok(Zeroizing::new([43; 32]))).is_err());
        assert!(!vault.status().unwrap().unlocked);
        assert!(read_local_key(directory).unwrap().is_none());
        assert_eq!(fs::read(&accounts_file).unwrap(), before);

        let profiles = migrate(&vault, directory, || Ok(key())).unwrap();
        assert_eq!(profiles[0].name, "Original account");
        assert_eq!(fs::read(&accounts_file).unwrap(), before);
        drop(vault);

        let vault = Vault::new(directory.into());
        let profiles = vault
            .restore(read_local_key(directory).unwrap().unwrap())
            .unwrap();
        assert_eq!(profiles[0].name, "Original account");
        assert!(
            migrate(&vault, directory, || panic!(
                "Keychain must not be read again"
            ))
            .is_ok()
        );
    }

    #[test]
    fn rejects_public_malformed_or_linked_key_files() {
        let dir = tempfile::tempdir().unwrap();
        let directory = dir.path();
        let key_path = directory.join(LOCAL_KEY);
        save_local_key(directory, &[42; 32]).unwrap();
        fs::set_permissions(&key_path, Permissions::from_mode(0o644)).unwrap();
        assert!(read_local_key(directory).is_err());
        fs::set_permissions(&key_path, Permissions::from_mode(0o600)).unwrap();
        fs::write(&key_path, [42; 33]).unwrap();
        assert!(read_local_key(directory).is_err());
        let target = directory.join("other.key");
        fs::rename(&key_path, &target).unwrap();
        fs::write(&target, [42; 32]).unwrap();
        symlink(target, key_path).unwrap();
        assert!(read_local_key(directory).is_err());
    }
}
