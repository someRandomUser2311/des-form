//! The HTTP client: one provider, streaming chat calls with retries, model listing.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use futures_util::StreamExt;
use kiln_core::llm::{ProviderKind, TokenParam, WireApi};
use reqwest::header::{
    AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue, RETRY_AFTER,
};
use reqwest::{Method, RequestBuilder, Response, StatusCode, Url};
use serde::Serialize;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::net::check_url;
use crate::responses;
use crate::sse::SseParser;
use crate::stream::{Accumulator, estimate_tokens};
use crate::{ChatRequest, Completion, ProviderConfig, ProviderError, StreamEvent, Usage};

const MAX_RETRIES: u32 = 3;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Until response headers arrive. Some providers hold headers until the first token.
const HEADERS_TIMEOUT: Duration = Duration::from_secs(180);
/// Longest silence allowed between two stream chunks.
const IDLE_TIMEOUT: Duration = Duration::from_secs(120);
/// Longest `Retry-After` we wait for; longer ones fail immediately.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(30);
const MAX_ERROR_BODY: usize = 16 * 1024;

/// Facts about the model learned during a call (worth saving on the model row).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Learned {
    /// Whether the provider reports usage when streaming.
    pub stream_usage: Option<bool>,
    /// The output-limit parameter the model accepts, if we had to switch.
    pub token_param: Option<TokenParam>,
    /// The API that served the call, when it had to switch to get there.
    pub api: Option<WireApi>,
}

/// The provider says this model needs the Responses API.
fn wants_responses(lower: &str) -> bool {
    lower.contains("/responses")
        || lower.contains("responses api")
        || lower.contains("v1/responses")
}

/// The provider has no Responses endpoint (old servers, plain proxies).
fn no_responses(status: StatusCode, lower: &str) -> bool {
    match status {
        StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED | StatusCode::NOT_IMPLEMENTED => {
            // A missing model or deployment isn't a missing endpoint.
            !(lower.contains("deployment")
                || lower.contains("model_not_found")
                || lower.contains("does not exist"))
                || lower.contains("unrecognized request url")
        }
        StatusCode::BAD_REQUEST => {
            lower.contains("unrecognized request url")
                || (lower.contains("responses")
                    && (lower.contains("not supported") || lower.contains("unsupported")))
        }
        _ => false,
    }
}

/// A request field the provider doesn't know.
fn rejects_field(lower: &str, field: &str) -> bool {
    lower.contains(field)
        && [
            "unrecognized",
            "unsupported",
            "unknown",
            "not supported",
            "not allowed",
            "extra",
        ]
        .iter()
        .any(|w| lower.contains(w))
}

/// Numbers about one logical call (all attempts). Never contains content.
#[derive(Debug, Clone, Default)]
pub struct CallRecord {
    pub started_at_ms: i64,
    pub ttft_ms: Option<u32>,
    pub latency_ms: u32,
    pub retries: u32,
    pub http_status: Option<u16>,
    pub usage: Usage,
    /// `usage` is our estimate, not the provider's report.
    pub estimated: bool,
    pub learned: Learned,
}

/// Result of a chat call. On error, `completion` holds whatever arrived before it.
#[derive(Debug, Clone)]
pub struct CallOutcome {
    pub completion: Completion,
    pub error: Option<ProviderError>,
    pub record: CallRecord,
}

pub struct Client {
    http: reqwest::Client,
    cfg: ProviderConfig,
    headers: HeaderMap,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn millis(d: Duration) -> u32 {
    d.as_millis().min(u32::MAX as u128) as u32
}

/// Exponential backoff with a little jitter: ~0.5 s, 1 s, 2 s.
fn backoff(attempt: u32) -> Duration {
    let jitter = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_millis() % 250)
        .unwrap_or(0);
    Duration::from_millis(500 * 2u64.pow(attempt.min(5)) + jitter as u64)
}

fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    let get = |n: &str| headers.get(n).and_then(|v| v.to_str().ok()).map(str::trim);
    if let Some(ms) = get("retry-after-ms").and_then(|v| v.parse::<f64>().ok()) {
        return Some(Duration::from_millis(ms.max(0.0) as u64));
    }
    let v = get(RETRY_AFTER.as_str())?;
    if let Ok(secs) = v.parse::<f64>() {
        return Some(Duration::from_millis((secs.max(0.0) * 1000.0) as u64));
    }
    let when = httpdate::parse_http_date(v).ok()?;
    Some(when.duration_since(SystemTime::now()).unwrap_or_default())
}

