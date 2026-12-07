//! The usage log: one row per logical model call.

use kiln_core::KilnError;
use kiln_providers::{CallOutcome, ProviderError};
use kiln_store::{CallStatus, ModelRow, ProviderRow, UsageFilter, UsageRow};
use tauri::State;

use crate::state::{AppState, db_err};

/// Cost in USD from the model's prices, if it has them.
fn cost(model: Option<&ModelRow>, u: &kiln_providers::Usage) -> Option<f64> {
    let m = model?;
    let (pin, pout) = (m.price_in?, m.price_out?);
    let cached = u.cached_tokens.unwrap_or(0).min(u.prompt_tokens) as f64;
    let fresh = u.prompt_tokens as f64 - cached;
    let pcached = m.price_cached.unwrap_or(pin);
    Some((fresh * pin + cached * pcached + u.completion_tokens as f64 * pout) / 1_000_000.0)
}

#[derive(Default)]
pub struct CallContext {
    pub chat_id: Option<String>,
    pub project_id: Option<String>,
    pub run_id: Option<String>,
    pub role: Option<String>,
}

/// Write the usage row for a finished call and return it.
pub fn log_call(
    state: &AppState,
    provider: &ProviderRow,
    model: Option<&ModelRow>,
    model_name: &str,
    purpose: &str,
    out: &CallOutcome,
    ctx: Option<CallContext>,
) -> Result<UsageRow, KilnError> {
    let ctx = ctx.unwrap_or_default();
    let r = &out.record;
    let status = match &out.error {
        None => CallStatus::Ok,
        Some(ProviderError::Cancelled) => CallStatus::Cancelled,
        Some(_) => CallStatus::Error,
    };
    let billed = r.http_status.is_some_and(|s| (200..300).contains(&s));
    let mut row = UsageRow {
        id: 0,
        at: r.started_at_ms,
        project_id: ctx.project_id,
        chat_id: ctx.chat_id,
        message_id: None,
        run_id: ctx.run_id,
        role: ctx.role,
        purpose: purpose.into(),
        provider_id: Some(provider.id.clone()),
        provider_name: provider.name.clone(),
        model: model_name.into(),
        prompt_tokens: billed.then_some(r.usage.prompt_tokens),
        completion_tokens: billed.then_some(r.usage.completion_tokens),
        cached_tokens: r.usage.cached_tokens,
        reasoning_tokens: r.usage.reasoning_tokens,
        estimated: r.estimated,
        ttft_ms: r.ttft_ms,
        latency_ms: r.latency_ms,
        status,
        http_status: r.http_status,
        error_code: out.error.as_ref().map(|e| e.code().to_string()),
        retries: r.retries,
        cost_usd: if billed { cost(model, &r.usage) } else { None },
    };
    row.id = state.store().insert_usage(&row).map_err(db_err)?;
    // A call that had to switch API (Chat Completions ↔ Responses): Auto uses
    // the one that worked from now on.
    if let (Some(m), Some(api)) = (model, r.learned.api)
        && m.api_override.is_none()
        && m.api_detected != Some(api)
    {
        state
            .store()
            .set_model_api_detected(&m.id, api)
            .map_err(db_err)?;
        tracing::info!(model = %m.name, api = api.as_str(), "model API switched");
    }
    tracing::debug!(
        target: "kiln::usage",
        purpose,
        model = model_name,
        prompt = ?row.prompt_tokens,
        completion = ?row.completion_tokens,
        estimated = row.estimated,
        ttft_ms = ?row.ttft_ms,
        latency_ms = row.latency_ms,
        status = ?row.status,
        "usage"
    );
    Ok(row)
}

#[tauri::command]
#[specta::specta]
pub fn usage_recent(
    state: State<'_, AppState>,
    filter: UsageFilter,
) -> Result<Vec<UsageRow>, KilnError> {
    state.store().recent_usage(&filter).map_err(db_err)
}

// ---- Usage page (requirements TU-4, TU-6, TU-8) ------------------------------

pub const RETENTION: &str = "usage.retentionMonths";
pub const BUDGET: &str = "usage.budget";
const DAY_MS: i64 = 86_400_000;
const BUDGET_WINDOW_DAYS: i64 = 30;

