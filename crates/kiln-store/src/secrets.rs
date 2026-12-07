//! Secrets (API keys, secret header values).
//!
//! Kiln keeps them in one encrypted JSON file on disk ([`FileSecretStore`]).
//! [`KeychainStore`] remains only to move keys saved by earlier versions out of
//! the OS keychain.
//!
//! Nothing here logs or formats a secret value. Errors never include one.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use chacha20poly1305::aead::{Aead, AeadCore, KeyInit, OsRng, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};

use crate::{Result, StoreError};

/// Keychain service name for every Kiln secret.
pub const SERVICE: &str = "com.kiln.app";

pub trait SecretStore: Send + Sync {
    fn get(&self, account: &str) -> Result<Option<String>>;
    fn set(&self, account: &str, secret: &str) -> Result<()>;
    /// Remove a secret. Removing one that doesn't exist is not an error.
    fn delete(&self, account: &str) -> Result<()>;
}

/// Account name of a provider's API key.
pub fn api_key_account(provider_id: &str) -> String {
    format!("provider:{provider_id}:api-key")
}

/// Account name of a provider's secret header value.
pub fn header_account(provider_id: &str, header: &str) -> String {
    format!(
        "provider:{provider_id}:header:{}",
        header.to_ascii_lowercase()
    )
}

/// Last 4 characters of a key, for display.
pub fn key_hint(key: &str) -> Option<String> {
    let chars: Vec<char> = key.trim().chars().collect();
    (chars.len() >= 8).then(|| chars[chars.len() - 4..].iter().collect())
}

/// File name of the encrypted secrets file.
pub const SECRETS_FILE: &str = "secrets.json";

/// Key material compiled into the app. A build can supply its own with the
/// `KILN_SECRETS_KEY` environment variable at compile time; files written by a
/// build with one key can't be read by a build with another.
const KEY_MATERIAL: &str = match option_env!("KILN_SECRETS_KEY") {
    Some(k) => k,
    None => "kiln/secrets/v1/5d0f7c2e-9a41-4b8e-b3c6-71e2a8f4d019",
};

