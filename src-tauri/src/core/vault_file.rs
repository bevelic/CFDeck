use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};

use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use tempfile::NamedTempFile;
use zeroize::Zeroizing;

use super::{
    error::{AppError, Result},
    profile::Profile,
};

const MAGIC: &[u8; 8] = b"CFDeck\x00\x01";
const SALT_LEN: usize = 32;
const NONCE_OFFSET: usize = MAGIC.len() + SALT_LEN;
const HEADER_LEN: usize = NONCE_OFFSET + NONCE_LEN;
const SNAPSHOT_LIMIT: u64 = 16 * 1024 * 1024;
pub type Salt = [u8; SALT_LEN];

pub struct Snapshot {
    body: Zeroizing<Vec<u8>>,
    pub salt: Salt,
}

pub fn random<const N: usize>() -> Result<[u8; N]> {
    let mut array = [0; N];
    getrandom::fill(&mut array).map_err(|_| AppError::internal())?;
    Ok(array)
}

fn cipher(key: &[u8; 32]) -> Result<LessSafeKey> {
    UnboundKey::new(&CHACHA20_POLY1305, key)
        .map(LessSafeKey::new)
        .map_err(|_| AppError::internal())
}

fn unlock_error() -> AppError {
    AppError::new("vault_unlock", "Wrong passphrase or damaged vault.")
}

fn too_large() -> AppError {
    AppError::new("vault_format", "The vault file exceeds the size limit.")
}

impl Snapshot {
    pub fn read(path: &Path) -> Result<Self> {
        let mut body = Zeroizing::new(Vec::new());
        let length = File::open(path)
            .and_then(|file| file.take(SNAPSHOT_LIMIT + 1).read_to_end(&mut body))
            .map_err(|_| unlock_error())?;
        if length as u64 > SNAPSHOT_LIMIT {
            return Err(too_large());
        }
        if !body.starts_with(MAGIC) || length < HEADER_LEN + CHACHA20_POLY1305.tag_len() {
            return Err(unlock_error());
        }
        let salt = body[MAGIC.len()..NONCE_OFFSET]
            .try_into()
            .map_err(|_| unlock_error())?;
        Ok(Self { body, salt })
    }

    pub fn decrypt(mut self, key: &[u8; 32]) -> Result<Vec<Profile>> {
        let (header, encrypted) = self.body.split_at_mut(HEADER_LEN);
        let nonce = Nonce::try_assume_unique_for_key(&header[NONCE_OFFSET..])
            .map_err(|_| unlock_error())?;
        let plain = cipher(key)?
            .open_in_place(nonce, Aad::from(&*header), encrypted)
            .map_err(|_| unlock_error())?;
        serde_json::from_slice(plain).map_err(|_| unlock_error())
    }
}

pub fn save(
    directory: &Path,
    path: &Path,
    key: &[u8; 32],
    salt: &Salt,
    profiles: &[Profile],
) -> Result<()> {
    let mut body = Zeroizing::new(serde_json::to_vec(profiles).map_err(|_| AppError::internal())?);
    if (HEADER_LEN + body.len() + CHACHA20_POLY1305.tag_len()) as u64 > SNAPSHOT_LIMIT {
        return Err(too_large());
    }
    // 每次写入使用系统随机数生成 nonce；认证头部版本、盐和 nonce。
    let nonce = random::<NONCE_LEN>()?;
    let mut header = [0; HEADER_LEN];
    header[..MAGIC.len()].copy_from_slice(MAGIC);
    header[MAGIC.len()..NONCE_OFFSET].copy_from_slice(salt);
    header[NONCE_OFFSET..].copy_from_slice(&nonce);
    let tag = cipher(key)?
        .seal_in_place_separate_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(header),
            &mut body,
        )
        .map_err(|_| AppError::internal())?;

    // 同一目录写入并原子替换，只把密文与鉴权头写盘。
    let mut temp = NamedTempFile::new_in(directory).map_err(|_| AppError::internal())?;
    temp.write_all(&header).map_err(|_| AppError::internal())?;
    temp.write_all(&body).map_err(|_| AppError::internal())?;
    temp.write_all(tag.as_ref())
        .map_err(|_| AppError::internal())?;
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
    fn authenticates_header_and_ciphertext_and_uses_a_fresh_nonce() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.vault");
        let key = [71; 32];
        let salt = [72; SALT_LEN];
        save(dir.path(), &path, &key, &salt, &[]).unwrap();
        let first = std::fs::read(&path).unwrap();
        save(dir.path(), &path, &key, &salt, &[]).unwrap();
        let next = std::fs::read(&path).unwrap();
        assert_ne!(
            &first[NONCE_OFFSET..HEADER_LEN],
            &next[NONCE_OFFSET..HEADER_LEN]
        );
        assert!(
            Snapshot::read(&path)
                .unwrap()
                .decrypt(&key)
                .unwrap()
                .is_empty()
        );
        for offset in [MAGIC.len(), NONCE_OFFSET, HEADER_LEN, next.len() - 1] {
            let mut damaged = next.clone();
            damaged[offset] ^= 1;
            std::fs::write(&path, damaged).unwrap();
            assert!(Snapshot::read(&path).unwrap().decrypt(&key).is_err());
        }
    }
}
