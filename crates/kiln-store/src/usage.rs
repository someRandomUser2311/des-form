//! One row per logical model call: token counts and timings only, never content.

use rusqlite::{Row, params};
use serde::{Deserialize, Serialize};

use crate::{Result, Store};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum CallStatus {
    #[default]
    Ok,
    Error,
    Cancelled,
}

impl CallStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Error => "error",
            Self::Cancelled => "cancelled",
        }
    }
    fn parse(s: &str) -> Self {
        match s {
            "ok" => Self::Ok,
            "cancelled" => Self::Cancelled,
            _ => Self::Error,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct UsageRow {
    /// Assigned on insert.
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub id: i64,
    /// Unix ms when the request started.
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub at: i64,
    pub project_id: Option<String>,
    pub chat_id: Option<String>,
    pub message_id: Option<String>,
    pub run_id: Option<String>,
    pub role: Option<String>,
    pub purpose: String,
    pub provider_id: Option<String>,
    pub provider_name: String,
    pub model: String,
    pub prompt_tokens: Option<u32>,
    pub completion_tokens: Option<u32>,
    pub cached_tokens: Option<u32>,
    pub reasoning_tokens: Option<u32>,
    /// Token counts are our estimate (the provider reported none).
    pub estimated: bool,
    pub ttft_ms: Option<u32>,
    pub latency_ms: u32,
    pub status: CallStatus,
    pub http_status: Option<u16>,
    pub error_code: Option<String>,
    pub retries: u32,
    pub cost_usd: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct UsageFilter {
    #[cfg_attr(feature = "specta", specta(type = Option<specta_typescript::Number>))]
    pub since: Option<i64>,
    pub project_id: Option<String>,
    pub chat_id: Option<String>,
    /// Defaults to 100, at most 1000.
    pub limit: Option<u32>,
}

const COLUMNS: &str = "id, at, project_id, chat_id, message_id, run_id, role, purpose, provider_id, \
    provider_name, model, prompt_tokens, completion_tokens, cached_tokens, reasoning_tokens, \
    estimated, ttft_ms, latency_ms, status, http_status, error_code, retries, cost_usd";

fn from_row(r: &Row<'_>) -> rusqlite::Result<UsageRow> {
    Ok(UsageRow {
        id: r.get(0)?,
        at: r.get(1)?,
        project_id: r.get(2)?,
        chat_id: r.get(3)?,
        message_id: r.get(4)?,
        run_id: r.get(5)?,
        role: r.get(6)?,
        purpose: r.get(7)?,
        provider_id: r.get(8)?,
        provider_name: r.get(9)?,
        model: r.get(10)?,
        prompt_tokens: r.get(11)?,
        completion_tokens: r.get(12)?,
        cached_tokens: r.get(13)?,
        reasoning_tokens: r.get(14)?,
        estimated: r.get(15)?,
        ttft_ms: r.get(16)?,
        latency_ms: r.get(17)?,
        status: CallStatus::parse(&r.get::<_, String>(18)?),
        http_status: r.get(19)?,
        error_code: r.get(20)?,
        retries: r.get(21)?,
        cost_usd: r.get(22)?,
    })
}

impl Store {
    /// Insert a usage row (its `id` is ignored) and return the new id.
    pub fn insert_usage(&self, u: &UsageRow) -> Result<i64> {
        self.conn().execute(
            "INSERT INTO usage_log (at, project_id, chat_id, message_id, run_id, role, purpose,
                 provider_id, provider_name, model, prompt_tokens, completion_tokens, cached_tokens,
                 reasoning_tokens, estimated, ttft_ms, latency_ms, status, http_status, error_code,
                 retries, cost_usd)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
                 ?18, ?19, ?20, ?21, ?22)",
            params![
                u.at,
                u.project_id,
                u.chat_id,
                u.message_id,
                u.run_id,
                u.role,
                u.purpose,
                u.provider_id,
                u.provider_name,
                u.model,
                u.prompt_tokens,
                u.completion_tokens,
                u.cached_tokens,
                u.reasoning_tokens,
                u.estimated,
                u.ttft_ms,
                u.latency_ms,
                u.status.as_str(),
                u.http_status,
                u.error_code,
                u.retries,
                u.cost_usd,
            ],
        )?;
        Ok(self.conn().last_insert_rowid())
    }

    /// Newest first.
    pub fn recent_usage(&self, f: &UsageFilter) -> Result<Vec<UsageRow>> {
        let limit = f.limit.unwrap_or(100).min(1000);
        let mut stmt = self.conn().prepare(&format!(
            "SELECT {COLUMNS} FROM usage_log
             WHERE (?1 IS NULL OR at >= ?1) AND (?2 IS NULL OR project_id = ?2)
               AND (?3 IS NULL OR chat_id = ?3)
             ORDER BY at DESC, id DESC LIMIT ?4"
        ))?;
        let rows = stmt.query_map(params![f.since, f.project_id, f.chat_id, limit], from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

/// Tokens one role used in a chat.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RoleTokens {
    /// `lead`, `editor`, … or `other` for calls without a role.
    pub role: String,
    pub tokens: u32,
    pub requests: u32,
}

/// Totals for one chat (requirements TU-3).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ChatUsage {
    pub requests: u32,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub cached_tokens: u32,
    pub reasoning_tokens: u32,
    /// Requests that needed at least one retry.
    pub retried: u32,
    pub errors: u32,
    /// Requests whose counts are our estimate.
    pub estimated: u32,
    /// Sum over the requests whose model has prices.
    pub cost_usd: Option<f64>,
    /// Requests without a price (their cost isn't in `cost_usd`).
    pub unpriced: u32,
    pub by_role: Vec<RoleTokens>,
}

impl Store {
    pub fn chat_usage(&self, chat_id: &str) -> Result<ChatUsage> {
        let mut u = self.conn().query_row(
            "SELECT COUNT(*), COALESCE(SUM(prompt_tokens), 0), COALESCE(SUM(completion_tokens), 0),
                    COALESCE(SUM(cached_tokens), 0), COALESCE(SUM(reasoning_tokens), 0),
                    COALESCE(SUM(retries > 0), 0), COALESCE(SUM(status = 'error'), 0),
                    COALESCE(SUM(estimated), 0), SUM(cost_usd),
                    COALESCE(SUM(cost_usd IS NULL AND status = 'ok'), 0)
             FROM usage_log WHERE chat_id = ?1",
            [chat_id],
            |r| {
                Ok(ChatUsage {
                    requests: r.get(0)?,
                    prompt_tokens: r.get(1)?,
                    completion_tokens: r.get(2)?,
                    cached_tokens: r.get(3)?,
                    reasoning_tokens: r.get(4)?,
                    retried: r.get(5)?,
                    errors: r.get(6)?,
                    estimated: r.get(7)?,
                    cost_usd: r.get(8)?,
                    unpriced: r.get(9)?,
                    by_role: vec![],
                })
            },
        )?;
        let mut stmt = self.conn().prepare(
            "SELECT COALESCE(role, 'other') AS r,
                    COALESCE(SUM(prompt_tokens), 0) + COALESCE(SUM(completion_tokens), 0), COUNT(*)
             FROM usage_log WHERE chat_id = ?1 GROUP BY r ORDER BY 2 DESC",
        )?;
        u.by_role = stmt
            .query_map([chat_id], |r| {
                Ok(RoleTokens {
                    role: r.get(0)?,
                    tokens: r.get(1)?,
                    requests: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(u)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_and_filter() {
        let s = Store::open_in_memory().unwrap();
        for (i, chat) in ["a", "b", "a"].iter().enumerate() {
            s.insert_usage(&UsageRow {
                at: 1000 + i as i64,
                chat_id: Some((*chat).into()),
                purpose: "chat".into(),
                provider_name: "Mock".into(),
                model: "mock-gpt".into(),
                prompt_tokens: Some(10),
                completion_tokens: Some(5),
                ttft_ms: Some(42),
                latency_ms: 300,
                status: if i == 2 {
                    CallStatus::Cancelled
                } else {
                    CallStatus::Ok
                },
                ..Default::default()
            })
            .unwrap();
        }
        let all = s.recent_usage(&UsageFilter::default()).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].status, CallStatus::Cancelled);
        assert_eq!(all[0].ttft_ms, Some(42));
        let a = s
            .recent_usage(&UsageFilter {
                chat_id: Some("a".into()),
                since: Some(1001),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(a.len(), 1);

        let cu = s.chat_usage("a").unwrap();
        assert_eq!(
            (cu.requests, cu.prompt_tokens, cu.completion_tokens),
            (2, 20, 10)
        );
        assert_eq!(
            cu.by_role,
            vec![RoleTokens {
                role: "other".into(),
                tokens: 30,
                requests: 2
            }]
        );
        assert_eq!(cu.cost_usd, None);
        assert_eq!(s.chat_usage("none").unwrap().requests, 0);
    }
}
