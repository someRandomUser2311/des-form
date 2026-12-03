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
