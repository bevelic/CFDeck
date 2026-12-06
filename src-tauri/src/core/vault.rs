use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};

use argon2::{Algorithm, Argon2, Params, Version};
use serde::Serialize;
use tauri_plugin_stronghold::stronghold::Stronghold;
use tempfile::{NamedTempFile, tempdir_in};
use zeroize::Zeroizing;

use super::{
    error::{AppError, Result},
    profile::{Credential, Profile, ProfileSummary, Provider, ProxyConfig},
};

const CLIENT: &[u8] = b"cfdeck-v1";
const RECORD: &[u8] = b"profiles";
const IDLE_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const SNAPSHOT_LIMIT: u64 = 16 * 1024 * 1024;

struct Session {
    key: Zeroizing<Vec<u8>>,
    _file_lock: File,
    profiles: Vec<Profile>,
    touched: Instant,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    exists: bool,
    pub(crate) unlocked: bool,
}

pub struct Vault {
    directory: PathBuf,
    session: Mutex<Option<Session>>,
}

impl Vault {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            session: Mutex::new(None),
        }
    }

    fn snapshot(&self) -> PathBuf {
        self.directory.join("profiles-v1.hold")
    }

    fn session(&self) -> Result<MutexGuard<'_, Option<Session>>> {
        let mut session = self.session.lock().map_err(|_| AppError::internal())?;
        if session
            .as_ref()
            .is_some_and(|value| value.touched.elapsed() >= IDLE_TIMEOUT)
        {
            *session = None;
        }
        Ok(session)
    }

    pub fn status(&self) -> Result<Status> {
        Ok(Status {
            exists: self.snapshot().is_file(),
            unlocked: self.session()?.is_some(),
        })
    }

    pub fn lock(&self) -> Result<()> {
        *self.session()? = None;
        Ok(())
    }

    pub fn unlock(&self, password: Zeroizing<String>) -> Result<Vec<ProfileSummary>> {
        let mut session = self.session()?;
        if let Some(current) = session.as_mut() {
            current.touched = Instant::now();
            return Ok(current.profiles.iter().map(Into::into).collect());
        }
        fs::create_dir_all(&self.directory).map_err(|_| AppError::internal())?;
        let file_lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.directory.join("profiles-v1.lock"))
            .map_err(|_| AppError::internal())?;
        file_lock.try_lock().map_err(|_| {
            AppError::new(
                "vault_busy",
                "The vault is already open in another CFDeck process.",
            )
        })?;
        let snapshot = self.snapshot();
        let exists = snapshot.is_file();
        if password.len() > 512 || password.is_empty() || (!exists && password.chars().count() < 12)
        {
            return Err(AppError::new(
                "validation",
                "Use a vault passphrase of at least 12 characters and at most 512 bytes.",
            ));
        }
        let salt = load_or_create_salt(&self.directory, exists)?;
        let mut key = Zeroizing::new(vec![0u8; 32]);
        let params = Params::new(64 * 1024, 3, 1, Some(32)).map_err(|_| AppError::internal())?;
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(password.as_bytes(), &salt, &mut key)
            .map_err(|_| AppError::internal())?;
        let profiles = if exists {
            if fs::metadata(&snapshot)
                .map_err(|_| AppError::internal())?
                .len()
                > SNAPSHOT_LIMIT
            {
                return Err(AppError::new(
                    "vault_format",
                    "The vault file exceeds the size limit.",
                ));
            }
            open_snapshot(&snapshot, &key)?
        } else {
            save_snapshot(&self.directory, &snapshot, &key, &[])?;
            Vec::new()
        };
        let output = profiles.iter().map(Into::into).collect();
        *session = Some(Session {
            key,
            _file_lock: file_lock,
            profiles,
            touched: Instant::now(),
        });
        Ok(output)
    }

    pub fn profiles(&self) -> Result<Vec<ProfileSummary>> {
        let mut guard = self.session()?;
        let session = guard.as_mut().ok_or_else(AppError::locked)?;
        session.touched = Instant::now();
        Ok(session.profiles.iter().map(Into::into).collect())
    }

    pub fn profile(&self, id: &str) -> Result<Profile> {
        let mut guard = self.session()?;
        let session = guard.as_mut().ok_or_else(AppError::locked)?;
        session.touched = Instant::now();
        session
            .profiles
            .iter()
            .find(|profile| profile.id == id)
            .cloned()
            .ok_or_else(missing_profile)
    }

    fn edit<T>(&self, edit: impl FnOnce(&mut Vec<Profile>) -> Result<T>) -> Result<T> {
        let mut guard = self.session()?;
        let session = guard.as_mut().ok_or_else(AppError::locked)?;
        session.touched = Instant::now();
        // 先生成加密快照并原子替换。磁盘写入失败时保留原会话和原文件。
        let mut next = session.profiles.clone();
        let result = edit(&mut next)?;
        save_snapshot(&self.directory, &self.snapshot(), &session.key, &next)?;
        session.profiles = next;
        Ok(result)
    }

    pub fn create_profile(&self, name: &str) -> Result<ProfileSummary> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
            return Err(AppError::new(
                "validation",
                "Enter a profile name between 1 and 80 characters.",
            ));
        }
        self.edit(|profiles| {
            if profiles.len() >= 35 {
                return Err(AppError::new(
                    "limit",
                    "This vault already holds 35 profiles.",
                ));
            }
            let profile = Profile {
                id: uuid::Uuid::new_v4().to_string(),
                name: name.into(),
                proxy: ProxyConfig::System,
                credentials: Default::default(),
            };
            let summary = ProfileSummary::from(&profile);
            profiles.push(profile);
            Ok(summary)
        })
    }

    pub fn remove_profile(&self, id: &str) -> Result<()> {
        self.edit(|profiles| {
            let index = profiles
                .iter()
                .position(|profile| profile.id == id)
                .ok_or_else(missing_profile)?;
            profiles.remove(index);
            Ok(())
        })
    }

    pub fn set_credential(
        &self,
        id: &str,
        provider: Provider,
        value: Option<Credential>,
    ) -> Result<ProfileSummary> {
        self.edit(|profiles| {
            let profile = profiles
                .iter_mut()
                .find(|profile| profile.id == id)
                .ok_or_else(missing_profile)?;
            if let Some(credential) = value {
                credential.validate(provider)?;
                profile.credentials.insert(provider, credential);
            } else {
                profile.credentials.remove(&provider);
            }
            Ok(ProfileSummary::from(&*profile))
        })
    }

    pub fn set_proxy(&self, id: &str, config: ProxyConfig) -> Result<ProfileSummary> {
        super::transport::client(&config)?;
        self.edit(|profiles| {
            let profile = profiles
                .iter_mut()
                .find(|profile| profile.id == id)
                .ok_or_else(missing_profile)?;
            profile.proxy = config;
            Ok(ProfileSummary::from(&*profile))
        })
    }
}

