//! Local encryption: XChaCha20-Poly1305 with a random master key.
use anyhow::{Result, anyhow, bail};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use std::path::Path;

pub type Key = [u8; 32];

pub fn random<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("the system random source is unavailable");
    b
}

/// `aad` names where the value lives, so a stored value cannot be moved to another place.
pub fn seal(key: &Key, aad: &str, plain: &[u8]) -> Vec<u8> {
    let nonce: [u8; 24] = random();
    let mut out = nonce.to_vec();
    let sealed = XChaCha20Poly1305::new(key.into())
        .encrypt(XNonce::from_slice(&nonce), Payload { msg: plain, aad: aad.as_bytes() })
        .expect("encryption of an in-memory buffer cannot fail");
    out.extend(sealed);
    out
}

pub fn open(key: &Key, aad: &str, sealed: &[u8]) -> Result<Vec<u8>> {
    if sealed.len() < 24 {
        bail!("stored value is damaged");
    }
    let (nonce, body) = sealed.split_at(24);
    XChaCha20Poly1305::new(key.into())
        .decrypt(XNonce::from_slice(nonce), Payload { msg: body, aad: aad.as_bytes() })
        .map_err(|_| anyhow!("could not unlock this data"))
}

pub fn key_from_passphrase(passphrase: &str, salt: &[u8]) -> Result<Key> {
    let mut key = [0u8; 32];
    argon2::Argon2::default()
        .hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .map_err(|e| anyhow!("{e}"))?;
    Ok(key)
}

fn to_key(v: Vec<u8>) -> Result<Key> {
    v.try_into().map_err(|_| anyhow!("the saved key has the wrong size"))
}

/// Tests and Linux keep the key in a private file. Mac and Windows use the system keychain.
fn use_file() -> bool {
    cfg!(not(any(target_os = "macos", target_os = "windows"))) || std::env::var_os("NOTBADCHAT_KEY_FILE").is_some()
}

pub fn load_key(dir: &Path) -> Result<Option<Key>> {
    if use_file() {
        return match std::fs::read(dir.join("key")) {
            Ok(v) => Ok(Some(to_key(v)?)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        };
    }
    keychain::load(dir)
}

pub fn save_key(dir: &Path, key: &Key) -> Result<()> {
    if use_file() {
        return write_private(&dir.join("key"), key);
    }
    keychain::save(dir, key)
}

pub fn write_private(path: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(path)?.write_all(data)?;
    Ok(())
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
mod keychain {
    use super::*;
    fn entry(dir: &Path) -> Result<keyring::Entry> {
        Ok(keyring::Entry::new("NotBadChat", &dir.to_string_lossy())?)
    }
    pub fn load(dir: &Path) -> Result<Option<Key>> {
        match entry(dir)?.get_secret() {
            Ok(v) => Ok(Some(to_key(v)?)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(anyhow!("NotBadChat could not read its key from the system keychain: {e}")),
        }
    }
    pub fn save(dir: &Path, key: &Key) -> Result<()> {
        entry(dir)?
            .set_secret(key)
            .map_err(|e| anyhow!("NotBadChat could not save its key in the system keychain: {e}"))
    }
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod keychain {
    use super::*;
    pub fn load(_: &Path) -> Result<Option<Key>> {
        Ok(None)
    }
    pub fn save(_: &Path, _: &Key) -> Result<()> {
        bail!("no keychain on this system")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sealed_values_are_bound_to_key_and_place() {
        let k: Key = random();
        let s = seal(&k, "a", b"hello");
        assert_eq!(open(&k, "a", &s).unwrap(), b"hello");
        assert!(open(&k, "b", &s).is_err());
        assert!(open(&random(), "a", &s).is_err());
    }
}