fn cipher() -> XChaCha20Poly1305 {
    let key = blake3::derive_key("Kiln secrets file v1", KEY_MATERIAL.as_bytes());
    XChaCha20Poly1305::new(&key.into())
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct SecretsFile {
    version: u32,
    #[serde(default)]
    note: String,
    /// Account name → base64(24-byte nonce ‖ ciphertext). The account name is
    /// bound to its value as associated data, so values can't be swapped.
    #[serde(default)]
    entries: BTreeMap<String, String>,
}

const NOTE: &str = "Kiln API keys, encrypted by the app. Do not edit.";

fn seal(account: &str, secret: &str) -> Result<String> {
    let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
    let ct = cipher()
        .encrypt(
            &nonce,
            Payload {
                msg: secret.as_bytes(),
                aad: account.as_bytes(),
            },
        )
        .map_err(|_| StoreError::Secret("could not encrypt".into()))?;
    let mut out = nonce.to_vec();
    out.extend_from_slice(&ct);
    Ok(B64.encode(out))
}

fn open(account: &str, sealed: &str) -> Result<String> {
    let bad = || {
        StoreError::Secret(format!(
            "the saved value for {account} can't be decrypted (damaged, or written by a different build of Kiln); enter the key again"
        ))
    };
    let raw = B64.decode(sealed).map_err(|_| bad())?;
    if raw.len() < 24 {
        return Err(bad());
    }
    let (nonce, ct) = raw.split_at(24);
    let pt = cipher()
        .decrypt(
            XNonce::from_slice(nonce),
            Payload {
                msg: ct,
                aad: account.as_bytes(),
            },
        )
        .map_err(|_| bad())?;
    String::from_utf8(pt).map_err(|_| bad())
}

/// Secrets in one encrypted JSON file (`secrets.json`), readable only by the
/// user (mode 0600 on macOS and Linux). Each value is sealed with
/// XChaCha20-Poly1305 under a key built into the app.
pub struct FileSecretStore {
    path: Mutex<PathBuf>,
}

impl FileSecretStore {
    /// A store whose file is `dir/secrets.json` (created on first write).
    pub fn new(dir: &Path) -> Self {
        Self {
            path: Mutex::new(dir.join(SECRETS_FILE)),
        }
    }

    pub fn path(&self) -> PathBuf {
        self.path.lock().unwrap().clone()
    }

    fn read(path: &Path) -> Result<SecretsFile> {
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| {
                StoreError::Secret(format!(
                    "{} is not a Kiln secrets file: {e}",
                    path.display()
                ))
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(SecretsFile::default()),
            Err(e) => Err(StoreError::Secret(format!(
                "can't read {}: {e}",
                path.display()
            ))),
        }
    }

    fn write(path: &Path, file: &SecretsFile) -> Result<()> {
        let io =
            |e: std::io::Error| StoreError::Secret(format!("can't write {}: {e}", path.display()));
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let file = SecretsFile {
            version: 1,
            note: NOTE.into(),
            entries: file.entries.clone(),
        };
        let json = serde_json::to_vec_pretty(&file).expect("serializable");
        let tmp = path.with_extension("json.tmp");
        {
            use std::io::Write;
            let mut opts = std::fs::OpenOptions::new();
            opts.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            let mut f = opts.open(&tmp).map_err(io)?;
            f.write_all(&json).map_err(io)?;
            f.sync_all().map_err(io)?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600)).map_err(io)?;
        }
        std::fs::rename(&tmp, path).map_err(io)
    }

    /// Every account with a saved value.
    pub fn accounts(&self) -> Result<Vec<String>> {
        let path = self.path.lock().unwrap();
        Ok(Self::read(&path)?.entries.into_keys().collect())
    }

    /// Move the file to `dir`. If `dir` already has a secrets file, its values
    /// are kept unless this store has the same account (then this one wins).
    /// Returns the new path.
    pub fn move_to(&self, dir: &Path) -> Result<PathBuf> {
        let mut path = self.path.lock().unwrap();
        let target = dir.join(SECRETS_FILE);
        if target == *path {
            return Ok(target);
        }
        let mine = Self::read(&path)?;
        let mut merged = Self::read(&target)?;
        // Check the other file's values open with this build's key.
        for (acc, v) in &merged.entries {
            open(acc, v)?;
        }
        merged.entries.extend(mine.entries);
        Self::write(&target, &merged)?;
        if path.exists() {
            std::fs::remove_file(&*path).map_err(|e| {
                StoreError::Secret(format!("moved, but can't remove {}: {e}", path.display()))
            })?;
        }
        *path = target.clone();
        Ok(target)
    }
}

impl SecretStore for FileSecretStore {
    fn get(&self, account: &str) -> Result<Option<String>> {
        let path = self.path.lock().unwrap();
        match Self::read(&path)?.entries.get(account) {
            Some(v) => open(account, v).map(Some),
            None => Ok(None),
        }
    }

    fn set(&self, account: &str, secret: &str) -> Result<()> {
        let path = self.path.lock().unwrap();
        let mut file = Self::read(&path)?;
        file.entries
            .insert(account.to_string(), seal(account, secret)?);
        Self::write(&path, &file)
    }

    fn delete(&self, account: &str) -> Result<()> {
        let path = self.path.lock().unwrap();
        let mut file = Self::read(&path)?;
        if file.entries.remove(account).is_some() {
            Self::write(&path, &file)?;
        }
        Ok(())
    }
}

/// The macOS Keychain / Windows Credential Manager. Used only to move keys
/// saved by earlier versions into the secrets file.
pub struct KeychainStore {
    service: String,
}

impl KeychainStore {
    pub fn new() -> Self {
        Self {
            service: SERVICE.to_string(),
        }
    }

    fn entry(&self, account: &str) -> Result<keyring::Entry> {
        keyring::Entry::new(&self.service, account).map_err(secret_err)
    }
}

impl Default for KeychainStore {
    fn default() -> Self {
        Self::new()
    }
}

fn secret_err(e: keyring::Error) -> StoreError {
    StoreError::Secret(e.to_string())
}

impl SecretStore for KeychainStore {
    fn get(&self, account: &str) -> Result<Option<String>> {
        match self.entry(account)?.get_password() {
            Ok(s) => Ok(Some(s)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(secret_err(e)),
        }
    }

    fn set(&self, account: &str, secret: &str) -> Result<()> {
        self.entry(account)?
            .set_password(secret)
            .map_err(secret_err)
    }

    fn delete(&self, account: &str) -> Result<()> {
        match self.entry(account)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(secret_err(e)),
        }
    }
}

