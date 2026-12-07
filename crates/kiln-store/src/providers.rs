//! Provider connections (no secrets: those live in the encrypted secrets file).

use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

pub use kiln_core::llm::ProviderKind;

use crate::{Result, Store, StoreError, now_ms};

/// An extra request header. Secret header values are stored in the secrets file and
/// `value` is `None` here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct HeaderRow {
    pub name: String,
    pub secret: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TestResult {
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub at: i64,
    pub ok: bool,
    pub ms: Option<u32>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ProviderRow {
    pub id: String,
    pub kind: ProviderKind,
    pub name: String,
    /// OpenAI-compatible: the base URL including `/v1`. Azure: the resource endpoint.
    pub base_url: String,
    pub azure_api_version: Option<String>,
    /// Azure: use the `/openai/v1/` route (model in the body) instead of deployments.
    pub azure_v1_route: bool,
    pub headers: Vec<HeaderRow>,
    /// Allow private and loopback addresses (local LiteLLM, Ollama…).
    pub allow_private_network: bool,
    /// Last 4 characters of the API key, or `None` when no key is stored.
    pub key_hint: Option<String>,
    pub last_test: Option<TestResult>,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub created_at: i64,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub updated_at: i64,
}

const COLUMNS: &str = "id, kind, name, base_url, azure_api_version, azure_v1_route, headers, \
    allow_private_network, key_hint, last_test_at, last_test_ok, last_test_ms, last_test_error, \
    created_at, updated_at";

fn from_row(r: &Row<'_>) -> rusqlite::Result<(ProviderRow, String)> {
    let kind: String = r.get(1)?;
    let headers: String = r.get(6)?;
    let last_test_at: Option<i64> = r.get(9)?;
    Ok((
        ProviderRow {
            id: r.get(0)?,
            kind: ProviderKind::parse(&kind),
            name: r.get(2)?,
            base_url: r.get(3)?,
            azure_api_version: r.get(4)?,
            azure_v1_route: r.get(5)?,
            headers: Vec::new(),
            allow_private_network: r.get(7)?,
            key_hint: r.get(8)?,
            last_test: match last_test_at {
                Some(at) => Some(TestResult {
                    at,
                    ok: r.get::<_, Option<bool>>(10)?.unwrap_or(false),
                    ms: r.get(11)?,
                    error: r.get(12)?,
                }),
                None => None,
            },
            created_at: r.get(13)?,
            updated_at: r.get(14)?,
        },
        headers,
    ))
}

fn finish((mut row, headers): (ProviderRow, String)) -> Result<ProviderRow> {
    row.headers = serde_json::from_str(&headers)?;
    Ok(row)
}

/// Header list as stored: secret values are never written to the database.
fn stored_headers(headers: &[HeaderRow]) -> Result<String> {
    let clean: Vec<HeaderRow> = headers
        .iter()
        .map(|h| HeaderRow {
            name: h.name.clone(),
            secret: h.secret,
            value: if h.secret { None } else { h.value.clone() },
        })
        .collect();
    Ok(serde_json::to_string(&clean)?)
}

impl Store {
    pub fn list_providers(&self) -> Result<Vec<ProviderRow>> {
        let mut stmt = self.conn().prepare(&format!(
            "SELECT {COLUMNS} FROM providers ORDER BY created_at"
        ))?;
        let rows = stmt.query_map([], from_row)?;
        rows.map(|r| finish(r?)).collect()
    }

    pub fn provider(&self, id: &str) -> Result<ProviderRow> {
        let row = self
            .conn()
            .query_row(
                &format!("SELECT {COLUMNS} FROM providers WHERE id = ?1"),
                [id],
                from_row,
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("provider {id}")))?;
        finish(row)
    }

    /// Insert or update the editable fields of a provider. Test results and
    /// `created_at` of an existing row are kept.
    pub fn save_provider(&self, p: &ProviderRow) -> Result<ProviderRow> {
        let now = now_ms();
        self.conn().execute(
            "INSERT INTO providers (id, kind, name, base_url, azure_api_version, azure_v1_route,
                 headers, allow_private_network, key_hint, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)
             ON CONFLICT (id) DO UPDATE SET
                 kind = excluded.kind, name = excluded.name, base_url = excluded.base_url,
                 azure_api_version = excluded.azure_api_version,
                 azure_v1_route = excluded.azure_v1_route, headers = excluded.headers,
                 allow_private_network = excluded.allow_private_network,
                 key_hint = excluded.key_hint, updated_at = excluded.updated_at",
            params![
                p.id,
                p.kind.as_str(),
                p.name,
                p.base_url,
                p.azure_api_version,
                p.azure_v1_route,
                stored_headers(&p.headers)?,
                p.allow_private_network,
                p.key_hint,
                now,
            ],
        )?;
        self.provider(&p.id)
    }

    pub fn delete_provider(&self, id: &str) -> Result<()> {
        self.conn()
            .execute("DELETE FROM providers WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn set_provider_test(&self, id: &str, t: &TestResult) -> Result<()> {
        self.conn().execute(
            "UPDATE providers SET last_test_at = ?2, last_test_ok = ?3, last_test_ms = ?4,
                 last_test_error = ?5 WHERE id = ?1",
            params![id, t.at, t.ok, t.ms, t.error],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::new_id;

    pub(crate) fn sample(kind: ProviderKind) -> ProviderRow {
        ProviderRow {
            id: new_id(),
            kind,
            name: "Local LiteLLM".into(),
            base_url: "http://localhost:4000/v1".into(),
            azure_api_version: None,
            azure_v1_route: false,
            headers: vec![
                HeaderRow {
                    name: "x-team".into(),
                    secret: false,
                    value: Some("design".into()),
                },
                HeaderRow {
                    name: "x-virtual-key".into(),
                    secret: true,
                    value: Some("shh".into()),
                },
            ],
            allow_private_network: true,
            key_hint: Some("ab12".into()),
            last_test: None,
            created_at: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn save_list_update_delete() {
        let s = Store::open_in_memory().unwrap();
        let p = s.save_provider(&sample(ProviderKind::Openai)).unwrap();
        assert!(p.created_at > 0);
        // Secret header values never reach the database.
        assert_eq!(p.headers[1].value, None);
        assert_eq!(p.headers[0].value.as_deref(), Some("design"));
        let raw: String = s
            .conn()
            .query_row("SELECT headers FROM providers", [], |r| r.get(0))
            .unwrap();
        assert!(!raw.contains("shh"));

        s.set_provider_test(
            &p.id,
            &TestResult {
                at: 5,
                ok: true,
                ms: Some(120),
                error: None,
            },
        )
        .unwrap();
        let renamed = s
            .save_provider(&ProviderRow {
                name: "Renamed".into(),
                ..p.clone()
            })
            .unwrap();
        assert_eq!(renamed.name, "Renamed");
        assert_eq!(renamed.created_at, p.created_at);
        assert_eq!(renamed.last_test.as_ref().unwrap().ms, Some(120));
        assert_eq!(s.list_providers().unwrap().len(), 1);

        s.delete_provider(&p.id).unwrap();
        assert!(matches!(s.provider(&p.id), Err(StoreError::NotFound(_))));
    }
}
