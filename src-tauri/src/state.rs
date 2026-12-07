//! App-wide state: the database, the secret store, the projects workspace and
//! cancellable in-flight calls.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use kiln_core::KilnError;
use kiln_projects::{ProjectError, Workspace};
use kiln_store::secrets::{api_key_account, header_account};
use kiln_store::{FileSecretStore, KeychainStore, SecretStore, Store, StoreError};
use tauri::{AppHandle, Manager};
use tokio_util::sync::CancellationToken;

/// Setting: folder new projects are created in (default `~/Documents/Kiln Projects`).
pub const PROJECTS_DIR: &str = "projects.dir";
/// Setting: folder of the encrypted secrets file (default: the app data folder).
pub const SECRETS_DIR: &str = "secrets.dir";
/// Setting: keys saved in the OS keychain by earlier versions were moved to the file.
const KEYCHAIN_MOVED: &str = "secrets.keychainMoved";

pub struct AppState {
    store: Mutex<Store>,
    pub secrets: Arc<dyn SecretStore>,
    /// The secrets file (absent only in debug runs with in-memory secrets).
    pub secrets_file: Option<Arc<FileSecretStore>>,
    pub workspace: Workspace,
    /// App data folder (database, blobs, attachments).
    pub data_dir: PathBuf,
    running: Mutex<HashMap<String, CancellationToken>>,
}

/// Map a store error for the UI. Keychain messages never include the secret.
pub fn db_err(e: StoreError) -> KilnError {
    match e {
        StoreError::NotFound(what) => KilnError::NotFound(what),
        StoreError::Secret(msg) => KilnError::Internal(format!("API keys: {msg}")),
        StoreError::Conflict(msg) => KilnError::Conflict(msg),
        other => KilnError::Internal(other.to_string()),
    }
}

/// Map a projects error for the UI.
pub fn project_err(e: ProjectError) -> KilnError {
    match e {
        ProjectError::NotFound(what) => KilnError::NotFound(what),
        ProjectError::Invalid(msg) => KilnError::Invalid(msg),
        ProjectError::Conflict(msg) => KilnError::Conflict(msg),
        ProjectError::Store(e) => db_err(e),
        other => KilnError::Internal(other.to_string()),
    }
}

fn projects_dir(app: &AppHandle, store: &Store) -> Result<PathBuf, String> {
    if cfg!(debug_assertions)
        && let Ok(dir) = std::env::var("KILN_PROJECTS_DIR")
    {
        return Ok(PathBuf::from(dir));
    }
    if let Ok(Some(dir)) = store.setting::<String>(PROJECTS_DIR) {
        return Ok(PathBuf::from(dir));
    }
    let docs = app
        .path()
        .document_dir()
        .or_else(|_| app.path().home_dir())
        .map_err(|e| e.to_string())?;
    Ok(docs.join("Kiln Projects"))
}

fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    // Debug builds can point at a throwaway folder (tests, demos).
    if cfg!(debug_assertions)
        && let Ok(dir) = std::env::var("KILN_DATA_DIR")
    {
        return Ok(PathBuf::from(dir));
    }
    app.path().app_data_dir().map_err(|e| e.to_string())
}

/// Debug runs with `KILN_DEV_SECRETS=memory` keep keys in memory only.
pub fn memory_secrets() -> bool {
    cfg!(debug_assertions) && std::env::var("KILN_DEV_SECRETS").as_deref() == Ok("memory")
}

/// Folder of the secrets file: the user's choice, else the app data folder.
pub fn secrets_dir(store: &Store, data_dir: &std::path::Path) -> PathBuf {
    match store.setting::<Option<String>>(SECRETS_DIR) {
        Ok(Some(Some(dir))) => PathBuf::from(dir),
        _ => data_dir.to_path_buf(),
    }
}

/// Move keys that earlier versions kept in the OS keychain into the secrets
/// file, once. macOS may ask to allow access for each key. Keys it can't read
/// are left alone (the provider then shows a missing key to enter again).
fn move_keychain_keys(store: &Store, file: &FileSecretStore, keychain: &dyn SecretStore) {
    if store.setting::<bool>(KEYCHAIN_MOVED).ok().flatten() == Some(true) {
        return;
    }
    let Ok(providers) = store.list_providers() else {
        return;
    };
    let mut accounts = Vec::new();
    for p in &providers {
        if p.key_hint.is_some() {
            accounts.push(api_key_account(&p.id));
        }
        for h in p.headers.iter().filter(|h| h.secret) {
            accounts.push(header_account(&p.id, &h.name));
        }
    }
    let have = file.accounts().unwrap_or_default();
    let todo: Vec<_> = accounts.into_iter().filter(|a| !have.contains(a)).collect();
    if !todo.is_empty() {
        let (mut moved, mut failed) = (0, 0);
        for acc in &todo {
            match keychain.get(acc) {
                Ok(Some(v)) => match file.set(acc, &v) {
                    Ok(()) => {
                        moved += 1;
                        if let Err(e) = keychain.delete(acc) {
                            tracing::warn!(error = %e, "moved a key but couldn't remove it from the keychain");
                        }
                    }
                    Err(e) => {
                        failed += 1;
                        tracing::warn!(error = %e, "couldn't write a key to the secrets file");
                    }
                },
                Ok(None) => {}
                Err(e) => {
                    failed += 1;
                    tracing::warn!(error = %e, "couldn't read a key from the keychain");
                }
            }
        }
        tracing::info!(
            moved,
            failed,
            "moved API keys from the keychain to the secrets file"
        );
    }
    store.set_setting(KEYCHAIN_MOVED, &true).ok();
}