/// In-process secrets, for tests and (debug builds only) development without
/// keychain prompts after every rebuild.
#[derive(Default)]
pub struct MemoryStore {
    map: Mutex<HashMap<String, String>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecretStore for MemoryStore {
    fn get(&self, account: &str) -> Result<Option<String>> {
        Ok(self.map.lock().unwrap().get(account).cloned())
    }
    fn set(&self, account: &str, secret: &str) -> Result<()> {
        self.map
            .lock()
            .unwrap()
            .insert(account.to_string(), secret.to_string());
        Ok(())
    }
    fn delete(&self, account: &str) -> Result<()> {
        self.map.lock().unwrap().remove(account);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_and_names() {
        let s = MemoryStore::new();
        let acc = api_key_account("p1");
        assert_eq!(acc, "provider:p1:api-key");
        assert_eq!(header_account("p1", "X-Key"), "provider:p1:header:x-key");
        assert_eq!(s.get(&acc).unwrap(), None);
        s.set(&acc, "sk-123456789").unwrap();
        assert_eq!(s.get(&acc).unwrap().as_deref(), Some("sk-123456789"));
        s.delete(&acc).unwrap();
        s.delete(&acc).unwrap();
        assert_eq!(s.get(&acc).unwrap(), None);
        assert_eq!(key_hint("sk-123456789").as_deref(), Some("6789"));
        assert_eq!(key_hint("short"), None);
    }

    #[test]
    fn file_store_encrypts_and_moves() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let s = FileSecretStore::new(a.path());
        let acc = api_key_account("p1");
        assert_eq!(s.get(&acc).unwrap(), None);
        s.set(&acc, "sk-live-secret-1234").unwrap();
        s.set("provider:p1:header:x-team", "hdr-value").unwrap();
        let text = std::fs::read_to_string(a.path().join(SECRETS_FILE)).unwrap();
        assert!(!text.contains("sk-live-secret-1234") && !text.contains("hdr-value"));
        assert!(text.contains(&acc), "account names stay readable");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(a.path().join(SECRETS_FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // A fresh store (next launch) reads it back.
        let again = FileSecretStore::new(a.path());
        assert_eq!(
            again.get(&acc).unwrap().as_deref(),
            Some("sk-live-secret-1234")
        );
        // Same plaintext, different nonce each time.
        let v1 = seal(&acc, "x").unwrap();
        assert_ne!(v1, seal(&acc, "x").unwrap());
        // A value moved to another account doesn't open.
        assert!(open("provider:p2:api-key", &v1).is_err());
        // Tampering is detected.
        let mut raw = B64.decode(&v1).unwrap();
        *raw.last_mut().unwrap() ^= 1;
        assert!(open(&acc, &B64.encode(raw)).is_err());

        // Move, merging with a file already there.
        let other = FileSecretStore::new(b.path());
        other.set("provider:p9:api-key", "kept").unwrap();
        other.set(&acc, "older").unwrap();
        let to = s.move_to(b.path()).unwrap();
        assert_eq!(to, b.path().join(SECRETS_FILE));
        assert!(!a.path().join(SECRETS_FILE).exists());
        assert_eq!(s.get(&acc).unwrap().as_deref(), Some("sk-live-secret-1234"));
        assert_eq!(
            s.get("provider:p9:api-key").unwrap().as_deref(),
            Some("kept")
        );
        assert_eq!(s.accounts().unwrap().len(), 3);
        s.delete(&acc).unwrap();
        s.delete(&acc).unwrap();
        assert_eq!(s.get(&acc).unwrap(), None);
    }

    /// Touches the real keychain; run by hand with `--ignored`.
    #[test]
    #[ignore]
    fn keychain_round_trip() {
        let s = KeychainStore::new();
        let acc = "test:kiln-store:round-trip";
        s.set(acc, "value-1").unwrap();
        assert_eq!(s.get(acc).unwrap().as_deref(), Some("value-1"));
        s.delete(acc).unwrap();
        assert_eq!(s.get(acc).unwrap(), None);
    }
}
