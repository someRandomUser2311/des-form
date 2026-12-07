//! A fake Chat Completions server. Behaviour depends on the model name:
//!
//! | model | behaviour |
//! |---|---|
//! | `mock-gpt` | streams text, calls tools, sees images |
//! | `mock-notools` | 400 when `tools` is sent |
//! | `mock-novision` | ignores images (answers without seeing them) |
//! | `mock-slow` | 120 ms per word, 60 words (for cancel tests) |
//! | `mock-429` | every other request gets 429 with `Retry-After: 1` |
//! | `mock-nousage` | rejects `stream_options` and never reports usage |
//! | `mock-reasoning` | rejects `max_tokens`, streams reasoning before text |
//! | `mock-midstream-error` | sends a few words, then an error chunk |
//! | `mock-agent` | a scripted design agent, see [`agent`] |
//! | `mock-agent-*` | the same agent under another name (e.g. `mock-agent-mini` as the Editor, `mock-agent-vision` as Vision) |
//! | `*luna*` (`mock-luna`, `mock-agent-luna`) | a reasoning model: Chat Completions refuses tools (use /responses); on /responses it reasons, and a tool result without the earlier reasoning item is refused |
//!
//! `/responses` (OpenAI, Azure v1 and Azure deployments routes) serves every
//! model with the same behaviour, as Responses API events.
//! Put `[slow]` in the last user message to slow any model down.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use bytes::Bytes;
use futures_util::StreamExt;
use serde_json::{Value, json};

pub mod agent;

pub const OPENAI_KEY: &str = "sk-mock";
pub const AZURE_KEY: &str = "azure-mock";
pub const MODELS: &[&str] = &[
    "mock-gpt",
    "mock-notools",
    "mock-novision",
    "mock-slow",
    "mock-429",
    "mock-nousage",
    "mock-reasoning",
    "mock-midstream-error",
    "mock-agent",
    "mock-agent-mini",
    "mock-agent-vision",
    "mock-luna",
    "mock-agent-luna",
];

#[derive(Debug, Clone)]
pub struct Recorded {
    pub path: String,
    pub body: Value,
}

#[derive(Default)]
pub struct MockState {
    calls_429: AtomicU32,
    requests: Mutex<Vec<Recorded>>,
}

impl MockState {
    /// Chat request bodies received so far.
    pub fn requests(&self) -> Vec<Recorded> {
        self.requests.lock().unwrap().clone()
    }
}

pub struct MockServer {
    pub addr: SocketAddr,
    pub state: Arc<MockState>,
}

impl MockServer {
    /// Start on 127.0.0.1 (`port` 0 picks a free port).
    pub async fn start(port: u16) -> std::io::Result<Self> {
        let state = Arc::new(MockState::default());
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
        let addr = listener.local_addr()?;
        let app = router(state.clone());
        tokio::spawn(async move {
            axum::serve(listener, app).await.ok();
        });
        Ok(Self { addr, state })
    }

    pub fn openai_base(&self) -> String {
        format!("http://{}/v1", self.addr)
    }
    pub fn azure_endpoint(&self) -> String {
        format!("http://{}", self.addr)
    }
}

pub fn router(state: Arc<MockState>) -> Router {
    Router::new()
        .route("/v1/models", get(openai_models))
        .route("/v1/chat/completions", post(openai_chat))
        .route("/openai/models", get(azure_models))
        .route("/openai/v1/models", get(azure_v1_models))
        .route(
            "/openai/deployments/{dep}/chat/completions",
            post(azure_chat),
        )
        .route("/openai/v1/chat/completions", post(azure_v1_chat))
        .route("/v1/responses", post(openai_responses))
        .route("/openai/v1/responses", post(azure_v1_responses))
        .route("/openai/responses", post(azure_responses))
        .with_state(state)
}

#[derive(Clone, Copy, PartialEq)]
enum Flavor {
    OpenAi,
    Azure,
}

