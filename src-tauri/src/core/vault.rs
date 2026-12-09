use std::{
    fs::{self, File},
    path::PathBuf,
    sync::{Mutex, MutexGuard},
};

use argon2::{Algorithm, Argon2, Params, Version};
use serde::Serialize;
use zeroize::Zeroizing;

use super::{
    error::{AppError, Result},
    profile::{Credential, Profile, ProfileSummary, Provider, ProxyConfig, ScopedTokenChange},
    vault_file::{self, Salt, Snapshot},
};

struct Session {
    key: Zeroizing<[u8; 32]>,
    salt: Salt,
    _file_lock: File,
    profiles: Vec<Profile>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub(crate) exists: bool,
    legacy: bool,
    pub(crate) unlocked: bool,
    pub(crate) needs_keychain_migration: bool,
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
        self.directory.join("profiles-v2.vault")
    }

    fn legacy_snapshot(&self) -> PathBuf {
        self.directory.join("profiles-v1.vault")
    }

    fn session(&self) -> Result<MutexGuard<'_, Option<Session>>> {
        self.session.lock().map_err(|_| AppError::internal())
    }

    pub fn status(&self) -> Result<Status> {
        let exists = self.snapshot().is_file();
        Ok(Status {
            exists,
            legacy: !exists && self.legacy_snapshot().is_file(),
            unlocked: self.session()?.is_some(),
            needs_keychain_migration: false,
        })
    }

    fn file_lock(&self, name: &str) -> Result<File> {
        fs::create_dir_all(&self.directory).map_err(|_| AppError::internal())?;
        let file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.directory.join(name))
            .map_err(|_| AppError::internal())?;
        file.try_lock().map_err(|_| {
            AppError::new(
                "vault_busy",
                "Another CFDeck process is using the saved accounts.",
            )
        })?;
        Ok(file)
    }

    pub fn restore(&self, key: Zeroizing<[u8; 32]>) -> Result<Vec<ProfileSummary>> {
        self.restore_with(key, |_| Ok(()))
    }

    pub fn restore_with(
        &self,
        key: Zeroizing<[u8; 32]>,
        commit_key: impl FnOnce(&[u8; 32]) -> Result<()>,
    ) -> Result<Vec<ProfileSummary>> {
        self.open(key, None, commit_key)
    }

    pub fn initialize(
        &self,
        key: Zeroizing<[u8; 32]>,
        profile: Option<Profile>,
    ) -> Result<Vec<ProfileSummary>> {
        self.open(key, Some(Initial::New(profile)), |_| Ok(()))
    }

    pub fn migrate(
        &self,
        key: Zeroizing<[u8; 32]>,
        password: Zeroizing<String>,
    ) -> Result<Vec<ProfileSummary>> {
        self.open(key, Some(Initial::Migrate(password)), |_| Ok(()))
    }

    fn open(
        &self,
        key: Zeroizing<[u8; 32]>,
        initial: Option<Initial>,
        commit_key: impl FnOnce(&[u8; 32]) -> Result<()>,
    ) -> Result<Vec<ProfileSummary>> {
        let configured = || {
            AppError::new(
                "conflict",
                "CFDeck already has saved accounts. Close and reopen the app.",
            )
        };
        let mut session = self.session()?;
        if let Some(current) = session.as_ref() {
            return if initial.is_none() {
                Ok(current.profiles.iter().map(Into::into).collect())
            } else {
                Err(configured())
            };
        }
        let file_lock = self.file_lock("profiles-v2.lock")?;
        let snapshot = self.snapshot();
        let (salt, profiles) = match initial {
            None => {
                let unreadable = |_| {
                    AppError::new(
                        "vault_unlock",
                        "CFDeck could not open its saved accounts with the stored key.",
                    )
                };
                let existing = Snapshot::read(&snapshot).map_err(unreadable)?;
                let salt = existing.salt;
                let profiles = existing.decrypt(&key).map_err(unreadable)?;
                // 验证旧密钥后再保存迁移结果；写入失败时不打开会话。
                commit_key(&key)?;
                (salt, profiles)
            }
            Some(initial) => {
                if snapshot.exists() {
                    return Err(configured());
                }
                let profiles = match initial {
                    Initial::New(profile) => profile.into_iter().collect(),
                    Initial::Migrate(password) => {
                        // 与旧版共用锁文件，防止迁移时另一进程写入。
                        let _legacy_lock = self.file_lock("profiles-v1.lock")?;
                        let existing = Snapshot::read(&self.legacy_snapshot())?;
                        let old_key = derive_legacy_key(&password, &existing.salt)?;
                        existing.decrypt(&old_key)?
                    }
                };
                let salt = vault_file::random()?;
                vault_file::save(&self.directory, &snapshot, &key, &salt, &profiles)?;
                (salt, profiles)
            }
        };
        let output = profiles.iter().map(Into::into).collect();
        *session = Some(Session {
            key,
            salt,
            _file_lock: file_lock,
            profiles,
        });
        Ok(output)
    }

    pub fn profiles(&self) -> Result<Vec<ProfileSummary>> {
        let guard = self.session()?;
        let session = guard.as_ref().ok_or_else(AppError::locked)?;
        Ok(session.profiles.iter().map(Into::into).collect())
    }

    pub fn profile(&self, id: &str) -> Result<Profile> {
        let guard = self.session()?;
        let session = guard.as_ref().ok_or_else(AppError::locked)?;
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
        // 先生成加密快照并原子替换。磁盘写入失败时保留原会话和原文件。
        let mut next = session.profiles.clone();
        let result = edit(&mut next)?;
        vault_file::save(
            &self.directory,
            &self.snapshot(),
            &session.key,
            &session.salt,
            &next,
        )?;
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
        self.add_profile(Profile {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.into(),
            proxy: ProxyConfig::System,
            credentials: Default::default(),
            cloudflare_tokens: Default::default(),
            cloudflare_default: None,
        })
    }

    pub fn add_profile(&self, profile: Profile) -> Result<ProfileSummary> {
        self.edit(|profiles| {
            if profiles.len() >= 35 {
                return Err(AppError::new(
                    "limit",
                    "This vault already holds 35 profiles.",
                ));
            }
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
                if matches!(provider, Provider::Cloudflare | Provider::R2) {
                    profile.require_cloudflare_account(&credential.resource)?;
                }
                profile.credentials.insert(provider, credential);
            } else {
                profile.credentials.remove(&provider);
                if provider == Provider::Cloudflare {
                    profile.cloudflare_default = None;
                }
            }
            Ok(ProfileSummary::from(&*profile))
        })
    }

    pub fn change_cloudflare_token(
        &self,
        id: &str,
        change: ScopedTokenChange,
    ) -> Result<ProfileSummary> {
        self.edit(|profiles| {
            let profile = profiles
                .iter_mut()
                .find(|profile| profile.id == id)
                .ok_or_else(missing_profile)?;
            profile.change_cloudflare_token(change)?;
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

enum Initial {
    New(Option<Profile>),
    Migrate(Zeroizing<String>),
}

fn derive_legacy_key(password: &str, salt: &Salt) -> Result<Zeroizing<[u8; 32]>> {
    if password.is_empty() || password.len() > 512 {
        return Err(AppError::new(
            "validation",
            "Enter the passphrase used by the previous version.",
        ));
    }
    let mut key = Zeroizing::new([0; 32]);
    let params = Params::new(64 * 1024, 3, 1, Some(32)).map_err(|_| AppError::internal())?;
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, &mut *key)
        .map_err(|_| AppError::internal())?;
    Ok(key)
}

fn missing_profile() -> AppError {
    AppError::new(
        "not_found",
        "The selected profile is no longer in this vault.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> Profile {
        Profile {
            id: "test-profile".into(),
            name: "Cloudflare".into(),
            proxy: ProxyConfig::System,
            credentials: [(
                Provider::Cloudflare,
                Credential {
                    secret: "test-marker-not-a-real-token".into(),
                    resource: "11111111111111111111111111111111".into(),
                    origin: None,
                    key_id: None,
                    bucket: None,
                    allow_writes: false,
                },
            )]
            .into(),
            cloudflare_tokens: Default::default(),
            cloudflare_default: None,
        }
    }

    #[test]
    fn first_connection_persists_and_reopens_without_a_passphrase() {
        let dir = tempfile::tempdir().unwrap();
        let key = || Zeroizing::new([73; 32]);
        let vault = Vault::new(dir.path().to_owned());
        let marker = profile().credentials[&Provider::Cloudflare].secret.clone();
        let saved = vault.initialize(key(), Some(profile())).unwrap();
        assert_eq!(saved[0].id, "test-profile");
        assert!(!serde_json::to_string(&saved).unwrap().contains(&marker));
        assert!(
            !fs::read(vault.snapshot())
                .unwrap()
                .windows(marker.len())
                .any(|part| part == marker.as_bytes())
        );
        let reopened = Vault::new(dir.path().to_owned());
        assert_eq!(
            reopened.restore(key()).err().map(|error| error.kind),
            Some("vault_busy")
        );
        drop(vault);
        assert!(reopened.restore(Zeroizing::new([74; 32])).is_err());
        assert!(reopened.initialize(key(), None).is_err());
        reopened.restore(key()).unwrap();
        assert_eq!(
            reopened.profile("test-profile").unwrap().credentials[&Provider::Cloudflare].secret,
            marker
        );
    }

    #[test]
    fn default_token_can_be_renamed_scoped_and_removed_without_reentering_it() {
        use super::super::profile::CloudflareProduct::{Domains, Tunnel, Workers};

        let dir = tempfile::tempdir().unwrap();
        let key = || Zeroizing::new([74; 32]);
        let marker = profile().credentials[&Provider::Cloudflare].secret.clone();
        let vault = Vault::new(dir.path().into());
        let summary = vault.initialize(key(), Some(profile())).unwrap().remove(0);
        assert!(summary.has_cloudflare_product(Workers));
        let id = summary.id;
        let account = &summary.credentials[0].resource;
        let edit = |products: serde_json::Value| {
            serde_json::from_value(serde_json::json!({
                "operation": "saveDefault", "accountId": account, "secret": "", "allowWrites": true,
                "policy": { "label": " DNS operations ", "products": products }
            }))
            .unwrap()
        };
        assert!(
            vault
                .change_cloudflare_token(&id, edit(serde_json::json!([])))
                .is_err()
        );
        vault
            .change_cloudflare_token(&id, edit(serde_json::json!(["domains", "tunnel"])))
            .unwrap();
        vault
            .change_cloudflare_token(
                &id,
                ScopedTokenChange::Save {
                    token_id: None,
                    label: "Egress".into(),
                    account_id: account.clone(),
                    secret: "fixture-override".into(),
                    products: vec![Tunnel],
                    allow_writes: false,
                },
            )
            .unwrap();
        drop(vault);

        let vault = Vault::new(dir.path().into());
        let summary = vault.restore(key()).unwrap().remove(0);
        assert_eq!(
            summary
                .cloudflare_default
                .as_ref()
                .unwrap()
                .label
                .as_deref(),
            Some("DNS operations")
        );
        assert!(!serde_json::to_string(&summary).unwrap().contains(&marker));
        assert!(!summary.has_cloudflare_product(Workers));
        let saved = vault.profile(&id).unwrap();
        assert!(saved.cloudflare_credential(Workers).is_none());
        let domains = saved.cloudflare_credential(Domains).unwrap();
        assert_eq!(domains.secret, marker);
        assert!(domains.allow_writes);
        assert_eq!(
            saved.cloudflare_credential(Tunnel).unwrap().secret,
            "fixture-override"
        );
        let remaining = vault
            .set_credential(&id, Provider::Cloudflare, None)
            .unwrap();
        assert!(remaining.cloudflare_default.is_none());
        assert!(!remaining.has_cloudflare_product(Domains));
        assert!(remaining.has_cloudflare_product(Tunnel));
    }

    #[test]
    fn dedicated_tokens_keep_legacy_default_and_route_only_their_products_after_reopen() {
        use super::super::profile::CloudflareProduct::{Access, Domains, Tunnel, Workers};
        use crate::providers::cloudflare::Cloudflare;

        let dir = tempfile::tempdir().unwrap();
        let key = || Zeroizing::new([76; 32]);
        let vault = Vault::new(dir.path().to_owned());
        let summary = vault.initialize(key(), Some(profile())).unwrap().remove(0);
        let id = &summary.id;
        let account = summary.credentials[0].resource.as_str();
        let token = "fixture-dedicated-token";
        let save = |token_id, account_id: &str, secret: &str, products| ScopedTokenChange::Save {
            token_id,
            label: "Network operations".into(),
            account_id: account_id.into(),
            secret: secret.into(),
            products,
            allow_writes: true,
        };
        assert!(summary.cloudflare_tokens.is_empty());
        let updated = vault
            .change_cloudflare_token(id, save(None, account, token, vec![Tunnel, Access]))
            .unwrap();
        let entry = &updated.cloudflare_tokens[0];
        assert_eq!(entry.products, [Tunnel, Access]);
        assert!(!serde_json::to_string(&updated).unwrap().contains(token));
        let conflict = vault.change_cloudflare_token(
            id,
            save(None, account, "fixture-other", vec![Access, Workers]),
        );
        assert_eq!(conflict.err().unwrap().kind, "conflict");
        let other_account = "22222222222222222222222222222222";
        assert!(
            vault
                .change_cloudflare_token(
                    id,
                    save(None, other_account, "fixture-other", vec![Workers])
                )
                .is_err()
        );
        let mut mismatched = profile().credentials[&Provider::Cloudflare].clone();
        mismatched.resource = other_account.into();
        assert!(
            vault
                .set_credential(id, Provider::Cloudflare, Some(mismatched))
                .is_err()
        );
        assert!(
            !fs::read(vault.snapshot())
                .unwrap()
                .windows(token.len())
                .any(|part| part == token.as_bytes())
        );
        drop(vault);

        let reopened = Vault::new(dir.path().to_owned());
        reopened.restore(key()).unwrap();
        let persisted = reopened.profile(id).unwrap();
        assert_eq!(
            persisted.cloudflare_credential(Tunnel).unwrap().secret,
            token
        );
        assert_eq!(
            persisted.cloudflare_credential(Access).unwrap().secret,
            token
        );
        assert!(
            Cloudflare::for_product(&persisted, Access)
                .unwrap()
                .require_write()
                .is_ok()
        );
        assert!(
            Cloudflare::for_product(&persisted, Domains)
                .unwrap()
                .require_write()
                .is_err()
        );
        assert!(
            Cloudflare::for_product(&persisted, Workers)
                .unwrap()
                .require_write()
                .is_err()
        );
        reopened
            .change_cloudflare_token(id, save(Some(entry.id.clone()), account, "", vec![Tunnel]))
            .unwrap();
        let edited = reopened.profile(id).unwrap();
        assert_eq!(edited.cloudflare_credential(Tunnel).unwrap().secret, token);
        assert!(
            Cloudflare::for_product(&edited, Access)
                .unwrap()
                .require_write()
                .is_err()
        );
        reopened
            .change_cloudflare_token(
                id,
                ScopedTokenChange::Remove {
                    token_id: entry.id.clone(),
                },
            )
            .unwrap();
        assert!(
            Cloudflare::for_product(&reopened.profile(id).unwrap(), Tunnel)
                .unwrap()
                .require_write()
                .is_err()
        );
    }

    #[test]
    fn migrating_keeps_existing_settings_intact_and_requires_the_old_passphrase() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::new(dir.path().to_owned());
        let key = || Zeroizing::new([71; 32]);
        let password = || Zeroizing::new("old test passphrase".to_owned());
        let salt = [70; 32];
        let previous = vault.legacy_snapshot();
        vault_file::save(
            dir.path(),
            &previous,
            &derive_legacy_key(&password(), &salt).unwrap(),
            &salt,
            &[profile()],
        )
        .unwrap();
        let before = fs::read(&previous).unwrap();
        assert!(vault.status().unwrap().legacy);
        assert!(
            vault
                .migrate(key(), Zeroizing::new("wrong passphrase".into()))
                .is_err()
        );
        assert!(!vault.status().unwrap().exists);
        assert_eq!(
            vault.migrate(key(), password()).unwrap()[0].id,
            "test-profile"
        );
        assert_eq!(fs::read(previous).unwrap(), before);
        assert!(!vault.status().unwrap().legacy);
        drop(vault);
        let reopened = Vault::new(dir.path().to_owned());
        assert_eq!(reopened.restore(key()).unwrap()[0].id, "test-profile");
    }
}
