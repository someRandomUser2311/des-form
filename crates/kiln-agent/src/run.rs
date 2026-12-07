//! The agent loop: call the model, run its tools, repeat until it answers
//! without tools, fails, is cancelled or hits a limit.

use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::Instant;

use kiln_providers::{
    CallOutcome, ChatRequest, Content, Message, ProviderError, Role, StreamEvent, TokenParam,
    ToolCall, ToolChoice, WireApi,
};
use regex::Regex;
use serde::Serialize;
use tokio_util::sync::CancellationToken;

use crate::artifact;
use crate::fs::ProjectFs;
use crate::model::ChatModel;
use crate::tools::{self, DesignDoc, ToolOutput, ToolSet};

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

/// How far the Editor may go in one run before it stops and offers the
/// Design lead (requirements MR-5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scope {
    pub max_files: u32,
    /// Lines added plus removed, over the run.
    pub max_lines: u32,
}

/// Text a manual edit left in a file (the user's edit, kept unless they allow a change).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptEdit {
    pub path: String,
    pub snippet: String,
    /// e.g. `color of h1.title`
    pub what: String,
}

/// Manual edits the run must not undo without asking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeepGuard {
    pub edits: Vec<KeptEdit>,
    /// Stop the run and ask the user; otherwise refuse the write and tell the model.
    pub ask: bool,
}

