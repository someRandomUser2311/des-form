//! The agent loop: call the model, run its tools, repeat until it answers
//! without tools, fails, is cancelled or hits a limit.

use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::Instant;

use kiln_providers::{
    CallOutcome, ChatRequest, Content, Message, ProviderError, Role, StreamEvent, TokenParam,
    ToolCall, ToolChoice,
};
use regex::Regex;
use serde::Serialize;
use tokio_util::sync::CancellationToken;

use crate::artifact;
use crate::fs::ProjectFs;
use crate::model::ChatModel;
use crate::tools::{self, DesignDoc, ToolOutput};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunLimits {
    pub max_steps: u32,
    /// Prompt + completion tokens over the whole run.
    pub max_tokens: u64,
}

impl Default for RunLimits {
    fn default() -> Self {
        Self {
            max_steps: 24,
            max_tokens: 400_000,
        }
    }
}

/// Everything a run needs besides the model, the files and the observer.
#[derive(Debug, Clone)]
pub struct RunInput {
    pub system: String,
    /// Earlier turns of the chat, without the system message.
    pub history: Vec<Message>,
    pub prompt: Message,
    pub model: String,
    pub token_param: TokenParam,
    pub max_output: Option<u32>,
    pub temperature: Option<f32>,
    pub stream_usage: bool,
    /// Offer tools; otherwise files come back as `<artifact>` blocks.
    pub use_tools: bool,
    pub limits: RunLimits,
}

/// One finished tool call (or artifact write).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ToolResult {
    pub call_id: String,
    pub name: String,
    /// Arguments with long strings shortened.
    pub args: String,
    pub ok: bool,
    pub summary: String,
    pub path: Option<String>,
    pub added: u32,
    pub removed: u32,
    pub ms: u32,
    /// What the model got back. Not sent to the UI.
    #[serde(skip)]
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum AgentEvent {
    StepStarted {
        step: u32,
    },
    #[serde(rename_all = "camelCase")]
    Retrying {
        attempt: u32,
        delay_ms: u32,
        reason: String,
    },
    TextDelta {
        text: String,
    },
    ReasoningDelta {
        text: String,
    },
    /// A tool call is streaming in; `path` appears once its argument has.
    ToolPending {
        index: u32,
        name: String,
        path: Option<String>,
    },
    /// The model finished a step. Tool calls carry full arguments and are only
    /// for persistence.
    #[serde(rename_all = "camelCase")]
    AssistantMessage {
        step: u32,
        text: String,
        reasoning: String,
        #[serde(skip)]
        tool_calls: Vec<ToolCall>,
    },
    #[serde(rename_all = "camelCase")]
    ToolStarted {
        call_id: String,
        name: String,
        path: Option<String>,
    },
    ToolFinished {
        result: ToolResult,
    },
    FilesChanged {
        paths: Vec<String>,
    },
    /// Running totals for the run.
    #[serde(rename_all = "camelCase")]
    Usage {
        prompt_tokens: u32,
        completion_tokens: u32,
    },
}