fn missing_profile() -> AppError {
    AppError::new(
        "not_found",
        "The selected profile is no longer in this vault.",
    )
}

fn load_or_create_salt(directory: &Path, snapshot_exists: bool) -> Result<[u8; 32]> {
    let path = directory.join("argon2-v1.salt");
    if path.is_file() {
        return fs::read(path)
            .ok()
            .and_then(|salt| salt.try_into().ok())
            .ok_or_else(|| AppError::new("vault_format", "The vault salt is invalid."));
    }
    if snapshot_exists {
        return Err(AppError::new(
            "vault_format",
            "The salt for this vault is missing.",
        ));
    }
    let mut salt = [0u8; 32];
    getrandom::fill(&mut salt).map_err(|_| AppError::internal())?;
    let mut temp = NamedTempFile::new_in(directory).map_err(|_| AppError::internal())?;
    std::io::Write::write_all(&mut temp, &salt).map_err(|_| AppError::internal())?;
    temp.as_file()
        .sync_all()
        .map_err(|_| AppError::internal())?;
    temp.persist_noclobber(path)
        .map_err(|_| AppError::internal())?;
    Ok(salt)
}

fn open_snapshot(path: &Path, key: &[u8]) -> Result<Vec<Profile>> {
    let unlock_error = || AppError::new("vault_unlock", "Wrong passphrase or damaged vault.");
    let store = Stronghold::new(path, key.to_vec()).map_err(|_| unlock_error())?;
    let client = store.load_client(CLIENT).map_err(|_| unlock_error())?;
    let bytes = Zeroizing::new(
        client
            .store()
            .get(RECORD)
            .map_err(|_| unlock_error())?
            .ok_or_else(unlock_error)?,
    );
    serde_json::from_slice(&bytes).map_err(|_| unlock_error())
}