impl AppState {
    pub fn open(app: &AppHandle) -> Result<Self, String> {
        let dir = data_dir(app)?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
        let path = dir.join("kiln.db");
        let store = Store::open(&path).map_err(|e| format!("open {}: {e}", path.display()))?;
        tracing::info!(db = %path.display(), "database ready");
        let projects = projects_dir(app, &store)?;
        let workspace = Workspace::new(dir.join("blobs"), &projects, dir.join("library"))
            .map_err(|e| e.to_string())?;
        tracing::info!(projects = %projects.display(), "projects folder");
        let (secrets, secrets_file): (Arc<dyn SecretStore>, _) = if memory_secrets() {
            tracing::warn!(
                "KILN_DEV_SECRETS=memory: API keys are kept in memory only (debug build)"
            );
            (Arc::new(kiln_store::MemoryStore::new()), None)
        } else {
            let file = Arc::new(FileSecretStore::new(&secrets_dir(&store, &dir)));
            tracing::info!(secrets = %file.path().display(), "secrets file");
            move_keychain_keys(&store, &file, &KeychainStore::new());
            (file.clone(), Some(file))
        };
        Ok(Self {
            store: Mutex::new(store),
            secrets,
            secrets_file,
            workspace,
            data_dir: dir,
            running: Mutex::new(HashMap::new()),
        })
    }

    /// The database. Hold the guard only for synchronous queries, never across `.await`.
    pub fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The database mutex itself, for the workspace (which locks it briefly per query).
    pub fn db(&self) -> &Mutex<Store> {
        &self.store
    }

    /// Register a cancellable call under `id` (replacing any previous one).
    pub fn begin(&self, id: &str) -> CancellationToken {
        let token = CancellationToken::new();
        if let Some(old) = self
            .running
            .lock()
            .unwrap()
            .insert(id.to_string(), token.clone())
        {
            old.cancel();
        }
        token
    }

    pub fn end(&self, id: &str) {
        self.running.lock().unwrap().remove(id);
    }

    pub fn cancel(&self, id: &str) -> bool {
        match self.running.lock().unwrap().remove(id) {
            Some(t) => {
                t.cancel();
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kiln_store::MemoryStore;
    use kiln_store::{HeaderRow, ProviderKind, ProviderRow};

    #[test]
    fn keychain_keys_move_to_the_file_once() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("kiln.db")).unwrap();
        let p = store
            .save_provider(&ProviderRow {
                id: "p1".into(),
                kind: ProviderKind::Openai,
                name: "LiteLLM".into(),
                base_url: "https://llm.example.com/v1".into(),
                azure_api_version: None,
                azure_v1_route: false,
                headers: vec![HeaderRow {
                    name: "X-Team".into(),
                    secret: true,
                    value: None,
                }],
                allow_private_network: false,
                key_hint: Some("1234".into()),
                last_test: None,
                created_at: 0,
                updated_at: 0,
            })
            .unwrap();
        let old = MemoryStore::new();
        old.set(&api_key_account(&p.id), "sk-old-1234").unwrap();
        old.set(&header_account(&p.id, "X-Team"), "team-secret")
            .unwrap();
        let file = FileSecretStore::new(dir.path());

        move_keychain_keys(&store, &file, &old);
        assert_eq!(
            file.get(&api_key_account(&p.id)).unwrap().as_deref(),
            Some("sk-old-1234")
        );
        assert_eq!(
            file.get(&header_account(&p.id, "X-Team"))
                .unwrap()
                .as_deref(),
            Some("team-secret")
        );
        assert_eq!(
            old.get(&api_key_account(&p.id)).unwrap(),
            None,
            "removed from the keychain"
        );

        // Only once: a key put back in the keychain later is not read again.
        old.set(&api_key_account(&p.id), "sk-new-9999").unwrap();
        file.delete(&api_key_account(&p.id)).unwrap();
        move_keychain_keys(&store, &file, &old);
        assert_eq!(file.get(&api_key_account(&p.id)).unwrap(), None);
    }
}
