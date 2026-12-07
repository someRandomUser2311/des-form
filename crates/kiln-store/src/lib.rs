//! SQLite store (settings, providers, models, usage, projects, revisions) and the
//! encrypted secrets file.
//!
//! The database never holds secrets: API keys and secret header values live in the
//! encrypted secrets file, keyed by provider id. Everything else about a provider is here.

mod chat;
mod comments;
mod compaction;
mod manual;
mod migrations;
mod models;
mod projects;
mod providers;
mod revisions;
mod roles;
pub mod secrets;
mod settings;
mod usage;

use std::path::Path;

use rusqlite::Connection;

pub use chat::{
    AgentRole, Attachment, MessageRole, MessageRow, RunEnd, RunRow, RunStatus, ToolCallRow,
    ToolStatus,
};
pub use comments::{CommentRow, CommentStatus};
pub use compaction::CompactionRow;
pub use manual::ManualEdit;
pub use models::{Detected, ModelPatch, ModelRow, ModelSource, TokenParam};
pub use projects::{ChatRow, ProjectKind, ProjectRow};
pub use providers::{HeaderRow, ProviderKind, ProviderRow, TestResult};
pub use revisions::{FileEntry, NewRevision, RevisionRow, RevisionSource, RunBrief};
pub use roles::{APP_SCOPE, RoleAssignment};
pub use secrets::{FileSecretStore, KeychainStore, MemoryStore, SecretStore};
pub use usage::{
    CallStatus, ChatUsage, RoleTokens, UsageEntry, UsageFilter, UsageQuery, UsageRow, usage_csv,
};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("migration failed: {0}")]
    Migration(#[from] rusqlite_migration::Error),
    #[error("bad stored value: {0}")]
    Json(#[from] serde_json::Error),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("secret store error: {0}")]
    Secret(String),
    #[error("{0}")]
    Conflict(String),
}

pub type Result<T, E = StoreError> = std::result::Result<T, E>;

/// The app database. Wrap in a mutex; every method is a short synchronous query.
pub struct Store {
    conn: Connection,
}

impl Store {
    /// Open (and migrate) the database at `path`.
    pub fn open(path: &Path) -> Result<Self> {
        let mut conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Self::init(&mut conn)?;
        Ok(Self { conn })
    }

    /// An in-memory database, for tests.
    pub fn open_in_memory() -> Result<Self> {
        let mut conn = Connection::open_in_memory()?;
        Self::init(&mut conn)?;
        Ok(Self { conn })
    }

    fn init(conn: &mut Connection) -> Result<()> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        migrations::migrations().to_latest(conn)?;
        Ok(())
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }
}

/// Current time in Unix milliseconds.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// A new sortable id (UUID v7, simple form).
pub fn new_id() -> String {
    uuid::Uuid::now_v7().simple().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_are_valid() {
        migrations::migrations().validate().unwrap();
        Store::open_in_memory().unwrap();
    }
}