async fn sleep_or_cancel(d: Duration, cancel: &CancellationToken) -> Result<(), ProviderError> {
    tokio::select! {
        _ = cancel.cancelled() => Err(ProviderError::Cancelled),
        _ = tokio::time::sleep(d) => Ok(()),
    }
}

/// The message of a JSON error body, in the shapes OpenAI, Azure, LiteLLM and
/// FastAPI-style servers use.
fn error_message(body: &str) -> (Option<String>, Option<String>) {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return (None, None);
    };
    let err = v.get("error").unwrap_or(&v);
    let msg = err
        .get("message")
        .or_else(|| err.get("detail"))
        .and_then(Value::as_str)
        .or_else(|| err.as_str())
        .map(str::to_string);
    let code = err.get("code").and_then(|c| {
        c.as_str()
            .map(str::to_string)
            .or_else(|| c.as_u64().map(|n| n.to_string()))
    });
    (msg, code)
}

impl Client {
    pub fn new(cfg: ProviderConfig) -> Result<Self, ProviderError> {
        cfg.base()?;
        let mut headers = HeaderMap::new();
        let sensitive = |s: &str| -> Result<HeaderValue, ProviderError> {
            let mut v = HeaderValue::from_str(s.trim()).map_err(|_| {
                ProviderError::Invalid(
                    "a key or header value contains characters that aren't allowed".into(),
                )
            })?;
            v.set_sensitive(true);
            Ok(v)
        };
        if let Some(key) = cfg
            .api_key
            .as_ref()
            .filter(|k| !k.expose().trim().is_empty())
        {
            match cfg.kind {
                ProviderKind::Openai => {
                    headers.insert(
                        AUTHORIZATION,
                        sensitive(&format!("Bearer {}", key.expose().trim()))?,
                    );
                }
                ProviderKind::Azure => {
                    headers.insert(HeaderName::from_static("api-key"), sensitive(key.expose())?);
                }
            }
        }
        for (name, value) in &cfg.headers {
            let n = HeaderName::from_bytes(name.trim().as_bytes()).map_err(|_| {
                ProviderError::Invalid(format!("\"{name}\" isn't a valid header name"))
            })?;
            headers.insert(n, sensitive(value.expose())?);
        }
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(CONNECT_TIMEOUT)
            .user_agent(concat!("Kiln/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| ProviderError::Invalid(format!("HTTP client: {e}")))?;
        Ok(Self { http, cfg, headers })
    }

    pub fn config(&self) -> &ProviderConfig {
        &self.cfg
    }

    fn request(&self, method: Method, url: Url) -> RequestBuilder {
        self.http.request(method, url).headers(self.headers.clone())
    }

    fn net_error(&self, e: &reqwest::Error) -> ProviderError {
        let mut msg = e.to_string();
        let mut src = std::error::Error::source(e);
        while let Some(s) = src {
            msg.push_str(": ");
            msg.push_str(&s.to_string());
            src = s.source();
        }
        let msg = self.cfg.redact(&msg);
        if e.is_timeout() {
            ProviderError::Timeout(msg)
        } else {
            ProviderError::Network(msg)
        }
    }

    async fn send(
        &self,
        rb: RequestBuilder,
        cancel: &CancellationToken,
    ) -> Result<Response, ProviderError> {
        tokio::select! {
            _ = cancel.cancelled() => Err(ProviderError::Cancelled),
            r = tokio::time::timeout(HEADERS_TIMEOUT, rb.send()) => match r {
                Err(_) => Err(ProviderError::Timeout(format!("no response within {} s", HEADERS_TIMEOUT.as_secs()))),
                Ok(Err(e)) => Err(self.net_error(&e)),
                Ok(Ok(resp)) => Ok(resp),
            }
        }
    }

    /// Classify a non-2xx response. Returns the error, any `Retry-After`, and the
    /// (redacted, truncated) body for adaptive retries.
    async fn http_error(&self, resp: Response) -> (ProviderError, Option<Duration>, String) {
        let status = resp.status();
        let wait = retry_after(resp.headers());
        let bytes = tokio::time::timeout(Duration::from_secs(30), resp.bytes())
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default();
        let body = String::from_utf8_lossy(&bytes[..bytes.len().min(MAX_ERROR_BODY)]).into_owned();
        let body = self.cfg.redact(&body);
        let (msg, code) = error_message(&body);
        let mut msg = msg.unwrap_or_else(|| {
            let snippet: String = body.trim().chars().take(300).collect();
            if snippet.is_empty() || snippet.starts_with('<') {
                format!("HTTP {status}")
            } else {
                snippet
            }
        });
        msg = msg.chars().take(600).collect();
        let code = code.unwrap_or_default();
        let err = match status {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => ProviderError::Auth(msg),
            StatusCode::NOT_FOUND => {
                let hint = match self.cfg.kind {
                    ProviderKind::Azure => "Check the endpoint, deployment name and API version.",
                    ProviderKind::Openai => {
                        "Check the base URL (it usually ends in /v1) and the model name."
                    }
                };
                ProviderError::NotFound(format!("{msg} — {hint}"))
            }
            StatusCode::REQUEST_TIMEOUT => ProviderError::Timeout(msg),
            StatusCode::TOO_MANY_REQUESTS => ProviderError::RateLimited(msg),
            _ if code.contains("content_filter") || code == "ResponsibleAIPolicyViolation" => {
                ProviderError::ContentFilter(msg)
            }
            s if s.is_client_error() => ProviderError::BadRequest(msg),
            _ => ProviderError::Server(msg),
        };
        (err, wait, body)
    }

    /// Model ids from the provider's `/models` (Azure: base models of the resource,
    /// not deployments).
    pub async fn list_models(
        &self,
        cancel: &CancellationToken,
    ) -> Result<Vec<String>, ProviderError> {
        let url = self.cfg.models_url()?;
        check_url(&url, self.cfg.allow_private_network).await?;
        let resp = self.send(self.request(Method::GET, url), cancel).await?;
        if !resp.status().is_success() {
            return Err(self.http_error(resp).await.0);
        }
        let v: Value = tokio::time::timeout(IDLE_TIMEOUT, resp.json())
            .await
            .map_err(|_| ProviderError::Timeout("reading the model list".into()))?
            .map_err(|e| ProviderError::Decode(e.to_string()))?;
        let list = v
            .get("data")
            .or_else(|| v.get("models"))
            .and_then(Value::as_array);
        let mut ids: Vec<String> = list
            .into_iter()
            .flatten()
            .filter_map(|m| {
                m.get("id")
                    .or_else(|| m.get("name"))
                    .and_then(Value::as_str)
            })
            .map(str::to_string)
            .take(5000)
            .collect();
        ids.sort();
        ids.dedup();
        Ok(ids)
    }

    /// Stream one chat call. `emit` receives normalised events as they arrive.
    /// Retries (up to 3) happen only before any response byte was received.
    pub async fn chat(
        &self,
        req: &ChatRequest,
        cancel: &CancellationToken,
        emit: &mut (dyn FnMut(StreamEvent) + Send),
    ) -> CallOutcome {
        let start = Instant::now();
        let mut rec = CallRecord {
            started_at_ms: now_ms(),
            ..Default::default()
        };
        let mut req = req.clone();
        let mut acc = Accumulator::default();
        let mut got_response = false;
        let mut ttft: Option<u32> = None;
        let mut on = |e: StreamEvent| {
            if ttft.is_none()
                && matches!(
                    e,
                    StreamEvent::TextDelta { .. }
                        | StreamEvent::ReasoningDelta { .. }
                        | StreamEvent::ToolCallDelta { .. }
                )
            {
                ttft = Some(millis(start.elapsed()));
            }
            emit(e);
        };

        let result = self
            .run(
                &mut req,
                cancel,
                &mut rec,
                &mut acc,
                &mut got_response,
                &mut on,
            )
            .await;

        rec.ttft_ms = ttft;
        rec.latency_ms = millis(start.elapsed());
        let usage = acc.out.usage;
        let completion = acc.finish();
        match usage {
            Some(u) => {
                rec.usage = u;
                if req.stream_usage {
                    rec.learned.stream_usage = Some(true);
                }
            }
            None if got_response => {
                let tools_chars = serde_json::to_string(&req.tools)
                    .map(|s| s.len())
                    .unwrap_or(0);
                let out_chars = completion.text.chars().count()
                    + completion.reasoning.chars().count()
                    + completion
                        .tool_calls
                        .iter()
                        .map(|t| t.function.name.len() + t.function.arguments.len())
                        .sum::<usize>();
                rec.usage = Usage {
                    prompt_tokens: estimate_tokens(&req.messages, tools_chars),
                    completion_tokens: (out_chars as u32).div_ceil(4),
                    cached_tokens: None,
                    reasoning_tokens: None,
                };
                rec.estimated = true;
                if req.stream_usage && result.is_ok() {
                    rec.learned.stream_usage = Some(false);
                }
            }
            None => {}
        }
        CallOutcome {
            completion,
            error: result.err(),
            record: rec,
        }
    }

    async fn run(
        &self,
        req: &mut ChatRequest,
        cancel: &CancellationToken,
        rec: &mut CallRecord,
        acc: &mut Accumulator,
        got_response: &mut bool,
        on: &mut (dyn FnMut(StreamEvent) + Send),
    ) -> Result<(), ProviderError> {
        let mut adapted_usage = false;
        let mut adapted_param = false;
        let mut switched = false;
        let mut opts = responses::Opts::default();
        let mut checked: Option<Url> = None;

        let resp = loop {
            let responses = req.api == WireApi::Responses;
            let url = if responses {
                self.cfg.responses_url()?
            } else {
                self.cfg.chat_url(&req.model)?
            };
            if checked.as_ref() != Some(&url) {
                check_url(&url, self.cfg.allow_private_network).await?;
                checked = Some(url.clone());
            }
            let body = if responses {
                responses::body(req, opts)
            } else {
                req.body(self.cfg.model_in_body())
            };
            let (err, wait) = match self
                .send(self.request(Method::POST, url.clone()).json(&body), cancel)
                .await
            {
                Ok(resp) if resp.status().is_success() => {
                    rec.http_status = Some(resp.status().as_u16());
                    if switched {
                        rec.learned.api = Some(req.api);
                    }
                    break resp;
                }
                Ok(resp) => {
                    let status = resp.status();
                    rec.http_status = Some(status.as_u16());
                    let bad_request = status == StatusCode::BAD_REQUEST;
                    let (err, wait, body) = self.http_error(resp).await;
                    let lower = body.to_ascii_lowercase();
                    if req.api_fallback && !switched {
                        let next = match req.api {
                            WireApi::ChatCompletions
                                if (bad_request || status == StatusCode::NOT_FOUND)
                                    && wants_responses(&lower) =>
                            {
                                Some(WireApi::Responses)
                            }
                            WireApi::Responses if no_responses(status, &lower) => {
                                Some(WireApi::ChatCompletions)
                            }
                            _ => None,
                        };
                        if let Some(api) = next {
                            tracing::info!(provider = %self.cfg.name, api = api.as_str(), "switching API for this model");
                            req.api = api;
                            switched = true;
                            continue;
                        }
                    }
                    if responses && bad_request {
                        if opts.include_reasoning
                            && (lower.contains("encrypted_content")
                                || rejects_field(&lower, "include"))
                        {
                            opts.include_reasoning = false;
                            continue;
                        }
                        if opts.store_false && rejects_field(&lower, "store") {
                            opts.store_false = false;
                            continue;
                        }
                    }
                    if bad_request && !responses {
                        if req.stream_usage && !adapted_usage && lower.contains("stream_options") {
                            tracing::info!(provider = %self.cfg.name, "provider rejects stream_options; retrying without");
                            req.stream_usage = false;
                            adapted_usage = true;
                            rec.learned.stream_usage = Some(false);
                            continue;
                        }
                        if req.max_output.is_some()
                            && !adapted_param
                            && lower.contains("max_completion_tokens")
                        {
                            let next = match req.token_param {
                                TokenParam::MaxTokens => Some(TokenParam::MaxCompletionTokens),
                                TokenParam::MaxCompletionTokens
                                    if [
                                        "unrecognized",
                                        "unsupported",
                                        "unknown",
                                        "not supported",
                                    ]
                                    .iter()
                                    .any(|w| lower.contains(w)) =>
                                {
                                    Some(TokenParam::MaxTokens)
                                }
                                TokenParam::MaxCompletionTokens => None,
                            };
                            if let Some(p) = next {
                                tracing::info!(provider = %self.cfg.name, param = p.as_str(), "switching output-limit parameter");
                                req.token_param = p;
                                adapted_param = true;
                                rec.learned.token_param = Some(p);
                                continue;
                            }
                        }
                    }
                    (err, wait)
                }
                Err(e) => (e, None),
            };
            if !err.retryable() || rec.retries >= MAX_RETRIES {
                return Err(err);
            }
            let delay = match wait {
                Some(w) if w > MAX_RETRY_AFTER => {
                    return Err(ProviderError::RateLimited(format!(
                        "{} (the provider asked to wait {} s)",
                        match &err {
                            ProviderError::RateLimited(m) => m.as_str(),
                            other => other.code(),
                        },
                        w.as_secs()
                    )));
                }
                Some(w) => w,
                None => backoff(rec.retries),
            };
            rec.retries += 1;
            tracing::debug!(provider = %self.cfg.name, attempt = rec.retries, code = err.code(), "retrying model call");
            on(StreamEvent::Retrying {
                attempt: rec.retries,
                delay_ms: millis(delay),
                reason: err.to_string(),
            });
            sleep_or_cancel(delay, cancel).await?;
        };
        *got_response = true;

        let responses = req.api == WireApi::Responses;
        acc.responses = responses;
        let is_json = resp
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.contains("application/json"));
        if is_json {
            let text = tokio::select! {
                _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
                t = tokio::time::timeout(HEADERS_TIMEOUT, resp.text()) => t
                    .map_err(|_| ProviderError::Timeout("reading the response".into()))?
                    .map_err(|e| self.net_error(&e))?,
            };
            if responses {
                acc.whole_response(&text, on)?;
            } else {
                acc.whole(&text, on)?;
            }
            if let Some(u) = acc.out.usage {
                on(StreamEvent::Usage { usage: u });
            }
            on(StreamEvent::Finish {
                reason: acc.out.finish_reason.clone(),
            });
            return Ok(());
        }

        let mut stream = resp.bytes_stream();
        let mut sse = SseParser::default();
        while !acc.done {
            let next = tokio::select! {
                _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
                n = tokio::time::timeout(IDLE_TIMEOUT, stream.next()) => n,
            };
            match next {
                Err(_) => {
                    return Err(ProviderError::Timeout(format!(
                        "no data for {} s",
                        IDLE_TIMEOUT.as_secs()
                    )));
                }
                Ok(Some(Err(e))) => return Err(self.net_error(&e)),
                Ok(Some(Ok(bytes))) => {
                    for data in sse.push(&bytes).map_err(ProviderError::Decode)? {
                        acc.event(&data, on)?;
                        if acc.done {
                            break;
                        }
                    }
                }
                Ok(None) => {
                    if let Some(data) = sse.finish() {
                        acc.event(&data, on)?;
                    }
                    if !acc.done && acc.out.finish_reason.is_none() {
                        return Err(ProviderError::Network(
                            "the connection closed before the response finished".into(),
                        ));
                    }
                    break;
                }
            }
        }
        if let Some(u) = acc.out.usage {
            on(StreamEvent::Usage { usage: u });
        }
        on(StreamEvent::Finish {
            reason: acc.out.finish_reason.clone(),
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_after_forms() {
        let mut h = HeaderMap::new();
        h.insert(RETRY_AFTER, HeaderValue::from_static("2"));
        assert_eq!(retry_after(&h), Some(Duration::from_secs(2)));
        h.insert("retry-after-ms", HeaderValue::from_static("150"));
        assert_eq!(retry_after(&h), Some(Duration::from_millis(150)));
        let mut h = HeaderMap::new();
        h.insert(
            RETRY_AFTER,
            HeaderValue::from_static("Wed, 21 Oct 2015 07:28:00 GMT"),
        );
        assert_eq!(retry_after(&h), Some(Duration::ZERO));
    }

    #[test]
    fn api_switch_signals() {
        let luna = "function tools with reasoning_effort are not supported for gpt-6-luna in /v1/chat/completions. to use function tools, use /v1/responses or set reasoning_effort to 'none'.";
        assert!(wants_responses(luna));
        assert!(!wants_responses("bad temperature"));
        assert!(no_responses(
            StatusCode::NOT_FOUND,
            "{\"detail\":\"not found\"}"
        ));
        assert!(!no_responses(
            StatusCode::NOT_FOUND,
            "the api deployment for this resource does not exist"
        ));
        assert!(no_responses(
            StatusCode::BAD_REQUEST,
            "unrecognized request url (post /v1/responses)"
        ));
        assert!(!no_responses(
            StatusCode::BAD_REQUEST,
            "invalid value for 'input'"
        ));
        assert!(rejects_field("unknown parameter: 'store'", "store"));
        assert!(!rejects_field("the store is closed", "store"));
    }

    #[test]
    fn error_shapes() {
        assert_eq!(
            error_message(r#"{"error":{"message":"bad","code":"x"}}"#),
            (Some("bad".into()), Some("x".into()))
        );
        assert_eq!(
            error_message(r#"{"detail":"nope"}"#).0.as_deref(),
            Some("nope")
        );
        assert_eq!(
            error_message(r#"{"error":"plain"}"#).0.as_deref(),
            Some("plain")
        );
        assert_eq!(
            error_message(r#"{"error":{"message":"m","code":429}}"#)
                .1
                .as_deref(),
            Some("429")
        );
        assert_eq!(error_message("<html>").0, None);
    }
}
