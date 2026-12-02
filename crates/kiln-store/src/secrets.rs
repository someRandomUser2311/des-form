//! Secrets (API keys, secret header values) in the OS credential store.
//!
//! Nothing here logs or formats a secret value. Errors carry only the keychain's
//! own message, which never includes the secret.

use std::collections::HashMap;
use std::sync::Mutex;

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

/// The macOS Keychain / Windows Credential Manager.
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
