//! Shared domain types, ids and errors used across Kiln crates.

pub mod llm;

use serde::Serialize;

/// Errors surfaced to the UI. Messages must never contain secrets (API keys, auth headers).
#[derive(Debug, thiserror::Error, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", content = "message", rename_all = "camelCase")]
pub enum KilnError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid input: {0}")]
    Invalid(String),
    /// The target changed since it was read (e.g. a file edited in another app).
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    Internal(String),
}

pub type Result<T, E = KilnError> = std::result::Result<T, E>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_serialize_with_kind_tag() {
        let json = serde_json::to_string(&KilnError::NotFound("project".into())).unwrap();
        assert_eq!(json, r#"{"kind":"notFound","message":"project"}"#);
    }
}
