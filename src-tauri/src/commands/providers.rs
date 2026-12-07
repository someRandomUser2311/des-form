//! Providers and models: CRUD, connection test, model discovery.

use kiln_core::KilnError;
use kiln_core::llm::{ProviderKind, TokenParam};
use kiln_providers::{Check, CheckKind, Client, ProviderConfig, Secret, known};
use kiln_store::secrets::{api_key_account, header_account, key_hint};
use kiln_store::{Detected, HeaderRow, ModelPatch, ModelRow, ModelSource, ProviderRow, TestResult};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::State;
use tauri::ipc::Channel;

use super::usage::log_call;
use crate::state::{AppState, db_err};

#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HeaderInput {
    pub name: String,
    pub secret: bool,
    /// For a secret header, `None` keeps the stored value.
    pub value: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInput {
    /// `None` creates a provider.
    pub id: Option<String>,
    pub kind: ProviderKind,
    pub name: String,
    pub base_url: String,
    pub azure_api_version: Option<String>,
    pub azure_v1_route: bool,
    pub headers: Vec<HeaderInput>,
    pub allow_private_network: bool,
    /// `None` keeps the stored key; an empty string removes it.
    pub api_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TestOutcome {
    pub ok: bool,
    /// The model the chat checks ran against, if any.
    pub model: Option<ModelRow>,
    pub checks: Vec<Check>,
    pub provider: ProviderRow,
    pub models: Vec<ModelRow>,
}

/// Build the client config for a stored provider, reading its secrets.
pub fn provider_config(state: &AppState, row: &ProviderRow) -> Result<ProviderConfig, KilnError> {
    let api_key = state
        .secrets
        .get(&api_key_account(&row.id))
        .map_err(db_err)?
        .map(Secret::new);
    let mut headers = Vec::new();
    for h in &row.headers {
        let value = if h.secret {
            state
                .secrets
                .get(&header_account(&row.id, &h.name))
                .map_err(db_err)?
        } else {
            h.value.clone()
        };
        if let Some(v) = value {
            headers.push((h.name.clone(), Secret::new(v)));
        }
    }
    Ok(ProviderConfig {
        name: row.name.clone(),
        kind: row.kind,
        base_url: row.base_url.clone(),
        api_key,
        azure_api_version: row.azure_api_version.clone(),
        azure_v1_route: row.azure_v1_route,
        headers,
        allow_private_network: row.allow_private_network,
    })
}

fn invalid(e: kiln_providers::ProviderError) -> KilnError {
    KilnError::Invalid(e.to_string())
}

#[tauri::command]
#[specta::specta]
pub fn list_providers(state: State<'_, AppState>) -> Result<Vec<ProviderRow>, KilnError> {
    state.store().list_providers().map_err(db_err)
}

#[tauri::command]
#[specta::specta]
pub fn save_provider(
    state: State<'_, AppState>,
    input: ProviderInput,
) -> Result<ProviderRow, KilnError> {
    let name = input.name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(KilnError::Invalid(
            "give the provider a name (up to 80 characters)".into(),
        ));
    }
    let mut seen = std::collections::HashSet::new();
    for h in &input.headers {
        let n = h.name.trim().to_ascii_lowercase();
        if n.is_empty() || !seen.insert(n.clone()) {
            return Err(KilnError::Invalid(format!(
                "header \"{}\" is empty or repeated",
                h.name
            )));
        }
    }
    let existing = match &input.id {
        Some(id) => Some(state.store().provider(id).map_err(db_err)?),
        None => None,
    };
    let id = existing
        .as_ref()
        .map(|p| p.id.clone())
        .unwrap_or_else(kiln_store::new_id);

    // Validate URL and header syntax before storing anything.
    let check = ProviderConfig {
        name: name.into(),
        kind: input.kind,
        base_url: input.base_url.trim().into(),
        api_key: input
            .api_key
            .clone()
            .filter(|k| !k.trim().is_empty())
            .map(Secret::new),
        azure_api_version: input.azure_api_version.clone(),
        azure_v1_route: input.azure_v1_route,
        headers: input
            .headers
            .iter()
            .map(|h| {
                (
                    h.name.trim().to_string(),
                    Secret::new(h.value.clone().unwrap_or_else(|| "x".into())),
                )
            })
            .collect(),
        allow_private_network: input.allow_private_network,
    };
    Client::new(check).map_err(invalid)?;

    // Secrets first: the database only ever records that they exist.
    let mut hint = existing.as_ref().and_then(|p| p.key_hint.clone());
    match input.api_key.as_deref().map(str::trim) {
        Some("") => {
            state
                .secrets
                .delete(&api_key_account(&id))
                .map_err(db_err)?;
            hint = None;
        }
        Some(key) => {
            state
                .secrets
                .set(&api_key_account(&id), key)
                .map_err(db_err)?;
            hint = key_hint(key).or(Some("set".into()));
        }
        None => {}
    }
    let mut headers = Vec::new();
    for h in &input.headers {
        let hname = h.name.trim().to_string();
        if h.secret {
            if let Some(v) = &h.value {
                state
                    .secrets
                    .set(&header_account(&id, &hname), v)
                    .map_err(db_err)?;
            }
        } else {
            state
                .secrets
                .delete(&header_account(&id, &hname))
                .map_err(db_err)?;
        }
        headers.push(HeaderRow {
            name: hname,
            secret: h.secret,
            value: if h.secret { None } else { h.value.clone() },
        });
    }
    if let Some(old) = &existing {
        for h in old.headers.iter().filter(|h| h.secret) {
            if !headers
                .iter()
                .any(|n| n.secret && n.name.eq_ignore_ascii_case(&h.name))
            {
                state
                    .secrets
                    .delete(&header_account(&id, &h.name))
                    .map_err(db_err)?;
            }
        }
    }

    let row = ProviderRow {
        id: id.clone(),
        kind: input.kind,
        name: name.into(),
        base_url: input.base_url.trim().trim_end_matches('/').into(),
        azure_api_version: input
            .azure_api_version
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty()),
        azure_v1_route: input.azure_v1_route,
        headers,
        allow_private_network: input.allow_private_network,
        key_hint: hint,
        last_test: None,
        created_at: 0,
        updated_at: 0,
    };
    let saved = state.store().save_provider(&row).map_err(db_err)?;
    tracing::info!(provider = %saved.id, kind = saved.kind.as_str(), "provider saved");
    Ok(saved)
}

