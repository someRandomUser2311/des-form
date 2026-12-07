//! Models offered by a provider, with detected capabilities and user overrides.

use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

pub use kiln_core::llm::{TokenParam, WireApi};

use crate::{Result, Store, StoreError, new_id, now_ms};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum ModelSource {
    /// Listed by the provider's `/models`.
    Discovered,
    /// Added by hand (the provider doesn't list it).
    Manual,
    /// An Azure deployment name.
    Deployment,
}

impl ModelSource {
    fn as_str(self) -> &'static str {
        match self {
            Self::Discovered => "discovered",
            Self::Manual => "manual",
            Self::Deployment => "deployment",
        }
    }
    fn parse(s: &str) -> Self {
        match s {
            "discovered" => Self::Discovered,
            "deployment" => Self::Deployment,
            _ => Self::Manual,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ModelRow {
    pub id: String,
    pub provider_id: String,
    /// Model id sent in requests, or the Azure deployment name.
    pub name: String,
    pub source: ModelSource,
    pub tools_detected: Option<bool>,
    pub vision_detected: Option<bool>,
    /// Whether the provider reports token usage on streamed responses.
    pub stream_usage: Option<bool>,
    pub tools_override: Option<bool>,
    pub vision_override: Option<bool>,
    pub context_window: Option<u32>,
    pub max_output: Option<u32>,
    pub token_param: TokenParam,
    /// USD per 1M tokens.
    pub price_in: Option<f64>,
    pub price_out: Option<f64>,
    pub price_cached: Option<f64>,
    /// The API the user picked; `None` is Auto.
    pub api_override: Option<WireApi>,
    /// The API a call or test found works (Auto follows it).
    pub api_detected: Option<WireApi>,
    #[cfg_attr(feature = "specta", specta(type = Option<specta_typescript::Number>))]
    pub last_tested_at: Option<i64>,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub created_at: i64,
}

impl ModelRow {
    /// Effective tool support: the user's override, else what the test found.
    pub fn tools(&self) -> Option<bool> {
        self.tools_override.or(self.tools_detected)
    }
    pub fn vision(&self) -> Option<bool> {
        self.vision_override.or(self.vision_detected)
    }
    /// The API to call: the user's choice, else what worked, else a guess from the name.
    pub fn api(&self) -> WireApi {
        self.api_override
            .or(self.api_detected)
            .unwrap_or_else(|| WireApi::guess(&self.name))
    }
}

/// The user-editable part of a model.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ModelPatch {
    pub tools_override: Option<bool>,
    pub vision_override: Option<bool>,
    pub context_window: Option<u32>,
    pub max_output: Option<u32>,
    pub token_param: TokenParam,
    pub price_in: Option<f64>,
    pub price_out: Option<f64>,
    pub price_cached: Option<f64>,
    #[serde(default)]
    pub api_override: Option<WireApi>,
}

/// What a connection test learned. `None` leaves the stored value unchanged.
#[derive(Debug, Clone, Copy, Default)]
pub struct Detected {
    pub tools: Option<bool>,
    pub vision: Option<bool>,
    pub stream_usage: Option<bool>,
    pub token_param: Option<TokenParam>,
    pub api: Option<WireApi>,
}

const COLUMNS: &str = "id, provider_id, name, source, tools_detected, vision_detected, stream_usage, \
    tools_override, vision_override, context_window, max_output, token_param, price_in, price_out, \
    price_cached, last_tested_at, created_at, api_override, api_detected";

fn from_row(r: &Row<'_>) -> rusqlite::Result<ModelRow> {
    Ok(ModelRow {
        id: r.get(0)?,
        provider_id: r.get(1)?,
        name: r.get(2)?,
        source: ModelSource::parse(&r.get::<_, String>(3)?),
        tools_detected: r.get(4)?,
        vision_detected: r.get(5)?,
        stream_usage: r.get(6)?,
        tools_override: r.get(7)?,
        vision_override: r.get(8)?,
        context_window: r.get(9)?,
        max_output: r.get(10)?,
        token_param: TokenParam::parse(&r.get::<_, String>(11)?),
        price_in: r.get(12)?,
        price_out: r.get(13)?,
        price_cached: r.get(14)?,
        last_tested_at: r.get(15)?,
        created_at: r.get(16)?,
        api_override: r
            .get::<_, Option<String>>(17)?
            .as_deref()
            .and_then(WireApi::parse),
        api_detected: r
            .get::<_, Option<String>>(18)?
            .as_deref()
            .and_then(WireApi::parse),
    })
}

impl Store {
    /// Models of one provider, or of all providers.
    pub fn list_models(&self, provider_id: Option<&str>) -> Result<Vec<ModelRow>> {
        let mut stmt = self.conn().prepare(&format!(
            "SELECT {COLUMNS} FROM models WHERE ?1 IS NULL OR provider_id = ?1
             ORDER BY provider_id, name COLLATE NOCASE"
        ))?;
        let rows = stmt.query_map([provider_id], from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn model(&self, id: &str) -> Result<ModelRow> {
        self.conn()
            .query_row(
                &format!("SELECT {COLUMNS} FROM models WHERE id = ?1"),
                [id],
                from_row,
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("model {id}")))
    }

    pub fn find_model(&self, provider_id: &str, name: &str) -> Result<Option<ModelRow>> {
        Ok(self
            .conn()
            .query_row(
                &format!("SELECT {COLUMNS} FROM models WHERE provider_id = ?1 AND name = ?2"),
                [provider_id, name],
                from_row,
            )
            .optional()?)
    }

    /// Add a model, or return the existing one with that name.
    pub fn add_model(
        &self,
        provider_id: &str,
        name: &str,
        source: ModelSource,
        context_window: Option<u32>,
    ) -> Result<ModelRow> {
        if let Some(m) = self.find_model(provider_id, name)? {
            return Ok(m);
        }
        let id = new_id();
        self.conn().execute(
            "INSERT INTO models (id, provider_id, name, source, context_window, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                id,
                provider_id,
                name,
                source.as_str(),
                context_window,
                now_ms()
            ],
        )?;
        self.model(&id)
    }

    pub fn update_model(&self, id: &str, p: &ModelPatch) -> Result<ModelRow> {
        let n = self.conn().execute(
            "UPDATE models SET tools_override = ?2, vision_override = ?3, context_window = ?4,
                 max_output = ?5, token_param = ?6, price_in = ?7, price_out = ?8, price_cached = ?9,
                 api_override = ?10
             WHERE id = ?1",
            params![
                id,
                p.tools_override,
                p.vision_override,
                p.context_window,
                p.max_output,
                p.token_param.as_str(),
                p.price_in,
                p.price_out,
                p.price_cached,
                p.api_override.map(WireApi::as_str),
            ],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound(format!("model {id}")));
        }
        self.model(id)
    }

    pub fn record_detected(&self, id: &str, d: Detected) -> Result<()> {
        self.conn().execute(
            "UPDATE models SET
                 tools_detected = COALESCE(?2, tools_detected),
                 vision_detected = COALESCE(?3, vision_detected),
                 stream_usage = COALESCE(?4, stream_usage),
                 token_param = COALESCE(?5, token_param),
                 api_detected = COALESCE(?7, api_detected),
                 last_tested_at = ?6
             WHERE id = ?1",
            params![
                id,
                d.tools,
                d.vision,
                d.stream_usage,
                d.token_param.map(TokenParam::as_str),
                now_ms(),
                d.api.map(WireApi::as_str),
            ],
        )?;
        Ok(())
    }

    /// Remember the API a call had to switch to (Auto follows it from then on).
    pub fn set_model_api_detected(&self, id: &str, api: WireApi) -> Result<()> {
        self.conn().execute(
            "UPDATE models SET api_detected = ?2 WHERE id = ?1",
            params![id, api.as_str()],
        )?;
        Ok(())
    }

    pub fn delete_model(&self, id: &str) -> Result<()> {
        self.conn()
            .execute("DELETE FROM models WHERE id = ?1", [id])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::ProviderKind;
    use crate::{HeaderRow, ProviderRow};

    fn provider(s: &Store) -> String {
        s.save_provider(&ProviderRow {
            id: new_id(),
            kind: ProviderKind::Azure,
            name: "Azure".into(),
            base_url: "https://x.openai.azure.com".into(),
            azure_api_version: Some("2024-10-21".into()),
            azure_v1_route: false,
            headers: Vec::<HeaderRow>::new(),
            allow_private_network: false,
            key_hint: None,
            last_test: None,
            created_at: 0,
            updated_at: 0,
        })
        .unwrap()
        .id
    }

    #[test]
    fn add_detect_override_cascade() {
        let s = Store::open_in_memory().unwrap();
        let pid = provider(&s);
        let m = s
            .add_model(&pid, "gpt-4o", ModelSource::Deployment, Some(128_000))
            .unwrap();
        // Adding the same name again returns the existing row.
        assert_eq!(
            s.add_model(&pid, "gpt-4o", ModelSource::Manual, None)
                .unwrap()
                .id,
            m.id
        );
        assert_eq!(m.tools(), None);

        s.record_detected(
            &m.id,
            Detected {
                tools: Some(true),
                vision: Some(false),
                stream_usage: Some(true),
                token_param: None,
                api: Some(WireApi::Responses),
            },
        )
        .unwrap();
        s.record_detected(
            &m.id,
            Detected {
                vision: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        let m2 = s.model(&m.id).unwrap();
        assert_eq!(
            (m2.api_detected, m2.api()),
            (Some(WireApi::Responses), WireApi::Responses)
        );
        s.set_model_api_detected(&m.id, WireApi::ChatCompletions)
            .unwrap();
        assert_eq!(s.model(&m.id).unwrap().api(), WireApi::ChatCompletions);
        assert_eq!(
            (m2.tools(), m2.vision(), m2.stream_usage),
            (Some(true), Some(true), Some(true))
        );
        assert!(m2.last_tested_at.is_some());

        let m3 = s
            .update_model(
                &m.id,
                &ModelPatch {
                    tools_override: Some(false),
                    token_param: TokenParam::MaxCompletionTokens,
                    price_in: Some(2.5),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(m3.tools(), Some(false));
        assert_eq!(m3.token_param, TokenParam::MaxCompletionTokens);
        assert_eq!(m3.context_window, None);

        s.delete_provider(&pid).unwrap();
        assert!(s.list_models(None).unwrap().is_empty());
    }
}