fn error(status: StatusCode, message: &str, code: &str) -> Response {
    (status, axum::Json(json!({ "error": { "message": message, "type": "invalid_request_error", "code": code } })))
        .into_response()
}

fn bearer_ok(h: &HeaderMap) -> bool {
    h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok())
        == Some(&format!("Bearer {OPENAI_KEY}"))
}

fn azure_ok(h: &HeaderMap) -> bool {
    h.get("api-key").and_then(|v| v.to_str().ok()) == Some(AZURE_KEY)
}

fn unauthorized() -> Response {
    error(
        StatusCode::UNAUTHORIZED,
        "Incorrect API key provided.",
        "invalid_api_key",
    )
}

fn model_list() -> Value {
    json!({ "object": "list", "data": MODELS.iter().map(|m| json!({ "id": m, "object": "model", "owned_by": "mockllm" })).collect::<Vec<_>>() })
}

async fn openai_models(h: HeaderMap) -> Response {
    if !bearer_ok(&h) {
        return unauthorized();
    }
    axum::Json(model_list()).into_response()
}

async fn azure_models(
    h: HeaderMap,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> Response {
    if !azure_ok(&h) {
        return error(
            StatusCode::UNAUTHORIZED,
            "Access denied due to invalid subscription key.",
            "401",
        );
    }
    if !q.contains_key("api-version") {
        return error(StatusCode::NOT_FOUND, "Resource not found", "404");
    }
    axum::Json(model_list()).into_response()
}

async fn azure_v1_models(h: HeaderMap) -> Response {
    if !azure_ok(&h) {
        return error(
            StatusCode::UNAUTHORIZED,
            "Access denied due to invalid subscription key.",
            "401",
        );
    }
    axum::Json(model_list()).into_response()
}

async fn openai_chat(State(s): State<Arc<MockState>>, h: HeaderMap, body: Bytes) -> Response {
    if !bearer_ok(&h) {
        return unauthorized();
    }
    let Ok(body) = serde_json::from_slice::<Value>(&body) else {
        return error(StatusCode::BAD_REQUEST, "Invalid JSON body", "invalid_json");
    };
    let model = body["model"].as_str().unwrap_or_default().to_string();
    respond(&s, "/v1/chat/completions", &model, body, Flavor::OpenAi)
}

async fn azure_chat(
    State(s): State<Arc<MockState>>,
    h: HeaderMap,
    Path(dep): Path<String>,
    Query(q): Query<std::collections::HashMap<String, String>>,
    body: Bytes,
) -> Response {
    if !azure_ok(&h) {
        return error(
            StatusCode::UNAUTHORIZED,
            "Access denied due to invalid subscription key.",
            "401",
        );
    }
    if !q.contains_key("api-version") {
        return error(StatusCode::NOT_FOUND, "Resource not found", "404");
    }
    let Ok(body) = serde_json::from_slice::<Value>(&body) else {
        return error(StatusCode::BAD_REQUEST, "Invalid JSON body", "invalid_json");
    };
    if !MODELS.contains(&dep.as_str()) {
        return error(
            StatusCode::NOT_FOUND,
            "The API deployment for this resource does not exist.",
            "DeploymentNotFound",
        );
    }
    respond(
        &s,
        "/openai/deployments/chat/completions",
        &dep,
        body,
        Flavor::Azure,
    )
}

async fn azure_v1_chat(State(s): State<Arc<MockState>>, h: HeaderMap, body: Bytes) -> Response {
    if !azure_ok(&h) {
        return error(
            StatusCode::UNAUTHORIZED,
            "Access denied due to invalid subscription key.",
            "401",
        );
    }
    let Ok(body) = serde_json::from_slice::<Value>(&body) else {
        return error(StatusCode::BAD_REQUEST, "Invalid JSON body", "invalid_json");
    };
    let model = body["model"].as_str().unwrap_or_default().to_string();
    respond(
        &s,
        "/openai/v1/chat/completions",
        &model,
        body,
        Flavor::Azure,
    )
}

/// Text of the last user message, and whether it has an image.
fn last_user(body: &Value) -> (String, bool) {
    let msgs = body["messages"].as_array().cloned().unwrap_or_default();
    let Some(m) = msgs.iter().rev().find(|m| m["role"] == "user") else {
        return (String::new(), false);
    };
    match &m["content"] {
        Value::String(s) => (s.clone(), false),
        Value::Array(parts) => {
            let text = parts
                .iter()
                .filter_map(|p| p["text"].as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let image = parts.iter().any(|p| p["type"] == "image_url");
            (text, image)
        }
        _ => (String::new(), false),
    }
}

enum Reply {
    Text {
        reasoning: Vec<String>,
        words: Vec<String>,
    },
    /// Tool calls: (name, JSON arguments).
    Calls(Vec<(String, String)>),
}

/// What the mock answers, and whether to stream slowly.
fn reply_for(model: &str, body: &Value, tools: &[Value]) -> (Reply, bool) {
    let (text, image) = last_user(body);
    let slow = model == "mock-slow" || text.contains("[slow]");
    let forced = match &body["tool_choice"] {
        Value::Object(o) => o
            .get("function")
            .and_then(|f| f["name"].as_str())
            .map(str::to_string),
        Value::String(s) if s == "required" => tools
            .first()
            .and_then(|t| t["function"]["name"].as_str())
            .map(str::to_string),
        _ => None,
    };
    let reply = if let Some(name) = forced.filter(|_| !tools.is_empty()) {
        Reply::Calls(vec![(name, "{\"status\":\"ok\"}".into())])
    } else if model.starts_with("mock-agent") {
        match agent::script(body, &text) {
            agent::Script::Calls(c) => Reply::Calls(c),
            agent::Script::Text(t) => Reply::Text {
                reasoning: vec![],
                words: t.split_inclusive(' ').map(str::to_string).collect(),
            },
        }
    } else {
        let answer = if image {
            if model == "mock-novision" {
                "I don't see an image.".to_string()
            } else {
                "Red.".to_string()
            }
        } else if text.to_ascii_lowercase().contains("ready") {
            "ready".to_string()
        } else if slow {
            (1..=60)
                .map(|i| format!("word{i}"))
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            let said: String = text.chars().take(80).collect();
            format!("Hello from {model}. You said: {said}")
        };
        let words: Vec<String> = answer
            .split(' ')
            .enumerate()
            .map(|(i, w)| {
                if i == 0 {
                    w.to_string()
                } else {
                    format!(" {w}")
                }
            })
            .collect();
        let reasoning = if model == "mock-reasoning" {
            vec!["Thinking".into(), " about".into(), " it.".into()]
        } else {
            vec![]
        };
        Reply::Text { reasoning, words }
    };

    (reply, slow)
}

fn respond(s: &MockState, path: &str, model: &str, body: Value, flavor: Flavor) -> Response {
    s.requests.lock().unwrap().push(Recorded {
        path: path.into(),
        body: body.clone(),
    });
    if !MODELS.contains(&model) {
        return error(
            StatusCode::NOT_FOUND,
            &format!("The model `{model}` does not exist"),
            "model_not_found",
        );
    }
    let tools = body["tools"].as_array().cloned().unwrap_or_default();
    if model == "mock-notools" && !tools.is_empty() {
        return error(
            StatusCode::BAD_REQUEST,
            "tools is not supported in this model",
            "invalid_request_error",
        );
    }
    if model.contains("luna") && !tools.is_empty() {
        return error(
            StatusCode::BAD_REQUEST,
            &format!(
                "Function tools with reasoning_effort are not supported for {model} in /v1/chat/completions. To use function tools, use /v1/responses or set reasoning_effort to 'none'."
            ),
            "invalid_request_error",
        );
    }
    if model == "mock-nousage" && body.get("stream_options").is_some() {
        return error(
            StatusCode::BAD_REQUEST,
            "Unrecognized request argument supplied: stream_options",
            "invalid_request_error",
        );
    }
    if model == "mock-reasoning" && body.get("max_tokens").is_some() {
        return error(
            StatusCode::BAD_REQUEST,
            "Unsupported parameter: 'max_tokens' is not supported with this model. Use 'max_completion_tokens' instead.",
            "unsupported_parameter",
        );
    }
    if model == "mock-429" && s.calls_429.fetch_add(1, Ordering::SeqCst).is_multiple_of(2) {
        let mut r = error(
            StatusCode::TOO_MANY_REQUESTS,
            "Rate limit reached for requests",
            "rate_limit_exceeded",
        );
        r.headers_mut()
            .insert(header::RETRY_AFTER, "1".parse().unwrap());
        return r;
    }

    let (reply, slow) = reply_for(model, &body, &tools);
    let prompt_tokens = (serde_json::to_string(&body["messages"])
        .map(|s| s.len())
        .unwrap_or(0) as u32)
        .div_ceil(4);
    let (completion_tokens, reasoning_tokens) = match &reply {
        Reply::Text { reasoning, words } => (
            words.len() as u32 + reasoning.len() as u32,
            reasoning.len() as u32,
        ),
        Reply::Calls(c) => (c.iter().map(|(_, a)| a.len() as u32 / 4 + 10).sum(), 0),
    };
    let usage = json!({
        "prompt_tokens": prompt_tokens,
        "completion_tokens": completion_tokens,
        "total_tokens": prompt_tokens + completion_tokens,
        "prompt_tokens_details": { "cached_tokens": 0 },
        "completion_tokens_details": { "reasoning_tokens": reasoning_tokens }
    });
    let send_usage = model != "mock-nousage" && body["stream_options"]["include_usage"] == true;

    if body["stream"] != true {
        let message = match &reply {
            Reply::Text { words, .. } => json!({ "role": "assistant", "content": words.concat() }),
            Reply::Calls(c) => {
                json!({ "role": "assistant", "content": null, "tool_calls": c.iter().enumerate().map(|(i, (name, args))|
                json!({ "id": format!("call_mock_{}", i + 1), "type": "function", "function": { "name": name, "arguments": args } })
            ).collect::<Vec<_>>() })
            }
        };
        let finish = if matches!(reply, Reply::Calls(_)) {
            "tool_calls"
        } else {
            "stop"
        };
        return axum::Json(json!({
            "id": "chatcmpl-mock", "object": "chat.completion", "created": 0, "model": model,
            "choices": [{ "index": 0, "message": message, "finish_reason": finish }],
            "usage": usage
        }))
        .into_response();
    }

    let delay = Duration::from_millis(if slow { 120 } else { 10 });
    let chunk = |delta: Value, finish: Value| {
        json!({ "id": "chatcmpl-mock", "object": "chat.completion.chunk", "created": 0, "model": model,
                "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }] })
    };
    let mut events: Vec<(Duration, String)> = Vec::new();
    let mut push = |d: Duration, v: Value| events.push((d, format!("data: {v}\n\n")));
    if flavor == Flavor::Azure {
        push(
            Duration::ZERO,
            json!({ "choices": [], "prompt_filter_results": [{ "prompt_index": 0, "content_filter_results": {} }] }),
        );
    }
    push(
        Duration::ZERO,
        chunk(json!({ "role": "assistant", "content": "" }), Value::Null),
    );
    let finish = match &reply {
        Reply::Text { reasoning, words } => {
            for r in reasoning {
                push(delay, chunk(json!({ "reasoning_content": r }), Value::Null));
            }
            for (i, w) in words.iter().enumerate() {
                if model == "mock-midstream-error" && i == 3 {
                    push(
                        delay,
                        json!({ "error": { "message": "The server had an error while processing your request.", "code": "server_error" } }),
                    );
                    break;
                }
                push(delay, chunk(json!({ "content": w }), Value::Null));
            }
            "stop"
        }
        Reply::Calls(calls) => {
            // Arguments arrive in pieces, like a real model.
            let size = if model.starts_with("mock-agent") {
                64
            } else {
                10
            };
            for (i, (name, args)) in calls.iter().enumerate() {
                push(
                    delay,
                    chunk(
                        json!({ "tool_calls": [{ "index": i, "id": format!("call_mock_{}", i + 1), "type": "function", "function": { "name": name, "arguments": "" } }] }),
                        Value::Null,
                    ),
                );
                for piece in agent::chunks(args, size) {
                    push(
                        delay,
                        chunk(
                            json!({ "tool_calls": [{ "index": i, "function": { "arguments": piece } }] }),
                            Value::Null,
                        ),
                    );
                }
            }
            "tool_calls"
        }
    };
    if model != "mock-midstream-error" {
        push(Duration::ZERO, chunk(json!({}), json!(finish)));
        if send_usage {
            push(
                Duration::ZERO,
                json!({ "id": "chatcmpl-mock", "object": "chat.completion.chunk", "choices": [], "usage": usage }),
            );
        }
        events.push((Duration::ZERO, "data: [DONE]\n\n".into()));
    }

    let stream = futures_util::stream::iter(events).then(|(d, s)| async move {
        if !d.is_zero() {
            tokio::time::sleep(d).await;
        }
        Ok::<_, Infallible>(Bytes::from(s))
    });
    Response::builder()
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header(header::CACHE_CONTROL, "no-cache")
        .body(Body::from_stream(stream))
        .unwrap()
}

// ---- Responses API ---------------------------------------------------------

async fn openai_responses(State(s): State<Arc<MockState>>, h: HeaderMap, body: Bytes) -> Response {
    if !bearer_ok(&h) {
        return unauthorized();
    }
    respond_responses(&s, "/v1/responses", body)
}

async fn azure_v1_responses(
    State(s): State<Arc<MockState>>,
    h: HeaderMap,
    body: Bytes,
) -> Response {
    if !azure_ok(&h) {
        return error(
            StatusCode::UNAUTHORIZED,
            "Access denied due to invalid subscription key.",
            "401",
        );
    }
    respond_responses(&s, "/openai/v1/responses", body)
}

async fn azure_responses(
    State(s): State<Arc<MockState>>,
    h: HeaderMap,
    Query(q): Query<std::collections::HashMap<String, String>>,
    body: Bytes,
) -> Response {
    if !azure_ok(&h) {
        return error(
            StatusCode::UNAUTHORIZED,
            "Access denied due to invalid subscription key.",
            "401",
        );
    }
    if !q.get("api-version").is_some_and(|v| v.contains("preview")) {
        return error(
            StatusCode::BAD_REQUEST,
            "Azure OpenAI Responses API is enabled only for api-version 2025-03-01-preview and later",
            "BadRequest",
        );
    }
    respond_responses(&s, "/openai/responses", body)
}

/// A Responses request rewritten as Chat Completions, so the same scripts answer.
fn as_chat(body: &Value) -> Value {
    let mut messages = Vec::new();
    if let Some(i) = body["instructions"].as_str() {
        messages.push(json!({ "role": "system", "content": i }));
    }
    for item in body["input"].as_array().into_iter().flatten() {
        match item["type"].as_str() {
            Some("function_call") => messages.push(json!({ "role": "assistant", "content": null,
                "tool_calls": [{ "id": item["call_id"], "type": "function",
                    "function": { "name": item["name"], "arguments": item["arguments"] } }] })),
            Some("function_call_output") => messages.push(
                json!({ "role": "tool", "tool_call_id": item["call_id"], "content": item["output"] }),
            ),
            Some("reasoning") => {}
            _ => {
                let content = match &item["content"] {
                    Value::Array(parts) => Value::Array(
                        parts
                            .iter()
                            .map(|p| match p["type"].as_str() {
                                Some("input_image") => json!({ "type": "image_url", "image_url": { "url": p["image_url"] } }),
                                _ => json!({ "type": "text", "text": p["text"] }),
                            })
                            .collect(),
                    ),
                    other => other.clone(),
                };
                messages.push(json!({ "role": item["role"], "content": content }));
            }
        }
    }
    let tools: Vec<Value> = body["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| json!({ "type": "function", "function": { "name": t["name"], "description": t["description"], "parameters": t["parameters"] } }))
        .collect();
    let tool_choice = match &body["tool_choice"] {
        Value::Object(o) => json!({ "type": "function", "function": { "name": o.get("name") } }),
        other => other.clone(),
    };
    let mut chat =
        json!({ "model": body["model"], "messages": messages, "tool_choice": tool_choice });
    if !tools.is_empty() {
        chat["tools"] = Value::Array(tools);
    }
    chat
}

/// A tool result in the current turn whose call has no reasoning item before it.
fn missing_reasoning(body: &Value) -> bool {
    let input = body["input"].as_array().cloned().unwrap_or_default();
    let turn: Vec<&Value> = input
        .iter()
        .rev()
        .take_while(|i| i["role"] != "user")
        .collect();
    turn.iter().any(|i| i["type"] == "function_call_output")
        && !turn.iter().any(|i| i["type"] == "reasoning")
}

fn respond_responses(s: &MockState, path: &str, raw: Bytes) -> Response {
    let Ok(body) = serde_json::from_slice::<Value>(&raw) else {
        return error(StatusCode::BAD_REQUEST, "Invalid JSON body", "invalid_json");
    };
    s.requests.lock().unwrap().push(Recorded {
        path: path.into(),
        body: body.clone(),
    });
    let model = body["model"].as_str().unwrap_or_default().to_string();
    if !MODELS.contains(&model.as_str()) {
        return error(
            StatusCode::NOT_FOUND,
            &format!("The model `{model}` does not exist"),
            "model_not_found",
        );
    }
    let luna = model.contains("luna");
    if luna && missing_reasoning(&body) {
        return error(
            StatusCode::BAD_REQUEST,
            "Item 'fc_1' of type 'function_call' was provided without its required 'reasoning' item.",
            "invalid_request_error",
        );
    }
    let chat = as_chat(&body);
    let tools = chat["tools"].as_array().cloned().unwrap_or_default();
    if model == "mock-notools" && !tools.is_empty() {
        return error(
            StatusCode::BAD_REQUEST,
            "tools is not supported in this model",
            "invalid_request_error",
        );
    }
    let (reply, slow) = reply_for(&model, &chat, &tools);
    let thought = luna.then(|| "Planning the answer.".to_string());

    let input_tokens = (serde_json::to_string(&body["input"])
        .map(|s| s.len())
        .unwrap_or(0) as u32)
        .div_ceil(4);
    let reasoning_tokens = if thought.is_some() { 4 } else { 0 };
    let output_tokens = reasoning_tokens
        + match &reply {
            Reply::Text { words, .. } => words.len() as u32,
            Reply::Calls(c) => c.iter().map(|(_, a)| a.len() as u32 / 4 + 10).sum(),
        };
    let usage = json!({
        "input_tokens": input_tokens,
        "input_tokens_details": { "cached_tokens": 0 },
        "output_tokens": output_tokens,
        "output_tokens_details": { "reasoning_tokens": reasoning_tokens },
        "total_tokens": input_tokens + output_tokens
    });

    // The finished output items, in order.
    let mut output: Vec<Value> = Vec::new();
    if let Some(t) = &thought {
        output.push(json!({ "type": "reasoning", "id": "rs_mock_1",
            "summary": [{ "type": "summary_text", "text": t }],
            "encrypted_content": format!("enc-{model}-{}", s.requests.lock().unwrap().len()) }));
    }
    match &reply {
        Reply::Text { words, .. } => output.push(json!({ "type": "message", "id": "msg_mock_1", "role": "assistant", "status": "completed",
            "content": [{ "type": "output_text", "text": words.concat(), "annotations": [] }] })),
        Reply::Calls(c) => {
            for (i, (name, args)) in c.iter().enumerate() {
                output.push(json!({ "type": "function_call", "id": format!("fc_mock_{}", i + 1),
                    "call_id": format!("call_mock_{}", i + 1), "name": name, "arguments": args, "status": "completed" }));
            }
        }
    }
    let response = |status: &str, output: &[Value]| {
        json!({ "id": "resp_mock", "object": "response", "model": model, "status": status,
                "output": output, "usage": usage })
    };

    if body["stream"] != true {
        return axum::Json(response("completed", &output)).into_response();
    }

    let delay = Duration::from_millis(if slow { 120 } else { 10 });
    let mut events: Vec<(Duration, String)> = Vec::new();
    let mut push = |d: Duration, v: Value| {
        events.push((
            d,
            format!("event: {}\ndata: {v}\n\n", v["type"].as_str().unwrap_or("")),
        ));
    };
    push(
        Duration::ZERO,
        json!({ "type": "response.created", "response": response("in_progress", &[]) }),
    );
    for (idx, item) in output.iter().enumerate() {
        let mut added = item.clone();
        match item["type"].as_str() {
            Some("reasoning") => {
                added["summary"] = json!([]);
                added.as_object_mut().unwrap().remove("encrypted_content");
                push(
                    Duration::ZERO,
                    json!({ "type": "response.output_item.added", "output_index": idx, "item": added }),
                );
                push(
                    Duration::ZERO,
                    json!({ "type": "response.reasoning_summary_part.added", "output_index": idx, "item_id": item["id"], "summary_index": 0, "part": { "type": "summary_text", "text": "" } }),
                );
                for w in thought.iter() {
                    push(
                        delay,
                        json!({ "type": "response.reasoning_summary_text.delta", "output_index": idx, "item_id": item["id"], "summary_index": 0, "delta": w }),
                    );
                }
            }
            Some("message") => {
                added["content"] = json!([]);
                push(
                    Duration::ZERO,
                    json!({ "type": "response.output_item.added", "output_index": idx, "item": added }),
                );
                if let Reply::Text { words, .. } = &reply {
                    for w in words {
                        push(
                            delay,
                            json!({ "type": "response.output_text.delta", "output_index": idx, "item_id": item["id"], "content_index": 0, "delta": w }),
                        );
                    }
                }
            }
            _ => {
                added["arguments"] = json!("");
                push(
                    Duration::ZERO,
                    json!({ "type": "response.output_item.added", "output_index": idx, "item": added }),
                );
                let args = item["arguments"].as_str().unwrap_or_default();
                let size = if model.starts_with("mock-agent") {
                    64
                } else {
                    10
                };
                for piece in agent::chunks(args, size) {
                    push(
                        delay,
                        json!({ "type": "response.function_call_arguments.delta", "output_index": idx, "item_id": item["id"], "delta": piece }),
                    );
                }
                push(
                    Duration::ZERO,
                    json!({ "type": "response.function_call_arguments.done", "output_index": idx, "item_id": item["id"], "arguments": args }),
                );
            }
        }
        push(
            Duration::ZERO,
            json!({ "type": "response.output_item.done", "output_index": idx, "item": item }),
        );
    }
    push(
        Duration::ZERO,
        json!({ "type": "response.completed", "response": response("completed", &output) }),
    );

    let stream = futures_util::stream::iter(events).then(|(d, s)| async move {
        if !d.is_zero() {
            tokio::time::sleep(d).await;
        }
        Ok::<_, Infallible>(Bytes::from(s))
    });
    Response::builder()
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header(header::CACHE_CONTROL, "no-cache")
        .body(Body::from_stream(stream))
        .unwrap()
}
