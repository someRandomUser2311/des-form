//! "Test connection": reachability and auth, streaming, tool calling, vision.

use std::time::Instant;

use serde::Serialize;
use tokio_util::sync::CancellationToken;

use crate::{
    CallOutcome, ChatRequest, Client, Content, ImageUrl, Learned, Message, Part, ProviderError,
    Role, ToolChoice, ToolDef,
};
use kiln_core::llm::{TokenParam, WireApi};

/// A 32×32 solid red PNG.
pub const TEST_IMAGE_PNG_BASE64: &str = "iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAIAAAD8GO2jAAAAKklEQVR42mN4oKBAU8QwasGoBaMWjFowasGoBaMWjFowasGoBaMWDBULAKWUgD269a5MAAAAAElFTkSuQmCC";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum CheckKind {
    /// Reachable and the key is accepted (`/models`).
    Auth,
    Stream,
    Tools,
    Vision,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Check {
    pub kind: CheckKind,
    /// `None` = skipped (not applicable or an earlier check failed).
    pub ok: Option<bool>,
    pub ms: u32,
    pub detail: String,
}

#[derive(Debug, Clone, Default)]
pub struct TestReport {
    pub checks: Vec<Check>,
    /// Model ids from `/models`, if it worked.
    pub models: Vec<String>,
    pub learned: Learned,
    /// The model the chat checks ran against (given, or picked from `/models`).
    pub model: Option<String>,
    /// One per chat call made, for the usage log (purpose "test").
    pub calls: Vec<CallOutcome>,
    /// The API the chat checks ended on.
    pub api: Option<WireApi>,
}

impl TestReport {
    pub fn check(&self, kind: CheckKind) -> Option<&Check> {
        self.checks.iter().find(|c| c.kind == kind)
    }
    pub fn all_ok(&self) -> bool {
        self.checks.iter().all(|c| c.ok != Some(false))
    }
}

fn elapsed(t: Instant) -> u32 {
    t.elapsed().as_millis().min(u32::MAX as u128) as u32
}

/// Run the checks against `model` (a model id, or an Azure deployment). With no
/// model, one is picked from `/models`; if none can be, only the auth check runs.
/// `on_check` is called as each check finishes. `api` is the model's chosen API;
/// `None` (Auto) starts from a guess and switches when the provider asks.
pub async fn test_connection(
    client: &Client,
    model: Option<&str>,
    token_param: TokenParam,
    api: Option<WireApi>,
    cancel: &CancellationToken,
    on_check: &mut (dyn FnMut(&Check) + Send),
) -> TestReport {
    let mut report = TestReport::default();
    let mut push = |report: &mut TestReport, c: Check| {
        on_check(&c);
        report.checks.push(c);
    };

    // 1. Reachable + authenticated.
    let t = Instant::now();
    let auth = client.list_models(cancel).await;
    let auth_ok = match auth {
        Ok(models) => {
            let detail = if models.is_empty() {
                "Connected · the provider listed no models".to_string()
            } else {
                format!("Connected · {} models listed", models.len())
            };
            report.models = models;
            push(
                &mut report,
                Check {
                    kind: CheckKind::Auth,
                    ok: Some(true),
                    ms: elapsed(t),
                    detail,
                },
            );
            true
        }
        // Some servers have no /models; the stream check will tell whether the key works.
        Err(ProviderError::NotFound(_)) if model.is_some() => {
            push(
                &mut report,
                Check {
                    kind: CheckKind::Auth,
                    ok: None,
                    ms: elapsed(t),
                    detail: "No model list at /models; checking the key with a chat call".into(),
                },
            );
            true
        }
        Err(e) => {
            push(
                &mut report,
                Check {
                    kind: CheckKind::Auth,
                    ok: Some(false),
                    ms: elapsed(t),
                    detail: e.to_string(),
                },
            );
            false
        }
    };
    let (model, token_param) = match model {
        Some(m) => (Some(m.to_string()), token_param),
        None => {
            let picked = crate::known::pick_test_model(&report.models);
            let tp = picked
                .as_deref()
                .and_then(crate::known::lookup)
                .map(|k| k.token_param)
                .unwrap_or(token_param);
            (picked, tp)
        }
    };
    let Some(model) = model.filter(|_| auth_ok && !cancel.is_cancelled()) else {
        return report;
    };
    report.model = Some(model.clone());
    let model = model.as_str();

    let base = ChatRequest {
        model: model.to_string(),
        token_param,
        stream_usage: true,
        api: api.unwrap_or_else(|| WireApi::guess(model)),
        api_fallback: api.is_none(),
        ..Default::default()
    };
    let label = |a: WireApi| match a {
        WireApi::ChatCompletions => "Chat Completions",
        WireApi::Responses => "Responses API",
    };
    let mut noop = |_| {};

    // 2. Streaming.
    let t = Instant::now();
    let out = client
        .chat(
            &ChatRequest {
                messages: vec![Message::user("Reply with the single word: ready")],
                ..base.clone()
            },
            cancel,
            &mut noop,
        )
        .await;
    let stream_ok = out.error.is_none()
        && (!out.completion.text.trim().is_empty() || !out.completion.reasoning.is_empty());
    let detail = match &out.error {
        Some(e) => e.to_string(),
        None if !stream_ok => "Streamed, but the model returned no text".into(),
        None => {
            let ttft = out
                .record
                .ttft_ms
                .map(|t| format!("first token {t} ms"))
                .unwrap_or_default();
            let usage = if out.record.estimated {
                "usage not reported (Kiln will estimate tokens)"
            } else {
                "usage reported"
            };
            let via = label(out.record.learned.api.unwrap_or(base.api));
            format!("Streaming works · {via} · {ttft} · {usage}")
        }
    };
    report.learned = merge(report.learned, out.record.learned);
    report.api = Some(report.learned.api.unwrap_or(base.api));
    report.calls.push(out);
    push(
        &mut report,
        Check {
            kind: CheckKind::Stream,
            ok: Some(stream_ok),
            ms: elapsed(t),
            detail,
        },
    );
    if !stream_ok || cancel.is_cancelled() {
        return report;
    }
    let base = ChatRequest {
        stream_usage: report.learned.stream_usage != Some(false),
        token_param: report.learned.token_param.unwrap_or(token_param),
        api: report.learned.api.unwrap_or(base.api),
        ..base
    };

    // 3. Tool calling (forced).
    let t = Instant::now();
    let tool = ToolDef::function(
        "report_status",
        "Report the connection status.",
        serde_json::json!({
            "type": "object",
            "properties": { "status": { "type": "string", "enum": ["ok"] } },
            "required": ["status"]
        }),
    );
    let out = client
        .chat(
            &ChatRequest {
                messages: vec![Message::user("Call report_status with status \"ok\".")],
                tools: vec![tool],
                tool_choice: Some(ToolChoice::Function("report_status".into())),
                ..base.clone()
            },
            cancel,
            &mut noop,
        )
        .await;
    let call = out
        .completion
        .tool_calls
        .iter()
        .find(|c| c.function.name == "report_status");
    let (ok, detail) = match (&out.error, call) {
        (Some(e), _) => (false, format!("Tool calls rejected: {e}")),
        (None, Some(c))
            if serde_json::from_str::<serde_json::Value>(&c.function.arguments).is_ok() =>
        {
            let switched = out.record.learned.api == Some(WireApi::Responses)
                && base.api == WireApi::ChatCompletions;
            let detail = if switched {
                "Tool calling works · switched to the Responses API (Chat Completions refused tools for this model)".to_string()
            } else {
                format!(
                    "Tool calling works · {}",
                    label(out.record.learned.api.unwrap_or(base.api))
                )
            };
            (true, detail)
        }
        (None, Some(_)) => (
            false,
            "The model called the tool with invalid JSON arguments".into(),
        ),
        (None, None) => (
            false,
            "The model answered in text instead of calling the tool".into(),
        ),
    };
    report.learned = merge(report.learned, out.record.learned);
    report.api = Some(report.learned.api.unwrap_or(base.api));
    report.calls.push(out);
    push(
        &mut report,
        Check {
            kind: CheckKind::Tools,
            ok: Some(ok),
            ms: elapsed(t),
            detail,
        },
    );
    if cancel.is_cancelled() {
        return report;
    }
    let base = ChatRequest {
        api: report.learned.api.unwrap_or(base.api),
        ..base
    };

    // 4. Vision.
    let t = Instant::now();
    let out = client
        .chat(
            &ChatRequest {
                messages: vec![Message {
                    role: Role::User,
                    content: Some(Content::Parts(vec![
                        Part::Text {
                            text: "What colour fills this image? Answer with one word.".into(),
                        },
                        Part::ImageUrl {
                            image_url: ImageUrl {
                                url: format!("data:image/png;base64,{TEST_IMAGE_PNG_BASE64}"),
                                detail: Some("low".into()),
                            },
                        },
                    ])),
                    tool_calls: vec![],
                    tool_call_id: None,
                    reasoning_items: vec![],
                }],
                ..base.clone()
            },
            cancel,
            &mut noop,
        )
        .await;
    let answer = out.completion.text.trim().to_string();
    let (ok, detail) = match &out.error {
        Some(e) => (false, format!("Images rejected: {e}")),
        None if answer.to_ascii_lowercase().contains("red") => (true, "Vision works".to_string()),
        None => {
            let short: String = answer.chars().take(60).collect();
            (
                false,
                format!("The model didn't see the image (it answered “{short}”)"),
            )
        }
    };
    report.learned = merge(report.learned, out.record.learned);
    report.api = Some(report.learned.api.unwrap_or(base.api));
    report.calls.push(out);
    push(
        &mut report,
        Check {
            kind: CheckKind::Vision,
            ok: Some(ok),
            ms: elapsed(t),
            detail,
        },
    );
    report
}

fn merge(a: Learned, b: Learned) -> Learned {
    Learned {
        stream_usage: b.stream_usage.or(a.stream_usage),
        token_param: b.token_param.or(a.token_param),
        api: b.api.or(a.api),
    }
}