#[tauri::command]
#[specta::specta]
pub fn delete_provider(state: State<'_, AppState>, id: String) -> Result<(), KilnError> {
    let row = state.store().provider(&id).map_err(db_err)?;
    state
        .secrets
        .delete(&api_key_account(&id))
        .map_err(db_err)?;
    for h in row.headers.iter().filter(|h| h.secret) {
        state
            .secrets
            .delete(&header_account(&id, &h.name))
            .map_err(db_err)?;
    }
    state.store().delete_provider(&id).map_err(db_err)?;
    tracing::info!(provider = %id, "provider deleted");
    Ok(())
}

/// Azure deployments are named by the user; everything else lists its models.
fn source_for(row: &ProviderRow) -> ModelSource {
    if row.kind == ProviderKind::Azure && !row.azure_v1_route {
        ModelSource::Deployment
    } else {
        ModelSource::Manual
    }
}

fn store_discovered(state: &AppState, row: &ProviderRow, ids: &[String]) -> Result<(), KilnError> {
    // Azure's /models lists base models, not the deployments you can call.
    if row.kind == ProviderKind::Azure && !row.azure_v1_route {
        return Ok(());
    }
    let store = state.store();
    for id in ids {
        let ctx = known::lookup(id).map(|k| k.context_window);
        store
            .add_model(&row.id, id, ModelSource::Discovered, ctx)
            .map_err(db_err)?;
    }
    Ok(())
}

fn add_with_defaults(
    state: &AppState,
    row: &ProviderRow,
    name: &str,
) -> Result<ModelRow, KilnError> {
    let known = known::lookup(name);
    let store = state.store();
    let m = store
        .add_model(
            &row.id,
            name,
            source_for(row),
            known.map(|k| k.context_window),
        )
        .map_err(db_err)?;
    if let Some(k) =
        known.filter(|k| k.token_param != TokenParam::MaxTokens && m.last_tested_at.is_none())
    {
        store
            .record_detected(
                &m.id,
                Detected {
                    token_param: Some(k.token_param),
                    ..Default::default()
                },
            )
            .map_err(db_err)?;
        return store.model(&m.id).map_err(db_err);
    }
    Ok(m)
}

