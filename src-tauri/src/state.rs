//! App-wide state: the database, the secret store, the projects workspace and
//! cancellable in-flight calls.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use kiln_core::KilnError;
use kiln_projects::{ProjectError, Workspace};
use kiln_store::{KeychainStore, SecretStore, Store, StoreError};
use tauri::{AppHandle, Manager};
use tokio_util::sync::CancellationToken;

/// Setting: folder new projects are created in (default `~/Documents/Kiln Projects`).
pub const PROJECTS_DIR: &str = "projects.dir";

pub struct AppState {
    store: Mutex<Store>,
    pub secrets: Box<dyn SecretStore>,
    pub workspace: Workspace,
    /// App data folder (database, blobs, attachments).
    pub data_dir: PathBuf,
    running: Mutex<HashMap<String, CancellationToken>>,
}

/// Map a store error for the UI. Keychain messages never include the secret.
pub fn db_err(e: StoreError) -> KilnError {
    match e {
        StoreError::NotFound(what) => KilnError::NotFound(what),
        StoreError::Secret(msg) => KilnError::Internal(format!("keychain: {msg}")),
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

fn secret_store() -> Box<dyn SecretStore> {
    if cfg!(debug_assertions) && std::env::var("KILN_DEV_SECRETS").as_deref() == Ok("memory") {
        tracing::warn!("KILN_DEV_SECRETS=memory: API keys are kept in memory only (debug build)");
        return Box::new(kiln_store::MemoryStore::new());
    }
    Box::new(KeychainStore::new())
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
        Ok(Self {
            store: Mutex::new(store),
            secrets: secret_store(),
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
