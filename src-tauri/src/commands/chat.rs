//! Scratch chat (M2): one streamed call to a chosen model, cancellable.

use kiln_core::KilnError;
use kiln_providers::{ChatRequest, Client, Completion, Message, ProviderError, StreamEvent};
use kiln_store::{Detected, UsageRow};
use serde::Serialize;
use specta::Type;
use tauri::State;
use tauri::ipc::Channel;

use super::providers::provider_config;
use super::usage::{CallContext, log_call};
use crate::state::{AppState, db_err};

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ChatResult {
    pub completion: Completion,
    pub error: Option<ProviderError>,
    pub usage: UsageRow,
}

/// Stream a reply from `model_id`. Events arrive on `on_event`; cancel with
/// `chat_cancel(request_id)`.
#[tauri::command]
#[specta::specta]
pub async fn chat_send(
    state: State<'_, AppState>,
    request_id: String,
    model_id: String,
    messages: Vec<Message>,
    on_event: Channel<StreamEvent>,
) -> Result<ChatResult, KilnError> {
    if messages.is_empty() || messages.len() > 1000 {
        return Err(KilnError::Invalid(
            "send between 1 and 1000 messages".into(),
        ));
    }
    let (model, provider) = {
        let store = state.store();
        let model = store.model(&model_id).map_err(db_err)?;
        let provider = store.provider(&model.provider_id).map_err(db_err)?;
        (model, provider)
    };
    let client = Client::new(provider_config(&state, &provider)?)
        .map_err(|e| KilnError::Invalid(e.to_string()))?;
    let req = ChatRequest {
        model: model.name.clone(),
        messages,
        max_output: model.max_output,
        token_param: model.token_param,
        stream_usage: model.stream_usage != Some(false),
        api: model.api(),
        api_fallback: model.api_override.is_none(),
        ..Default::default()
    };
    let cancel = state.begin(&request_id);
    let out = client
        .chat(&req, &cancel, &mut |e| {
            let _ = on_event.send(e);
        })
        .await;
    state.end(&request_id);

    let learned = out.record.learned;
    if learned.stream_usage.is_some() || learned.token_param.is_some() {
        state
            .store()
            .record_detected(
                &model.id,
                Detected {
                    stream_usage: learned.stream_usage,
                    token_param: learned.token_param,
                    ..Default::default()
                },
            )
            .map_err(db_err)?;
    }
    let usage = log_call(
        &state,
        &provider,
        Some(&model),
        &model.name,
        "chat",
        &out,
        Some(CallContext {
            chat_id: Some("scratch".into()),
            ..Default::default()
        }),
    )?;
    Ok(ChatResult {
        completion: out.completion,
        error: out.error,
        usage,
    })
}

/// Cancel a running chat call or connection test. Returns whether one was running.
#[tauri::command]
#[specta::specta]
pub fn chat_cancel(state: State<'_, AppState>, request_id: String) -> bool {
    state.cancel(&request_id)
}
