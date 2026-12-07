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

/// A usage row with the names the Usage page shows.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct UsageEntry {
    pub row: UsageRow,
    /// None when the project is gone or the call had none.
    pub project_name: Option<String>,
    pub chat_title: Option<String>,
}

/// The Usage page's filters, for the CSV export.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct UsageQuery {
    /// Last N days (0: everything kept).
    pub days: u32,
    pub project_id: Option<String>,
    pub chat_id: Option<String>,
    pub model: Option<String>,
    pub provider_name: Option<String>,
    pub role: Option<String>,
}

impl UsageQuery {
    pub fn matches(&self, e: &UsageEntry) -> bool {
        let eq = |want: &Option<String>, have: &Option<String>| {
            want.as_ref().is_none_or(|w| have.as_ref() == Some(w))
        };
        eq(&self.project_id, &e.row.project_id)
            && eq(&self.chat_id, &e.row.chat_id)
            && eq(&self.role, &e.row.role)
            && self.model.as_ref().is_none_or(|m| *m == e.row.model)
            && self
                .provider_name
                .as_ref()
                .is_none_or(|p| *p == e.row.provider_name)
    }
}

fn csv_cell(s: &str) -> String {
    // Cells starting with = + - @ would run as formulas in a spreadsheet.
    let s = if s.starts_with(['=', '+', '-', '@']) && s.parse::<f64>().is_err() {
        format!("'{s}")
    } else {
        s.to_string()
    };
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

/// The request log as CSV (RFC 4180), one row per call, oldest first.
pub fn usage_csv(entries: &[UsageEntry]) -> String {
    let mut out = String::from(
        "time_utc,project,chat,role,purpose,provider,model,input_tokens,cached_input_tokens,output_tokens,reasoning_tokens,estimated,ttft_ms,total_ms,status,http_status,error,retries,cost_usd\r\n",
    );
    let opt = |v: Option<u32>| v.map(|n| n.to_string()).unwrap_or_default();
    let mut rows: Vec<&UsageEntry> = entries.iter().collect();
    rows.sort_by_key(|e| (e.row.at, e.row.id));
    for e in rows {
        let r = &e.row;
        let cells = [
            utc(r.at),
            csv_cell(e.project_name.as_deref().unwrap_or("")),
            csv_cell(e.chat_title.as_deref().unwrap_or("")),
            csv_cell(r.role.as_deref().unwrap_or("")),
            csv_cell(&r.purpose),
            csv_cell(&r.provider_name),
            csv_cell(&r.model),
            opt(r.prompt_tokens),
            opt(r.cached_tokens),
            opt(r.completion_tokens),
            opt(r.reasoning_tokens),
            r.estimated.to_string(),
            opt(r.ttft_ms),
            r.latency_ms.to_string(),
            r.status.as_str().to_string(),
            r.http_status.map(|h| h.to_string()).unwrap_or_default(),
            csv_cell(r.error_code.as_deref().unwrap_or("")),
            r.retries.to_string(),
            r.cost_usd.map(|c| format!("{c:.6}")).unwrap_or_default(),
        ];
        out.push_str(&cells.join(","));
        out.push_str("\r\n");
    }
    out
}

/// `2026-12-07T10:15:30Z` from Unix ms (proleptic Gregorian, UTC).
fn utc(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil-from-days (H. Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

impl Store {
    /// Every call since `since` (Unix ms), newest first, with project and chat names.
    pub fn usage_entries(&self, since: i64) -> Result<Vec<UsageEntry>> {
        let cols = COLUMNS
            .split(", ")
            .map(|c| format!("u.{}", c.trim()))
            .collect::<Vec<_>>()
            .join(", ");
        let mut stmt = self.conn().prepare(&format!(
            "SELECT {cols}, p.name, c.title FROM usage_log u
             LEFT JOIN projects p ON p.id = u.project_id
             LEFT JOIN chats c ON c.id = u.chat_id
             WHERE u.at >= ?1 ORDER BY u.at DESC, u.id DESC LIMIT 200000"
        ))?;
        let rows = stmt.query_map(params![since], |r| {
            Ok(UsageEntry {
                row: from_row(r)?,
                project_name: r.get(23)?,
                chat_title: r.get(24)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Delete every usage row; returns how many there were.
    pub fn clear_usage(&self) -> Result<usize> {
        Ok(self.conn().execute("DELETE FROM usage_log", [])?)
    }

    /// Delete usage rows older than `before` (Unix ms).
    pub fn prune_usage(&self, before: i64) -> Result<usize> {
        Ok(self
            .conn()
            .execute("DELETE FROM usage_log WHERE at < ?1", params![before])?)
    }

    pub fn usage_count(&self) -> Result<u64> {
        Ok(self
            .conn()
            .query_row("SELECT COUNT(*) FROM usage_log", [], |r| r.get::<_, i64>(0))?
            as u64)
    }

    /// Priced spend since `since`: in total, and for the project that spent most.
    pub fn spend_since(&self, since: i64) -> Result<(f64, Option<(String, f64)>)> {
        let total: f64 = self.conn().query_row(
            "SELECT COALESCE(SUM(cost_usd), 0) FROM usage_log WHERE at >= ?1",
            params![since],
            |r| r.get(0),
        )?;
        let top = self
            .conn()
            .query_row(
                "SELECT project_id, SUM(cost_usd) AS c FROM usage_log
                 WHERE at >= ?1 AND project_id IS NOT NULL AND cost_usd IS NOT NULL
                 GROUP BY project_id ORDER BY c DESC LIMIT 1",
                params![since],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)),
            )
            .ok();
        Ok((total, top))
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
    fn entries_csv_and_retention() {
        let s = Store::open_in_memory().unwrap();
        for (i, (at, model)) in [(1_000, "a"), (90_000_000, "b,c"), (180_000_000, "=cmd")]
            .iter()
            .enumerate()
        {
            s.insert_usage(&UsageRow {
                at: *at,
                purpose: "chat".into(),
                provider_name: "Mock".into(),
                model: (*model).into(),
                prompt_tokens: Some(10 + i as u32),
                cost_usd: Some(0.5),
                ..Default::default()
            })
            .unwrap();
        }
        let all = s.usage_entries(0).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].row.model, "=cmd");
        let csv = usage_csv(&all);
        let lines: Vec<&str> = csv.split("\r\n").collect();
        assert!(lines[0].starts_with("time_utc,project,chat"));
        assert!(lines[1].starts_with("1970-01-01T00:00:01Z,,,,chat,Mock,a,10,"));
        assert!(lines[2].contains(",\"b,c\","));
        assert!(lines[3].contains(",'=cmd,"));
        assert_eq!(utc(1_765_102_530_000), "2025-12-07T10:15:30Z");
        assert_eq!(s.spend_since(0).unwrap().0, 1.5);
        assert_eq!(s.prune_usage(100_000_000).unwrap(), 2);
        assert_eq!(s.usage_count().unwrap(), 1);
        assert_eq!(s.clear_usage().unwrap(), 1);
        let q = UsageQuery {
            model: Some("a".into()),
            ..Default::default()
        };
        assert!(q.matches(&all[2]) && !q.matches(&all[0]));
    }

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