impl KeepGuard {
    /// The kept edits a write from `old` to `new` would remove.
    pub fn hits(&self, path: &str, old: &str, new: &str) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for k in &self.edits {
            if k.path == path
                && old.contains(&k.snippet)
                && !new.contains(&k.snippet)
                && !out.contains(&k.what)
            {
                out.push(k.what.clone());
            }
        }
        out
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
    /// Chat Completions or Responses, and whether a call may switch (Auto).
    pub api: WireApi,
    pub api_fallback: bool,
    /// Offer tools; otherwise files come back as `<artifact>` blocks.
    pub use_tools: bool,
    /// Which tools this phase gets.
    pub tool_set: ToolSet,
    /// The Editor's scope: offers request_escalation and stops a write that
    /// would go past it.
    pub scope: Option<Scope>,
    /// Manual edits to keep (Settings → Agent → Ask before overwriting manual edits).
    pub keep: Option<KeepGuard>,
    /// Comments were sent: offer report_comments.
    pub comments: bool,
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
    /// The request about to be sent (to estimate its tokens).
    fn request(&mut self, _req: &ChatRequest) {}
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
    /// The Editor stopped: the change is bigger than its scope.
    Escalated,
    /// Stopped before changing the user's manual edits; the user is asked.
    ManualEdits,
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
    /// Why the Editor stopped (status Escalated).
    pub escalation: Option<String>,
    /// Manual edits the run stopped before changing (status ManualEdits).
    pub overwrite: Vec<String>,
    /// What the agent reported about the comments it was sent.
    pub comment_reports: Vec<tools::CommentReport>,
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
        reasoning_items: vec![],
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
        reasoning_items: vec![],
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
        tools::definitions_for(
            design.is_some(),
            input.tool_set,
            input.scope.is_some(),
            input.comments,
        )
    } else {
        vec![]
    };
    // Lines the Editor has changed so far (for the scope guard).
    let mut scope_lines = 0u32;
    let mut messages = Vec::with_capacity(input.history.len() + 2);
    messages.push(Message::system(input.system));
    messages.extend(input.history);
    messages.push(input.prompt);
    // A call that had to switch API keeps the run on the one that worked.
    let mut api = input.api;

    let mut out = RunOutcome {
        status: RunEndStatus::Done,
        steps: 0,
        prompt_tokens: 0,
        completion_tokens: 0,
        written: vec![],
        error: None,
        limit_reason: None,
        final_text: String::new(),
        escalation: None,
        overwrite: vec![],
        comment_reports: vec![],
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
            api,
            api_fallback: input.api_fallback,
        };
        obs.request(&req);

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
        if let Some(a) = call.record.learned.api {
            api = a;
        }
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
        let mut reply = assistant_message(&c.text, calls.clone());
        // Responses API: the reasoning behind these calls goes back with the next step.
        reply.reasoning_items = c.reasoning_items;
        messages.push(reply);
        obs.event(AgentEvent::AssistantMessage {
            step,
            text: c.text.clone(),
            reasoning: c.reasoning,
            tool_calls: calls.clone(),
        });
        out.final_text = c.text.clone();

        if calls.is_empty() {
            let artifacts = if input.tool_set == ToolSet::Full {
                artifact::parse(&c.text)
            } else {
                vec![]
            };
            for (i, a) in artifacts.into_iter().enumerate() {
                let call_id = format!("artifact_{step}_{i}");
                obs.event(AgentEvent::ToolStarted {
                    call_id: call_id.clone(),
                    name: tools::WRITE_FILE.into(),
                    path: Some(a.path.clone()),
                });
                let hits = input.keep.as_ref().map_or_else(Vec::new, |g| {
                    tools::planned_write(
                        fs,
                        tools::WRITE_FILE,
                        &serde_json::json!({ "path": a.path, "content": a.content }).to_string(),
                    )
                    .map_or_else(Vec::new, |(p, old, new)| g.hits(&p, &old, &new))
                });
                if !hits.is_empty() {
                    let args =
                        serde_json::json!({ "path": a.path, "content": a.content }).to_string();
                    let skipped = ToolOutput {
                        ok: false,
                        result: String::new(),
                        summary: format!(
                            "Not written: would change your edit of {}",
                            hits.join(", ")
                        ),
                        path: Some(a.path.clone()),
                        ..Default::default()
                    };
                    obs.event(AgentEvent::ToolFinished {
                        result: result_of(call_id, tools::WRITE_FILE, &args, skipped, 0),
                    });
                    if input.keep.as_ref().is_some_and(|g| g.ask) {
                        for h in hits {
                            if !out.overwrite.contains(&h) {
                                out.overwrite.push(h);
                            }
                        }
                    }
                    continue;
                }
                let t0 = Instant::now();
                let w = tools::write(fs, &a.path, &a.content);
                let ms = t0.elapsed().as_millis() as u32;
                let wrote = w.wrote.then(|| w.path.clone()).flatten();
                let also = w.also.clone();
                let args = serde_json::json!({ "path": a.path, "content": a.content }).to_string();
                obs.event(AgentEvent::ToolFinished {
                    result: result_of(call_id, tools::WRITE_FILE, &args, w, ms),
                });
                for p in wrote.into_iter().chain(also) {
                    note_write(&mut out.written, &p, obs);
                }
            }
            out.status = if out.overwrite.is_empty() {
                RunEndStatus::Done
            } else {
                RunEndStatus::ManualEdits
            };
            break;
        }

        let mut cancelled = false;
        for tc in &calls {
            let name = tc.function.name.as_str();
            let args = tc.function.arguments.as_str();
            if out.escalation.is_none() && !cancelled && !cancel.is_cancelled() {
                // The Editor asks for the Design lead, or is about to go past its scope.
                let stop = if name == tools::REQUEST_ESCALATION {
                    Some(tools::escalation_reason(args))
                } else if let Some(scope) = input.scope {
                    tools::preview_change(fs, name, args).and_then(|(path, add, del)| {
                        let mut files: Vec<&str> = out.written.iter().map(String::as_str).collect();
                        if !files.contains(&path.as_str()) {
                            files.push(&path);
                        }
                        let lines = scope_lines + add + del;
                        if files.len() as u32 > scope.max_files {
                            Some(format!(
                                "The change would touch {} files; the Editor's limit is {}.",
                                files.len(),
                                scope.max_files
                            ))
                        } else if lines > scope.max_lines {
                            Some(format!(
                                "The change would add or remove {lines} lines; the Editor's limit is {}.",
                                scope.max_lines
                            ))
                        } else {
                            scope_lines = lines;
                            None
                        }
                    })
                } else {
                    None
                };
                if let Some(reason) = stop {
                    out.escalation = Some(reason);
                }
            }
            // A write that would undo the user's manual edits.
            let mut refused: Vec<String> = vec![];
            if out.escalation.is_none()
                && out.overwrite.is_empty()
                && !cancelled
                && !cancel.is_cancelled()
                && let Some(g) = &input.keep
                && let Some((path, old, new)) = tools::planned_write(fs, name, args)
            {
                let hits = g.hits(&path, &old, &new);
                if g.ask {
                    out.overwrite = hits;
                } else {
                    refused = hits;
                }
            }
            if !refused.is_empty() {
                let result = format!(
                    "Not applied: this would undo the user's own manual edits ({}). The user chose to keep them: make the change without altering those parts (re-read the file if needed).",
                    refused.join(", ")
                );
                messages.push(tool_message(&tc.id, result.clone()));
                let skipped = ToolOutput {
                    ok: false,
                    result,
                    summary: format!("Kept your edit of {}", refused.join(", ")),
                    path: tools::path_of(args),
                    ..Default::default()
                };
                obs.event(AgentEvent::ToolFinished {
                    result: result_of(tc.id.clone(), name, args, skipped, 0),
                });
                continue;
            }
            if out.escalation.is_some()
                || !out.overwrite.is_empty()
                || cancelled
                || cancel.is_cancelled()
            {
                // Every tool call needs an answer, or the history is invalid.
                let (result, summary) = if !out.overwrite.is_empty() {
                    (
                        format!(
                            "Stopped: this would change edits the user made by hand ({}). The user is asked whether to allow it.",
                            out.overwrite.join(", ")
                        ),
                        "Stopped: would change your manual edits".to_string(),
                    )
                } else if let Some(reason) = &out.escalation {
                    (
                        format!(
                            "Stopped: this is beyond the Editor's scope. {reason} The user can hand the request to the Design lead."
                        ),
                        "Stopped: beyond the Editor's scope".to_string(),
                    )
                } else {
                    cancelled = true;
                    (
                        "Cancelled by the user before this tool ran.".to_string(),
                        "Cancelled".to_string(),
                    )
                };
                messages.push(tool_message(&tc.id, result.clone()));
                let skipped = ToolOutput {
                    ok: name == tools::REQUEST_ESCALATION,
                    result,
                    summary: if name == tools::REQUEST_ESCALATION {
                        "Asked for the Design lead".into()
                    } else {
                        summary
                    },
                    path: tools::path_of(args),
                    ..Default::default()
                };
                obs.event(AgentEvent::ToolFinished {
                    result: result_of(tc.id.clone(), name, args, skipped, 0),
                });
                continue;
            }
            if name == tools::REPORT_COMMENTS && input.comments {
                let reports = tools::comment_reports(args);
                for r in &reports {
                    out.comment_reports.retain(|x| x.n != r.n);
                    out.comment_reports.push(r.clone());
                }
                let done = reports.iter().filter(|r| r.resolved).count();
                let result = format!("Recorded {} comment report(s).", reports.len());
                messages.push(tool_message(&tc.id, result.clone()));
                let res = ToolOutput {
                    ok: !reports.is_empty(),
                    result,
                    summary: format!("Resolved {done} of {} comments", reports.len()),
                    ..Default::default()
                };
                obs.event(AgentEvent::ToolFinished {
                    result: result_of(tc.id.clone(), name, args, res, 0),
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
            let also = res.also.clone();
            let result = result_of(tc.id.clone(), name, args, res, ms);
            messages.push(tool_message(&tc.id, result.content.clone()));
            obs.event(AgentEvent::ToolFinished { result });
            for p in wrote.into_iter().chain(also) {
                note_write(&mut out.written, &p, obs);
            }
        }
        if cancelled {
            out.status = RunEndStatus::Cancelled;
            break;
        }
        if out.escalation.is_some() {
            out.status = RunEndStatus::Escalated;
            break;
        }
        if !out.overwrite.is_empty() {
            out.status = RunEndStatus::ManualEdits;
            break;
        }
    }
    out
}