/// Receives the run's events and each model call (for the usage log).
pub trait Observer: Send {
    fn event(&mut self, ev: AgentEvent);
    fn call(&mut self, _step: u32, _out: &CallOutcome) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum RunEndStatus {
    Done,
    Error,
    Cancelled,
    Limit,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunOutcome {
    pub status: RunEndStatus,
    pub steps: u32,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    /// Files written, in order of first write.
    pub written: Vec<String>,
    pub error: Option<String>,
    /// "steps" or "tokens".
    pub limit_reason: Option<String>,
    /// Text of the last assistant message.
    pub final_text: String,
}

static PARTIAL_PATH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""path"\s*:\s*"((?:[^"\\]|\\.)+)""#).expect("path regex"));

#[derive(Default)]
struct Pending {
    name: Option<String>,
    args: String,
    path_sent: bool,
}

fn tool_message(call_id: &str, content: impl Into<String>) -> Message {
    Message {
        role: Role::Tool,
        content: Some(Content::Text(content.into())),
        tool_calls: vec![],
        tool_call_id: Some(call_id.to_string()),
    }
}

fn assistant_message(text: &str, tool_calls: Vec<ToolCall>) -> Message {
    Message {
        role: Role::Assistant,
        content: if text.is_empty() && !tool_calls.is_empty() {
            None
        } else {
            Some(Content::Text(text.to_string()))
        },
        tool_calls,
        tool_call_id: None,
    }
}

fn result_of(call_id: String, name: &str, args: &str, out: ToolOutput, ms: u32) -> ToolResult {
    ToolResult {
        call_id,
        name: name.to_string(),
        args: tools::trimmed_args(args),
        ok: out.ok,
        summary: out.summary,
        path: out.path,
        added: out.added,
        removed: out.removed,
        ms,
        content: out.result,
    }
}

pub async fn run<M: ChatModel>(
    model: &M,
    fs: &dyn ProjectFs,
    design: Option<&DesignDoc>,
    input: RunInput,
    cancel: &CancellationToken,
    obs: &mut dyn Observer,
) -> RunOutcome {
    let tool_defs = if input.use_tools {
        tools::definitions(design.is_some())
    } else {
        vec![]
    };
    let mut messages = Vec::with_capacity(input.history.len() + 2);
    messages.push(Message::system(input.system));
    messages.extend(input.history);
    messages.push(input.prompt);

    let mut out = RunOutcome {
        status: RunEndStatus::Done,
        steps: 0,
        prompt_tokens: 0,
        completion_tokens: 0,
        written: vec![],
        error: None,
        limit_reason: None,
        final_text: String::new(),
    };
    let note_write = |written: &mut Vec<String>, path: &str, obs: &mut dyn Observer| {
        if !written.iter().any(|p| p == path) {
            written.push(path.to_string());
        }
        obs.event(AgentEvent::FilesChanged {
            paths: vec![path.to_string()],
        });
    };

    let mut step = 0u32;
    loop {
        if cancel.is_cancelled() {
            out.status = RunEndStatus::Cancelled;
            break;
        }
        if step >= input.limits.max_steps {
            out.status = RunEndStatus::Limit;
            out.limit_reason = Some("steps".into());
            break;
        }
        if out.prompt_tokens + out.completion_tokens >= input.limits.max_tokens {
            out.status = RunEndStatus::Limit;
            out.limit_reason = Some("tokens".into());
            break;
        }
        step += 1;
        out.steps = step;
        obs.event(AgentEvent::StepStarted { step });

        let req = ChatRequest {
            model: input.model.clone(),
            messages: messages.clone(),
            tools: tool_defs.clone(),
            tool_choice: if tool_defs.is_empty() {
                None
            } else {
                Some(ToolChoice::Auto)
            },
            max_output: input.max_output,
            token_param: input.token_param,
            temperature: input.temperature,
            stream_usage: input.stream_usage,
        };

        let call = {
            let mut pending: HashMap<u32, Pending> = HashMap::new();
            let obs_ref = &mut *obs;
            let mut emit = |ev: StreamEvent| match ev {
                StreamEvent::TextDelta { text } => obs_ref.event(AgentEvent::TextDelta { text }),
                StreamEvent::ReasoningDelta { text } => {
                    obs_ref.event(AgentEvent::ReasoningDelta { text })
                }
                StreamEvent::Retrying {
                    attempt,
                    delay_ms,
                    reason,
                } => obs_ref.event(AgentEvent::Retrying {
                    attempt,
                    delay_ms,
                    reason,
                }),
                StreamEvent::ToolCallDelta {
                    index,
                    name,
                    arguments,
                    ..
                } => {
                    let p = pending.entry(index).or_default();
                    let mut announce = false;
                    if let Some(n) = name.filter(|n| !n.is_empty()) {
                        if p.name.is_none() {
                            announce = true;
                        }
                        p.name = Some(n);
                    }
                    p.args.push_str(&arguments);
                    let mut path = None;
                    if !p.path_sent
                        && let Some(c) = PARTIAL_PATH.captures(&p.args)
                    {
                        path = Some(c[1].trim_start_matches("./").to_string());
                        p.path_sent = true;
                        announce = true;
                    }
                    if announce && let Some(n) = &p.name {
                        obs_ref.event(AgentEvent::ToolPending {
                            index,
                            name: n.clone(),
                            path,
                        });
                    }
                }
                StreamEvent::Usage { .. } | StreamEvent::Finish { .. } => {}
            };
            model.chat(&req, cancel, &mut emit).await
        };
        obs.call(step, &call);
        out.prompt_tokens += u64::from(call.record.usage.prompt_tokens);
        out.completion_tokens += u64::from(call.record.usage.completion_tokens);
        obs.event(AgentEvent::Usage {
            prompt_tokens: out.prompt_tokens.min(u64::from(u32::MAX)) as u32,
            completion_tokens: out.completion_tokens.min(u64::from(u32::MAX)) as u32,
        });

        let c = call.completion;
        if let Some(err) = call.error {
            // Keep what streamed so far; drop half-finished tool calls.
            if !c.text.is_empty() || !c.reasoning.is_empty() {
                messages.push(assistant_message(&c.text, vec![]));
                obs.event(AgentEvent::AssistantMessage {
                    step,
                    text: c.text.clone(),
                    reasoning: c.reasoning,
                    tool_calls: vec![],
                });
                out.final_text = c.text;
            }
            match err {
                ProviderError::Cancelled => out.status = RunEndStatus::Cancelled,
                e => {
                    out.status = RunEndStatus::Error;
                    out.error = Some(e.to_string());
                }
            }
            break;
        }

        let mut calls = if input.use_tools {
            c.tool_calls
        } else {
            vec![]
        };
        for (i, tc) in calls.iter_mut().enumerate() {
            if tc.id.trim().is_empty() {
                tc.id = format!("call_{step}_{i}");
            }
        }
        messages.push(assistant_message(&c.text, calls.clone()));
        obs.event(AgentEvent::AssistantMessage {
            step,
            text: c.text.clone(),
            reasoning: c.reasoning,
            tool_calls: calls.clone(),
        });
        out.final_text = c.text.clone();

        if calls.is_empty() {
            for (i, a) in artifact::parse(&c.text).into_iter().enumerate() {
                let call_id = format!("artifact_{step}_{i}");
                obs.event(AgentEvent::ToolStarted {
                    call_id: call_id.clone(),
                    name: tools::WRITE_FILE.into(),
                    path: Some(a.path.clone()),
                });
                let t0 = Instant::now();
                let w = tools::write(fs, &a.path, &a.content);
                let ms = t0.elapsed().as_millis() as u32;
                let wrote = w.wrote.then(|| w.path.clone()).flatten();
                let args = serde_json::json!({ "path": a.path, "content": a.content }).to_string();
                obs.event(AgentEvent::ToolFinished {
                    result: result_of(call_id, tools::WRITE_FILE, &args, w, ms),
                });
                if let Some(p) = wrote {
                    note_write(&mut out.written, &p, obs);
                }
            }
            out.status = RunEndStatus::Done;
            break;
        }

        let mut cancelled = false;
        for tc in &calls {
            let name = tc.function.name.as_str();
            let args = tc.function.arguments.as_str();
            if cancelled || cancel.is_cancelled() {
                // Every tool call needs an answer, or the history is invalid.
                cancelled = true;
                messages.push(tool_message(
                    &tc.id,
                    "Cancelled by the user before this tool ran.",
                ));
                let skipped = ToolOutput {
                    ok: false,
                    result: "Cancelled by the user before this tool ran.".into(),
                    summary: "Cancelled".into(),
                    path: tools::path_of(args),
                    ..Default::default()
                };
                obs.event(AgentEvent::ToolFinished {
                    result: result_of(tc.id.clone(), name, args, skipped, 0),
                });
                continue;
            }
            obs.event(AgentEvent::ToolStarted {
                call_id: tc.id.clone(),
                name: name.into(),
                path: tools::path_of(args),
            });
            let t0 = Instant::now();
            let res = tools::run_tool(fs, design, name, args);
            let ms = t0.elapsed().as_millis() as u32;
            let wrote = res.wrote.then(|| res.path.clone()).flatten();
            let result = result_of(tc.id.clone(), name, args, res, ms);
            messages.push(tool_message(&tc.id, result.content.clone()));
            obs.event(AgentEvent::ToolFinished { result });
            if let Some(p) = wrote {
                note_write(&mut out.written, &p, obs);
            }
        }
        if cancelled {
            out.status = RunEndStatus::Cancelled;
            break;
        }
    }
    out
}