fn save_snapshot(directory: &Path, path: &Path, key: &[u8], profiles: &[Profile]) -> Result<()> {
    let stage = tempdir_in(directory).map_err(|_| AppError::internal())?;
    let staged_path = stage.path().join("profiles.hold");
    let stronghold =
        Stronghold::new(&staged_path, key.to_vec()).map_err(|_| AppError::internal())?;
    let client = stronghold
        .create_client(CLIENT)
        .map_err(|_| AppError::internal())?;
    let bytes = serde_json::to_vec(profiles).map_err(|_| AppError::internal())?;
    client
        .store()
        .insert(RECORD.to_vec(), bytes, None)
        .map_err(|_| AppError::internal())?;
    stronghold.save().map_err(|_| AppError::internal())?;

    // 复制的是密文；tempfile 提供各平台的原子替换及私有临时文件权限。
    let mut encrypted = File::open(staged_path).map_err(|_| AppError::internal())?;
    let mut temp = NamedTempFile::new_in(directory).map_err(|_| AppError::internal())?;
    std::io::copy(&mut encrypted, &mut temp).map_err(|_| AppError::internal())?;
    temp.as_file()
        .sync_all()
        .map_err(|_| AppError::internal())?;
    temp.persist(path).map_err(|_| AppError::internal())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_reopens_and_never_returns_or_stores_cleartext() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::new(dir.path().to_owned());
        let phrase = || Zeroizing::new("a test passphrase only".to_owned());
        let marker = "test-marker-not-a-real-token";
        assert!(vault.profiles().is_err());
        vault.unlock(phrase()).unwrap();
        let id = vault.create_profile("Test workspace").unwrap().id;
        vault
            .set_credential(
                &id,
                Provider::Resend,
                Some(Credential {
                    secret: marker.into(),
                    resource: String::new(),
                    origin: None,
                    key_id: None,
                    bucket: None,
                    allow_writes: false,
                }),
            )
            .unwrap();
        assert!(
            !serde_json::to_string(&vault.profiles().unwrap())
                .unwrap()
                .contains(marker)
        );
        assert!(
            !fs::read(vault.snapshot())
                .unwrap()
                .windows(marker.len())
                .any(|part| part == marker.as_bytes())
        );
        let reopened = Vault::new(dir.path().to_owned());
        assert_eq!(
            reopened.unlock(phrase()).err().map(|error| error.kind),
            Some("vault_busy")
        );
        vault.lock().unwrap();
        assert!(vault.profile(&id).is_err());
        assert!(
            reopened
                .unlock(Zeroizing::new("not the correct phrase".into()))
                .is_err()
        );
        reopened.unlock(phrase()).unwrap();
        assert_eq!(
            reopened.profile(&id).unwrap().credentials[&Provider::Resend].secret,
            marker
        );
        reopened.remove_profile(&id).unwrap();
        reopened.lock().unwrap();
        assert!(reopened.unlock(phrase()).unwrap().is_empty());
    }
}