/// A soft spending limit: it only warns, never blocks a request.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Budget {
    /// USD per 30 days.
    pub limit_usd: f64,
    /// For each project on its own, or everything together.
    pub per_project: bool,
    /// Warn at this share of the limit (50–100).
    pub warn_pct: u32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UsageSettings {
    /// Keep the log this many months (0: forever). Default 12.
    pub retention_months: u32,
    pub budget: Option<Budget>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn usage_settings_of(store: &kiln_store::Store) -> UsageSettings {
    UsageSettings {
        retention_months: store.setting(RETENTION).ok().flatten().unwrap_or(12),
        budget: store
            .setting::<Option<Budget>>(BUDGET)
            .ok()
            .flatten()
            .flatten(),
    }
}

/// Delete rows older than the retention period. Returns how many went.
pub fn apply_retention(store: &kiln_store::Store) -> usize {
    let months = usage_settings_of(store).retention_months;
    if months == 0 {
        return 0;
    }
    let before = now_ms() - i64::from(months) * 30 * DAY_MS;
    store.prune_usage(before).unwrap_or(0)
}

/// Every call in the last `days` days (0: everything kept), with names.
#[tauri::command]
#[specta::specta]
pub fn usage_entries(
    state: State<'_, AppState>,
    days: u32,
) -> Result<Vec<kiln_store::UsageEntry>, KilnError> {
    let since = if days == 0 {
        0
    } else {
        now_ms() - i64::from(days) * DAY_MS
    };
    state.store().usage_entries(since).map_err(db_err)
}

/// Write the filtered request log to `path` as CSV. Returns the row count.
#[tauri::command]
#[specta::specta]
pub fn usage_export_csv(
    state: State<'_, AppState>,
    query: kiln_store::UsageQuery,
    path: String,
) -> Result<u32, KilnError> {
    let since = if query.days == 0 {
        0
    } else {
        now_ms() - i64::from(query.days) * DAY_MS
    };
    let rows: Vec<_> = state
        .store()
        .usage_entries(since)
        .map_err(db_err)?
        .into_iter()
        .filter(|e| query.matches(e))
        .collect();
    let csv = kiln_store::usage_csv(&rows);
    let out = std::path::PathBuf::from(&path);
    let tmp = out.with_extension("kiln-part");
    std::fs::write(&tmp, csv.as_bytes())
        .and_then(|()| std::fs::rename(&tmp, &out))
        .map_err(|e| KilnError::Internal(format!("couldn't write {path}: {e}")))?;
    tracing::info!(rows = rows.len(), "exported usage CSV");
    Ok(rows.len() as u32)
}

/// Delete the whole usage log. Returns how many rows were deleted.
#[tauri::command]
#[specta::specta]
pub fn usage_clear(state: State<'_, AppState>) -> Result<u32, KilnError> {
    let n = state.store().clear_usage().map_err(db_err)?;
    tracing::info!(rows = n, "cleared the usage log");
    Ok(n as u32)
}

#[tauri::command]
#[specta::specta]
pub fn usage_settings(state: State<'_, AppState>) -> Result<UsageSettings, KilnError> {
    let store = state.store();
    Ok(usage_settings_of(&store))
}

/// Save retention and budget; a shorter retention prunes right away.
#[tauri::command]
#[specta::specta]
pub fn usage_set_settings(
    state: State<'_, AppState>,
    settings: UsageSettings,
) -> Result<UsageSettings, KilnError> {
    if let Some(b) = &settings.budget
        && !(b.limit_usd.is_finite() && b.limit_usd > 0.0)
    {
        return Err(KilnError::Invalid("Set a limit above $0.".into()));
    }
    let mut settings = settings;
    if let Some(b) = settings.budget.as_mut() {
        b.warn_pct = b.warn_pct.clamp(50, 100);
    }
    let store = state.store();
    store
        .set_setting(RETENTION, &settings.retention_months)
        .map_err(db_err)?;
    store
        .set_setting(BUDGET, &settings.budget)
        .map_err(db_err)?;
    let pruned = apply_retention(&store);
    if pruned > 0 {
        tracing::info!(rows = pruned, "pruned usage rows past retention");
    }
    Ok(usage_settings_of(&store))
}

/// Spend against the soft limit over the last 30 days.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BudgetStatus {
    pub budget: Budget,
    /// Total spend, or the top project's when the limit is per project.
    pub used_usd: f64,
    /// The project the figure is for (per-project limits).
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    /// At or past the warning share.
    pub warn: bool,
    pub over: bool,
}

#[tauri::command]
#[specta::specta]
pub fn usage_budget_status(state: State<'_, AppState>) -> Result<Option<BudgetStatus>, KilnError> {
    let store = state.store();
    let Some(budget) = usage_settings_of(&store).budget else {
        return Ok(None);
    };
    let since = now_ms() - BUDGET_WINDOW_DAYS * DAY_MS;
    let (total, top) = store.spend_since(since).map_err(db_err)?;
    let (used, project_id) = if budget.per_project {
        top.map(|(p, c)| (c, Some(p))).unwrap_or((0.0, None))
    } else {
        (total, None)
    };
    let project_name = project_id
        .as_deref()
        .and_then(|id| store.find_project(id).ok().flatten())
        .map(|p| p.name);
    Ok(Some(BudgetStatus {
        warn: used >= budget.limit_usd * f64::from(budget.warn_pct) / 100.0,
        over: used >= budget.limit_usd,
        budget,
        used_usd: used,
        project_id,
        project_name,
    }))
}