/// Run the 4 checks. Progress streams over `on_check`; cancel with
/// `chat_cancel("test:<providerId>")`.
#[tauri::command]
#[specta::specta]
pub async fn test_provider(
    state: State<'_, AppState>,
    id: String,
    model: Option<String>,
    on_check: Channel<Check>,
) -> Result<TestOutcome, KilnError> {
    let row = state.store().provider(&id).map_err(db_err)?;
    let client = Client::new(provider_config(&state, &row)?).map_err(invalid)?;
    let model = model
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty());
    let existing = match &model {
        Some(m) => state.store().find_model(&id, m).map_err(db_err)?,
        None => None,
    };
    let token_param = match (&model, &existing) {
        (_, Some(e)) => e.token_param,
        (Some(m), None) => known::lookup(m).map(|k| k.token_param).unwrap_or_default(),
        (None, None) => TokenParam::default(),
    };
    // The user's API choice holds; on Auto, use what worked before, else guess and switch if asked.
    let api = existing.as_ref().and_then(|e| e.api_override);

    let key = format!("test:{id}");
    let cancel = state.begin(&key);
    let started = std::time::Instant::now();
    let report = kiln_providers::test_connection(
        &client,
        model.as_deref(),
        token_param,
        api,
        &cancel,
        &mut |c| {
            let _ = on_check.send(c.clone());
        },
    )
    .await;
    state.end(&key);

    let ok = report.all_ok() && !cancel.is_cancelled() && report.model.is_some();
    let error = if cancel.is_cancelled() {
        Some("Cancelled".to_string())
    } else if let Some(c) = report.checks.iter().find(|c| c.ok == Some(false)) {
        Some(c.detail.clone())
    } else if report.model.is_none() {
        Some("No chat model to test with. Add a model name and test again.".to_string())
    } else {
        None
    };
    let result = TestResult {
        at: kiln_store::now_ms(),
        ok,
        ms: Some(started.elapsed().as_millis().min(u32::MAX as u128) as u32),
        error,
    };
    state
        .store()
        .set_provider_test(&id, &result)
        .map_err(db_err)?;
    store_discovered(&state, &row, &report.models)?;

    let mut tested = None;
    if let Some(name) = &report.model {
        let m = add_with_defaults(&state, &row, name)?;
        let ran = |k: CheckKind| report.check(k).and_then(|c| c.ok);
        state
            .store()
            .record_detected(
                &m.id,
                Detected {
                    tools: ran(CheckKind::Tools),
                    vision: ran(CheckKind::Vision),
                    stream_usage: report.learned.stream_usage,
                    token_param: report.learned.token_param,
                    api: report.api.filter(|_| m.api_override.is_none()),
                },
            )
            .map_err(db_err)?;
        for call in &report.calls {
            log_call(&state, &row, Some(&m), &m.name, "test", call, None)?;
        }
        tested = Some(state.store().model(&m.id).map_err(db_err)?);
    }
    tracing::info!(provider = %id, ok, checks = report.checks.len(), "connection test");
    let store = state.store();
    Ok(TestOutcome {
        ok,
        model: tested,
        checks: report.checks,
        provider: store.provider(&id).map_err(db_err)?,
        models: store.list_models(Some(&id)).map_err(db_err)?,
    })
}

/// Fetch `/models` and add any new ones.
#[tauri::command]
#[specta::specta]
pub async fn refresh_models(
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<Vec<ModelRow>, KilnError> {
    let row = state.store().provider(&provider_id).map_err(db_err)?;
    let client = Client::new(provider_config(&state, &row)?).map_err(invalid)?;
    let key = format!("models:{provider_id}");
    let cancel = state.begin(&key);
    let ids = client.list_models(&cancel).await;
    state.end(&key);
    let ids = ids.map_err(|e| KilnError::Invalid(e.to_string()))?;
    store_discovered(&state, &row, &ids)?;
    state
        .store()
        .list_models(Some(&provider_id))
        .map_err(db_err)
}

#[tauri::command]
#[specta::specta]
pub fn list_models(
    state: State<'_, AppState>,
    provider_id: Option<String>,
) -> Result<Vec<ModelRow>, KilnError> {
    state
        .store()
        .list_models(provider_id.as_deref())
        .map_err(db_err)
}

/// Add a model by hand (or an Azure deployment name).
#[tauri::command]
#[specta::specta]
pub fn add_model(
    state: State<'_, AppState>,
    provider_id: String,
    name: String,
) -> Result<ModelRow, KilnError> {
    let name = name.trim();
    if name.is_empty() || name.len() > 200 || name.chars().any(char::is_control) {
        return Err(KilnError::Invalid(
            "enter a model or deployment name".into(),
        ));
    }
    let row = state.store().provider(&provider_id).map_err(db_err)?;
    add_with_defaults(&state, &row, name)
}

#[tauri::command]
#[specta::specta]
pub fn update_model(
    state: State<'_, AppState>,
    id: String,
    patch: ModelPatch,
) -> Result<ModelRow, KilnError> {
    let positive = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v >= 0.0);
    if !(positive(patch.price_in) && positive(patch.price_out) && positive(patch.price_cached)) {
        return Err(KilnError::Invalid("prices must be zero or more".into()));
    }
    state.store().update_model(&id, &patch).map_err(db_err)
}

#[tauri::command]
#[specta::specta]
pub fn delete_model(state: State<'_, AppState>, id: String) -> Result<(), KilnError> {
    let store = state.store();
    if store
        .setting::<String>(super::settings::DEFAULT_MODEL)
        .map_err(db_err)?
        .as_deref()
        == Some(id.as_str())
    {
        store
            .set_setting(super::settings::DEFAULT_MODEL, &Option::<String>::None)
            .map_err(db_err)?;
    }
    store.delete_model(&id).map_err(db_err)
}
