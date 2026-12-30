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

/// `strong` takes 256 MB and most of a second, so guessing is slow. Only the first kind of backup lacks it.
pub fn key_from_passphrase(passphrase: &str, salt: &[u8], strong: bool) -> Result<Key> {
    let mut key = [0u8; 32];
    let cost = if strong { argon2::Params::new(256 * 1024, 3, 1, None).map_err(|e| anyhow!("{e}"))? } else { Default::default() };
    argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, cost)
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

/// One person's half of a safety number: six groups of five digits, about 100 bits, from their public key.
/// Each half stands alone, so finding a key that looks like another person's means matching all of a half.
pub fn digits(public: &[u8; 32]) -> Vec<String> {
    use sha2::{Digest, Sha512};
    let h = Sha512::new().chain_update(b"notbadchat safety number 1").chain_update(public).finalize();
    let group = |b: &[u8]| b.iter().fold(0u64, |n, b| n << 8 | u64::from(*b)) % 100_000;
    h.chunks(5).take(6).map(|b| format!("{:05}", group(b))).collect()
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
    #[cfg(target_os = "macos")]
    pub use super::mac::{load, save};
    #[cfg(target_os = "windows")]
    pub use {load_own as load, save_own as save};

    pub fn load_own(dir: &Path) -> Result<Option<Key>> {
        match entry(dir)?.get_secret() {
            Ok(v) => Ok(Some(to_key(v)?)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(anyhow!("NotBadChat could not read its key from the system keychain: {e}")),
        }
    }
    #[cfg(target_os = "windows")]
    pub fn save_own(dir: &Path, key: &Key) -> Result<()> {
        entry(dir)?
            .set_secret(key)
            .map_err(|e| anyhow!("NotBadChat could not save its key in the system keychain: {e}"))
    }
}

/// The Mac keychain ties what an app saves to that exact build, unless the app is signed with a paid Apple
/// account. Every update would then ask for the Mac's password. Apple's own `security` tool stays the
/// same across updates, so it holds the key for us.
#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use anyhow::{Context, ensure};
    use base64::{Engine, engine::general_purpose::STANDARD as B64};
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    const TOOL: &str = "/usr/bin/security";
    const SERVICE: &str = "NotBadChat history key";
    const NOT_FOUND: i32 = 44;

    fn find(dir: &Path) -> Result<Option<Key>> {
        let o = Command::new(TOOL).args(["find-generic-password", "-s", SERVICE, "-a"]).arg(dir).arg("-w").output()?;
        if o.status.code() == Some(NOT_FOUND) {
            return Ok(None);
        }
        ensure!(o.status.success(), "NotBadChat could not read its key from the system keychain: {}", String::from_utf8_lossy(&o.stderr).trim());
        Ok(Some(to_key(B64.decode(o.stdout.trim_ascii())?)?))
    }

    pub fn load(dir: &Path) -> Result<Option<Key>> {
        if let Some(k) = find(dir)? {
            return Ok(Some(k));
        }
        // Up to 0.1.2 the app saved it itself. macOS asks once before this version may read that.
        let old = keychain::load_own(dir)?;
        if let Some(k) = &old {
            save(dir, k)?;
        }
        Ok(old)
    }

    pub fn save(dir: &Path, key: &Key) -> Result<()> {
        let account = dir.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
        ensure!(!account.contains('\n'), "NotBadChat's folder has a name the keychain cannot hold");
        // The key goes in through a pipe, because other programs can see a command's arguments.
        let mut c = Command::new(TOOL).arg("-i").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
        let line = format!("add-generic-password -U -s \"{SERVICE}\" -a \"{account}\" -w {}\n", B64.encode(key));
        c.stdin.take().context("no way in")?.write_all(line.as_bytes())?;
        c.wait()?;
        ensure!(find(dir)?.as_ref() == Some(key), "NotBadChat could not save its key in the system keychain");
        Ok(())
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
