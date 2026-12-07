//! Agent runs in a project's chat: streaming, persistence, cancel, undo and the
//! Utility calls that name chats and revisions.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine;
use kiln_agent::{
    AgentEvent, CONTINUE_PROMPT, DesignDoc, FolderFs, KeepGuard, KeptEdit, Observer, ProjectFs,
    PromptInput, RunEndStatus, RunInput, RunLimits, RunOutcome, Scope, ToolSet, system_prompt,
};
use kiln_core::KilnError;
use kiln_projects::{HistoryState, Written, hash_bytes, write_atomic};
use kiln_providers::{
    CallOutcome, ChatRequest, Client, Content, ImageUrl, Message, Part, Role, ToolCall,
};
use kiln_store::{
    AgentRole, Attachment, ChatRow, CompactionRow, MessageRole, MessageRow, ModelRow, ProviderRow,
    RunEnd, RunRow, RunStatus, ToolCallRow, ToolStatus,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};
use tauri_specta::Event;

use super::projects::HistoryChange;
use super::providers::provider_config;
use super::roles::{
    Pin, Resolved, RouteRequest, plan_route, resolve_role, routing, store_chat_pin,
};
use super::usage::{CallContext, log_call};
use crate::projects_rt::{ProjectHistoryChanged, ProjectsRuntime};
use crate::state::{AppState, db_err, project_err};

/// Streamed to the Studio while a run is going.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ChatEvent {
    /// The user's message is saved and the run has begun.
    RunStarted { run: RunRow, message: MessageRow },
    /// A phase of the run begins: Vision reading images, the Design lead's
    /// plan, or the acting role doing the work.
    Phase {
        role: AgentRole,
        model: String,
        provider: String,
        /// "vision", "plan" or "act".
        step: String,
    },
    /// Live progress: text deltas, tool calls streaming in, files changing.
    Agent { event: AgentEvent },
    /// A finished assistant message, as saved.
    Message { message: MessageRow },
    /// A tool call row was added or updated.
    Tool { tool: ToolCallRow },
    #[serde(rename_all = "camelCase")]
    RunFinished {
        run: RunRow,
        history: Option<HistoryState>,
    },
    /// Auto-compaction began: the context passed the threshold.
    #[serde(rename_all = "camelCase")]
    Compacting { model: String, percent: f32 },
    /// Auto-compaction finished (or failed; the run goes on either way).
    Compacted {
        compaction: Option<CompactionRow>,
        error: Option<String>,
    },
    /// The Utility model named the chat or the run's revision.
    #[serde(rename_all = "camelCase")]
    Named {
        chat_title: Option<String>,
        revision_label: Option<String>,
    },
}

/// A chat as the Studio shows it. Tool results (what the model read) are left out.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    pub chat: ChatRow,
    pub messages: Vec<MessageRow>,
    pub tool_calls: Vec<ToolCallRow>,
    pub runs: Vec<RunRow>,
    /// The model a new message would use.
    pub model: Option<ModelRow>,
    /// Compactions in effect, oldest first.
    pub compactions: Vec<CompactionRow>,
}

fn run_key(project_id: &str) -> String {
    format!("run:{project_id}")
}

/// A selected element attached to a message.
#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SelectionRef {
    pub file: String,
    pub element_id: String,
    /// What the composer chip shows, e.g. `h1.title · index.html:14`.
    pub label: String,
    /// Set for an element the page's own script created: it has no source
    /// line, so the agent gets a selector and a snapshot instead (SM-2).
    #[serde(default)]
    pub runtime: Option<RuntimeNode>,
}

/// An element created at runtime, as the preview saw it.
#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeNode {
    /// A CSS selector that finds it in the live page.
    pub selector: String,
    /// Its outer HTML in the live page (cut by the preview).
    pub html: String,
    /// The nearest ancestor that does have source (`e12`), if any.
    pub anchor_id: Option<String>,
}

/// An image pasted or dropped into the composer.
#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ImageInput {
    pub name: String,
    /// `data:image/png;base64,…`
    pub data_url: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SendRequest {
    pub prompt: String,
    /// A role or model for this message; the chat's pin applies when None.
    #[serde(default)]
    pub pin: Option<Pin>,
    /// Keep `pin` for the rest of the chat (None goes back to Auto).
    #[serde(default)]
    pub keep_pin: bool,
    /// Plan with the Design lead, apply with the Editor. None follows the
    /// project, then Settings.
    #[serde(default)]
    pub plan_apply: Option<bool>,
    #[serde(default)]
    pub selection: Vec<SelectionRef>,
    #[serde(default)]
    pub images: Vec<ImageInput>,
    /// The Editor run this message escalates to the Design lead.
    #[serde(default)]
    pub escalated_from: Option<String>,
    /// The answer to a run that stopped before changing manual edits.
    #[serde(default)]
    pub manual_edits: Option<ManualEditsChoice>,
    /// Comments to address (requirements CM-3, CM-4).
    #[serde(default)]
    pub comments: Vec<CommentInput>,
}

/// A comment sent with a message, with what only the preview knows about its element.
#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CommentInput {
    pub id: String,
    /// Key computed styles of its (first) element.
    #[serde(default)]
    pub styles: Vec<(String, String)>,
    /// A screenshot of the element, `data:image/png;base64,…`.
    #[serde(default)]
    pub crop: Option<String>,
    /// For a time-pinned comment: frames just before, at and just after its time.
    #[serde(default)]
    pub frames: Vec<String>,
}

/// What to do about manual edits the agent wants to change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ManualEditsChoice {
    /// Let the agent change them (they stop being protected).
    Allow,
    /// The agent must work around them.
    Keep,
}

/// Manual edits still in their files, for the run's guard. Edits that are gone
/// (undone, or changed again) are forgotten.
fn keep_guard(
    store: &kiln_store::Store,
    project_id: &str,
    root: &Path,
    ask: bool,
) -> Option<KeepGuard> {
    let edits = store.manual_edits(project_id).ok()?;
    let mut gone = vec![];
    let mut keep = vec![];
    for e in edits {
        let present = kiln_preview::resolve_file(root, &e.file)
            .ok()
            .and_then(|(p, _)| std::fs::read_to_string(p).ok())
            .is_some_and(|t| t.contains(&e.snippet));
        if present {
            keep.push(KeptEdit {
                path: e.file,
                snippet: e.snippet,
                what: e.what,
            });
        } else {
            gone.push(e.what);
        }
    }
    if !gone.is_empty() {
        let _ = store.forget_manual_edits(project_id, Some(&gone));
    }
    (!keep.is_empty()).then_some(KeepGuard { edits: keep, ask })
}

const MAX_IMAGES: usize = 6;
const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
/// Longest element source sent for a selected element.
const MAX_ELEMENT_SOURCE: usize = 6000;

/// Decode a pasted image: (mime, bytes).
fn decode_image(data_url: &str) -> Result<(String, Vec<u8>), KilnError> {
    let rest = data_url
        .strip_prefix("data:")
        .ok_or_else(|| KilnError::Invalid("an attachment isn't an image".into()))?;
    let (mime, b64) = rest
        .split_once(";base64,")
        .ok_or_else(|| KilnError::Invalid("an attachment isn't an image".into()))?;
    if !matches!(
        mime,
        "image/png" | "image/jpeg" | "image/webp" | "image/gif"
    ) {
        return Err(KilnError::Invalid(format!(
            "{mime} images aren't supported; use PNG, JPEG, WebP or GIF"
        )));
    }
    if b64.len() > MAX_IMAGE_BYTES * 4 / 3 + 8 {
        return Err(KilnError::Invalid(format!(
            "an image is larger than {} MB",
            MAX_IMAGE_BYTES / 1024 / 1024
        )));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|_| KilnError::Invalid("an image couldn't be decoded".into()))?;
    Ok((mime.to_string(), bytes))
}

fn image_ext(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        _ => "png",
    }
}

/// The user's text plus a section with each selected element's source.
pub(crate) fn with_selection(prompt: &str, root: &Path, selection: &[SelectionRef]) -> String {
    if selection.is_empty() {
        return prompt.to_string();
    }
    let mut s = format!(
        "{prompt}\n\n## Selected elements\nThe request is about {} selected in the preview. Change these, not the rest of the page.\n",
        if selection.len() == 1 {
            "this element".to_string()
        } else {
            format!("these {} elements", selection.len())
        }
    );
    for sel in selection {
        if let Some(rt) = &sel.runtime {
            s.push_str(&runtime_section(root, sel, rt));
            continue;
        }
        match kiln_preview::element_source(root, &sel.file, &sel.element_id, MAX_ELEMENT_SOURCE) {
            Ok((line, html)) => {
                s.push_str(&format!(
                    "\n`{}` in {}, line {line}:\n```html\n{html}\n```\n",
                    sel.label.split(" · ").next().unwrap_or(&sel.label),
                    sel.file
                ));
            }
            Err(_) => s.push_str(&format!(
                "\n`{}` (its source couldn't be found)\n",
                sel.label
            )),
        }
    }
    s
}

/// Most comments in one message.
const MAX_COMMENTS: usize = 30;
/// Longest element source sent for a commented element.
const MAX_COMMENT_SOURCE: usize = 4000;

/// The comments section of the message (requirements CM-4, CM-5): each comment
/// with its file and lines, element HTML, ancestors, key computed styles, id,
/// and the number of its screenshot when one is attached.
pub(crate) fn with_comments(
    root: &Path,
    comments: &[super::comments::ForAgent],
    styles: &HashMap<&str, &[(String, String)]>,
    shots: &HashMap<&str, Vec<usize>>,
    use_tools: bool,
) -> String {
    let n = comments.len();
    let mut s = format!(
        "\n\n## Comments\nThe user left {} on elements in the preview. Address {}. \
Change only the commented elements unless a comment asks for more.{}\n",
        if n == 1 {
            "a comment".to_string()
        } else {
            format!("{n} comments")
        },
        if n == 1 { "it" } else { "each one" },
        if use_tools {
            " When you are done, call report_comments with every comment's number and whether it is resolved."
        } else {
            ""
        }
    );
    for c in comments {
        let row = &c.row;
        let first = c.targets.iter().find(|t| t.element_id.is_some());
        let lines = match first.and_then(|t| t.line.zip(t.end_line)) {
            Some((a, b)) if a == b => format!(", line {a}"),
            Some((a, b)) => format!(", lines {a}–{b}"),
            None => String::new(),
        };
        s.push_str(&format!("\n### Comment {} · {}{lines}\n", row.n, row.file));
        for l in row.body.lines() {
            s.push_str(&format!("> {l}\n"));
        }
        if let Some(q) = &row.quote {
            s.push_str(&format!("It is about this text in the element: \"{q}\"\n"));
        }
        let motion = super::comments::motion_of(row);
        if let Some(m) = &motion {
            s.push_str(&format!(
                "It is pinned to {:.2}s on the animation track `{}` (`{}`, scene `{}`) in motion.json. \
Change that track with read_motion and write_motion; its current spec:\n",
                m.at, m.track_id, m.selector, m.scene_id
            ));
            match motion_track_json(root, &m.track_id) {
                Some(t) => s.push_str(&format!("```json\n{t}\n```\n")),
                None => s.push_str("(the track couldn't be read)\n"),
            }
        }
        if c.targets.len() > 1 {
            s.push_str(&format!("It applies to {} elements:\n", c.targets.len()));
        }
        for t in &c.targets {
            if let Some(rt) = &t.runtime {
                s.push_str(&format!(
                    "`{}` was created at runtime by the page's script (no line in the HTML). CSS selector: `{}`. Its current HTML:\n```html\n{}\n```\nChange the script or stylesheet that produces it.\n",
                    t.label, rt.selector, rt.html
                ));
                continue;
            }
            let Some(id) = &t.element_id else { continue };
            let parents = kiln_preview::element_parents(root, &row.file, id).unwrap_or_default();
            s.push_str(&format!(
                "`{}` (element {id}){}:\n",
                t.label,
                if parents.is_empty() {
                    String::new()
                } else {
                    format!(", inside `{parents}`")
                }
            ));
            match kiln_preview::element_source(root, &row.file, id, MAX_COMMENT_SOURCE) {
                Ok((_, html)) => s.push_str(&format!("```html\n{html}\n```\n")),
                Err(_) => s.push_str("(its source couldn't be read)\n"),
            }
        }
        if let Some(st) = styles.get(row.id.as_str()).filter(|st| !st.is_empty()) {
            let list: Vec<String> = st
                .iter()
                .take(30)
                .map(|(k, v)| {
                    format!(
                        "{}: {}",
                        k.chars().take(40).collect::<String>(),
                        v.chars().take(160).collect::<String>()
                    )
                })
                .collect();
            s.push_str(&format!("Computed styles: {}\n", list.join("; ")));
        }
        match (shots.get(row.id.as_str()), &motion) {
            (Some(nums), Some(m)) if !nums.is_empty() => s.push_str(&format!(
                "Frames of the page around {:.2}s are attached (images {}), in time order.\n",
                m.at,
                nums.iter()
                    .map(|n| n.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
            (Some(nums), None) if !nums.is_empty() => s.push_str(&format!(
                "A screenshot of the element is attached (image {}).\n",
                nums[0]
            )),
            _ => {}
        }
    }
    s
}

/// One track of motion.json, pretty-printed (for a time-pinned comment).
fn motion_track_json(root: &Path, track_id: &str) -> Option<String> {
    let text = std::fs::read_to_string(root.join(kiln_motion::SPEC_FILE)).ok()?;
    let spec: serde_json::Value = serde_json::from_str(&text).ok()?;
    let track = spec
        .get("scenes")?
        .as_array()?
        .iter()
        .filter_map(|s| s.get("tracks")?.as_array())
        .flatten()
        .find(|t| t.get("id").and_then(|i| i.as_str()) == Some(track_id))?;
    let out = serde_json::to_string_pretty(track).ok()?;
    Some(out.chars().take(MAX_COMMENT_SOURCE).collect())
}

/// Longest runtime snapshot passed on (the preview already cuts it).
const MAX_RUNTIME_HTML: usize = 4_000;

fn runtime_section(root: &Path, sel: &SelectionRef, rt: &RuntimeNode) -> String {
    let name = sel.label.split(" · ").next().unwrap_or(&sel.label);
    let mut html: String = rt.html.chars().take(MAX_RUNTIME_HTML).collect();
    if html.len() < rt.html.len() {
        html.push_str("\n…");
    }
    let anchor = rt
        .anchor_id
        .as_deref()
        .and_then(|a| kiln_preview::element_source(root, &sel.file, a, 600).ok())
        .map(|(line, src)| {
            let first = src.lines().next().unwrap_or_default().to_string();
            format!(" It sits inside `{first}` ({}, line {line}).", sel.file)
        })
        .unwrap_or_default();
    format!(
        "\n`{name}` on {} was created at runtime by the page's own JavaScript, so it has no line in the HTML.{anchor} \
CSS selector in the live page: `{}`. Its current HTML:\n```html\n{html}\n```\n\
To change it, change the script or template that creates it (or style it from the stylesheet).\n",
        sel.file, rt.selector
    )
}

const VISION_SYSTEM: &str = "You describe images for a web designer who can't see them. \
Cover layout, colours (with hex values when you can tell), typography, content and copy, and notable details. \
If the user's request says what to look for, focus on that. Be concise and concrete; use short bullet points.";

/// Opens the summary that stands in for compacted messages.
pub(crate) const SUMMARY_HEADER: &str =
    "Summary of the earlier conversation (older messages were compacted to save context):";

/// Rebuild the conversation for the model from saved messages. Tool calls
/// without results (an interrupted run) are dropped so the history stays valid.
/// A Vision description is folded into the user message it describes; earlier
/// images aren't sent again. Compacted messages are left out and `summary`
/// goes first instead.
pub(crate) fn history(messages: &[MessageRow], summary: Option<&str>) -> Vec<Message> {
    let messages: Vec<&MessageRow> = messages
        .iter()
        .filter(|m| m.compacted_by.is_none())
        .collect();
    let answered: std::collections::HashSet<&str> = messages
        .iter()
        .filter_map(|m| m.tool_call_id.as_deref())
        .collect();
    let mut out: Vec<Message> = Vec::with_capacity(messages.len() + 1);
    if let Some(s) = summary {
        out.push(Message::user(format!("{SUMMARY_HEADER}\n\n{s}")));
    }
    let mut open: std::collections::HashSet<String> = Default::default();
    let mut last_user: Option<usize> = None;
    for m in messages {
        match m.role {
            MessageRole::User => {
                let mut text = m.text.clone();
                if !m.attachments.is_empty() {
                    let n = m.attachments.len();
                    text.push_str(&format!(
                        "\n\n[{n} image{} attached]",
                        if n == 1 { "" } else { "s" }
                    ));
                }
                last_user = Some(out.len());
                out.push(Message::user(text));
            }
            MessageRole::Assistant if m.agent_role == Some(AgentRole::Vision) => {
                if let Some(i) = last_user
                    && let Some(Content::Text(t)) = &mut out[i].content
                {
                    t.push_str("\n\nWhat the images show (from the Vision model):\n");
                    t.push_str(&m.text);
                }
            }
            MessageRole::Assistant => {
                let calls: Vec<ToolCall> =
                    serde_json::from_str::<Vec<ToolCall>>(&m.tool_calls_json)
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|c| answered.contains(c.id.as_str()))
                        .collect();
                if m.text.is_empty() && calls.is_empty() {
                    continue;
                }
                open = calls.iter().map(|c| c.id.clone()).collect();
                out.push(Message {
                    role: Role::Assistant,
                    content: (!m.text.is_empty() || calls.is_empty())
                        .then(|| Content::Text(m.text.clone())),
                    tool_calls: calls,
                    tool_call_id: None,
                    reasoning_items: vec![],
                });
            }
            MessageRole::Tool => {
                if let Some(id) = &m.tool_call_id
                    && open.remove(id)
                {
                    out.push(Message {
                        role: Role::Tool,
                        content: Some(Content::Text(m.text.clone())),
                        tool_calls: vec![],
                        tool_call_id: Some(id.clone()),
                        reasoning_items: vec![],
                    });
                }
            }
        }
    }
    out
}

pub(crate) fn design_doc(lib: &kiln_projects::Library, id: Option<&str>) -> Option<DesignDoc> {
    let id = id?;
    let ds = lib.design_system(id)?;
    Some(DesignDoc {
        name: ds.name,
        guide: lib.design_file(id, "DESIGN.md").unwrap_or_default(),
        tokens: lib.design_file(id, "tokens.css").unwrap_or_default(),
    })
}

/// Saves the run as it happens and forwards progress to the Studio.
struct Persist<'a> {
    state: &'a AppState,
    chan: &'a Channel<ChatEvent>,
    project_id: String,
    chat_id: String,
    run_id: String,
    role: AgentRole,
    model: ModelRow,
    provider: ProviderRow,
    last_message: Option<String>,
    tools: HashMap<String, ToolCallRow>,
    /// Our estimate of the request in flight, to calibrate against the
    /// provider's count.
    estimate: Option<u32>,
}

impl Persist<'_> {
    fn send(&self, ev: ChatEvent) {
        let _ = self.chan.send(ev);
    }

    fn save_message(&mut self, mut m: MessageRow) -> Option<MessageRow> {
        match self.state.store().insert_message(&mut m) {
            Ok(()) => Some(m),
            Err(e) => {
                tracing::warn!(error = %e, "couldn't save message");
                None
            }
        }
    }
}

impl Observer for Persist<'_> {
    fn event(&mut self, ev: AgentEvent) {
        match ev {
            AgentEvent::AssistantMessage {
                text,
                reasoning,
                tool_calls,
                ..
            } => {
                let mut m = MessageRow::new(
                    &self.chat_id,
                    Some(&self.run_id),
                    MessageRole::Assistant,
                    &text,
                );
                m.reasoning = reasoning;
                m.tool_calls_json =
                    serde_json::to_string(&tool_calls).unwrap_or_else(|_| "[]".into());
                m.model = Some(self.model.name.clone());
                m.agent_role = Some(self.role);
                if let Some(m) = self.save_message(m) {
                    self.last_message = Some(m.id.clone());
                    self.send(ChatEvent::Message { message: m });
                }
            }
            AgentEvent::ToolStarted {
                call_id,
                name,
                path,
            } => {
                let row = ToolCallRow {
                    id: kiln_store::new_id(),
                    run_id: self.run_id.clone(),
                    message_id: self.last_message.clone().unwrap_or_default(),
                    call_id: call_id.clone(),
                    name,
                    args: String::new(),
                    status: ToolStatus::Running,
                    summary: String::new(),
                    path,
                    added: 0,
                    removed: 0,
                    ms: 0,
                    created_at: kiln_store::now_ms(),
                };
                if let Err(e) = self.state.store().insert_tool_call(&row) {
                    tracing::warn!(error = %e, "couldn't save tool call");
                }
                self.tools.insert(call_id, row.clone());
                self.send(ChatEvent::Tool { tool: row });
            }
            AgentEvent::ToolFinished { result } => {
                let mut row = match self.tools.remove(&result.call_id) {
                    Some(r) => r,
                    // Skipped after a cancel: it never started.
                    None => {
                        let r = ToolCallRow {
                            id: kiln_store::new_id(),
                            run_id: self.run_id.clone(),
                            message_id: self.last_message.clone().unwrap_or_default(),
                            call_id: result.call_id.clone(),
                            name: result.name.clone(),
                            args: String::new(),
                            status: ToolStatus::Running,
                            summary: String::new(),
                            path: result.path.clone(),
                            added: 0,
                            removed: 0,
                            ms: 0,
                            created_at: kiln_store::now_ms(),
                        };
                        let _ = self.state.store().insert_tool_call(&r);
                        r
                    }
                };
                row.args = result.args.clone();
                row.status = if result.ok {
                    ToolStatus::Ok
                } else {
                    ToolStatus::Error
                };
                row.summary = result.summary.clone();
                row.path = result.path.clone().or(row.path);
                row.added = result.added;
                row.removed = result.removed;
                row.ms = result.ms;
                if let Err(e) = self.state.store().update_tool_call(&row) {
                    tracing::warn!(error = %e, "couldn't update tool call");
                }
                // Artifact writes have no tool message: the model never called a tool.
                if !result.call_id.starts_with("artifact_") {
                    let mut m = MessageRow::new(
                        &self.chat_id,
                        Some(&self.run_id),
                        MessageRole::Tool,
                        &result.content,
                    );
                    m.tool_call_id = Some(result.call_id.clone());
                    self.save_message(m);
                }
                self.send(ChatEvent::Tool { tool: row });
            }
            other => self.send(ChatEvent::Agent { event: other }),
        }
    }

    fn request(&mut self, req: &ChatRequest) {
        self.estimate = Some(super::context::estimate_request(
            req,
            kiln_tokens::Family::of(&self.model.name),
        ));
    }

    fn call(&mut self, _step: u32, out: &CallOutcome) {
        if let Some(est) = self.estimate.take()
            && out.error.is_none()
            && !out.record.estimated
        {
            super::context::calibrate(
                self.state,
                &self.chat_id,
                &self.model.name,
                est,
                out.record.usage.prompt_tokens,
            );
        }
        if let Err(e) = log_call(
            self.state,
            &self.provider,
            Some(&self.model),
            &self.model.name,
            "agent",
            out,
            Some(CallContext {
                chat_id: Some(self.chat_id.clone()),
                project_id: Some(self.project_id.clone()),
                run_id: Some(self.run_id.clone()),
                role: Some(self.role.as_str().into()),
            }),
        ) {
            tracing::warn!(error = %e, "couldn't log usage");
        }
    }
}

/// First words of the prompt, for when the Utility model isn't available.
fn fallback_label(prompt: &str) -> String {
    let words: Vec<&str> = prompt.split_whitespace().take(6).collect();
    let mut s = words.join(" ");
    if prompt.split_whitespace().count() > 6 {
        s.push('…');
    }
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => "Agent run".into(),
    }
}

/// One short line from a Utility reply: no quotes, no trailing period.
fn clean_phrase(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    let line = line.trim_start_matches(|c: char| c == '#' || c.is_whitespace());
    let line = ["Title:", "Label:", "**Title:**", "**Label:**"]
        .iter()
        .find_map(|p| line.strip_prefix(p))
        .unwrap_or(line)
        .trim()
        .trim_matches(|c: char| matches!(c, '"' | '\'' | '“' | '”' | '*' | '`'))
        .trim_end_matches('.')
        .trim();
    if line.is_empty() {
        return None;
    }
    Some(line.chars().take(60).collect())
}

/// A short Utility call (titles, labels). Logged like any other call.
async fn utility(
    state: &AppState,
    model: &ModelRow,
    provider: &ProviderRow,
    purpose: &str,
    prompt: String,
    ctx: CallContext,
) -> Option<String> {
    let client = Client::new(provider_config(state, provider).ok()?).ok()?;
    let req = ChatRequest {
        model: model.name.clone(),
        messages: vec![Message::user(prompt)],
        max_output: Some(model.max_output.map_or(60, |m| m.min(60))),
        token_param: model.token_param,
        stream_usage: model.stream_usage != Some(false),
        api: model.api(),
        api_fallback: model.api_override.is_none(),
        ..Default::default()
    };
    let cancel = tokio_util::sync::CancellationToken::new();
    let out = client.chat(&req, &cancel, &mut |_| {}).await;
    if let Err(e) = log_call(
        state,
        provider,
        Some(model),
        &model.name,
        purpose,
        &out,
        Some(ctx),
    ) {
        tracing::warn!(error = %e, "couldn't log usage");
    }
    if out.error.is_some() {
        return None;
    }
    clean_phrase(&out.completion.text)
}

/// Writes from the agent: under the project lock, and noted as Kiln's own so
/// the folder watcher doesn't report them as outside edits.
fn agent_fs(root: &Path, lock: Arc<std::sync::Mutex<()>>, rt: Arc<ProjectsRuntime>) -> FolderFs {
    FolderFs::with_writer(root.to_path_buf(), move |abs, text| {
        let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
        write_atomic(abs, text.as_bytes())?;
        rt.note_written(&[Written {
            path: abs.to_path_buf(),
            hash: Some(hash_bytes(text.as_bytes())),
        }]);
        Ok(())
    })
}

/// A request for one phase of a run.
#[allow(clippy::too_many_arguments)]
fn run_input(
    system: String,
    history: Vec<Message>,
    prompt: Message,
    model: &ModelRow,
    use_tools: bool,
    tool_set: ToolSet,
    scope: Option<Scope>,
    limits: RunLimits,
) -> RunInput {
    RunInput {
        system,
        history,
        prompt,
        model: model.name.clone(),
        token_param: model.token_param,
        max_output: model.max_output,
        temperature: None,
        stream_usage: model.stream_usage != Some(false),
        api: model.api(),
        api_fallback: model.api_override.is_none(),
        use_tools,
        tool_set,
        scope,
        keep: None,
        comments: false,
        limits,
    }
}

/// Totals over the phases of a run.
fn merge(total: &mut RunOutcome, phase: RunOutcome) {
    total.steps += phase.steps;
    total.prompt_tokens += phase.prompt_tokens;
    total.completion_tokens += phase.completion_tokens;
    for w in phase.written {
        if !total.written.contains(&w) {
            total.written.push(w);
        }
    }
    total.status = phase.status;
    total.error = phase.error;
    total.limit_reason = phase.limit_reason;
    total.escalation = phase.escalation;
    total.overwrite = phase.overwrite;
    total.comment_reports.extend(phase.comment_reports);
    if !phase.final_text.is_empty() {
        total.final_text = phase.final_text;
    }
}

fn client_for(state: &AppState, r: &Resolved) -> Result<Client, KilnError> {
    Client::new(provider_config(state, &r.provider)?).map_err(|e| KilnError::Invalid(e.to_string()))
}

/// Send a message to the project's agent and stream the run on `on_event`.
/// Routing picks the role (or the composer pinned one); images go through the
/// Vision model when the acting model can't read them; with plan-then-apply the
/// Design lead plans and the Editor applies. Returns the finished run.
#[tauri::command]
#[specta::specta]
pub async fn agent_send(
    app: AppHandle,
    state: State<'_, AppState>,
    rt: State<'_, Arc<ProjectsRuntime>>,
    project_id: String,
    request: SendRequest,
    on_event: Channel<ChatEvent>,
) -> Result<RunRow, KilnError> {
    let mut prompt = request.prompt.trim().to_string();
    if prompt.is_empty() && !request.comments.is_empty() {
        prompt = format!(
            "Address {}.",
            if request.comments.len() == 1 {
                "this comment"
            } else {
                "these comments"
            }
        );
    }
    if prompt.is_empty() {
        return Err(KilnError::Invalid("write a message first".into()));
    }
    if request.comments.len() > MAX_COMMENTS {
        return Err(KilnError::Invalid(format!(
            "send at most {MAX_COMMENTS} comments at a time"
        )));
    }
    // Element screenshots: only sent to a model that reads images.
    let crops: Vec<Vec<String>> = request
        .comments
        .iter()
        .map(|c| {
            c.crop
                .iter()
                .chain(c.frames.iter().take(3))
                .filter(|u| decode_image(u).is_ok())
                .cloned()
                .collect()
        })
        .collect();
    if prompt.len() > 100_000 {
        return Err(KilnError::Invalid("the message is too long".into()));
    }
    if request.images.len() > MAX_IMAGES {
        return Err(KilnError::Invalid(format!(
            "attach at most {MAX_IMAGES} images"
        )));
    }
    let images: Vec<(String, String, Vec<u8>)> = request
        .images
        .iter()
        .map(|i| decode_image(&i.data_url).map(|(mime, bytes)| (i.name.clone(), mime, bytes)))
        .collect::<Result<_, _>>()?;
    let project = state.store().project(&project_id).map_err(db_err)?;
    let root = PathBuf::from(&project.root);
    if !root.is_dir() {
        return Err(KilnError::NotFound("the project folder".into()));
    }
    if state
        .store()
        .active_run(&project_id)
        .map_err(db_err)?
        .is_some()
    {
        return Err(KilnError::Conflict(
            "the agent is already working on this project".into(),
        ));
    }

    // Routing: which role, which model, and the sub-steps.
    let (plan, routing, project_plan, chat, prior) = {
        let store = state.store();
        let chat = store.ensure_chat(&project_id).map_err(db_err)?;
        if request.keep_pin {
            store_chat_pin(&store, &chat.id, request.pin.as_ref())?;
        }
        let plan = plan_route(
            &store,
            &project_id,
            &RouteRequest {
                text: prompt.clone(),
                selected: request.selection.len() as u32,
                comments: request.comments.len() as u32,
                motion_comments: request
                    .comments
                    .iter()
                    .filter(|c| store.comment(&c.id).is_ok_and(|r| r.motion.is_some()))
                    .count() as u32,
                images: images.len() as u32,
                pin: request.pin.clone(),
                escalated: request.escalated_from.is_some(),
            },
        )?;
        let prior = store.list_messages(&chat.id).map_err(db_err)?;
        (
            plan,
            routing(&store)?,
            super::roles::project_plan_apply(&store, &project_id)?,
            chat,
            prior,
        )
    };
    let Some(acting) = plan.acting else {
        return Err(KilnError::Invalid(
            "choose a default model in Settings → Models first".into(),
        ));
    };
    let route = plan.routed.route.clone();
    let plan_apply = route.role == AgentRole::Lead
        && acting.source != super::roles::RoleSource::Pinned
        && request.escalated_from.is_none()
        && request
            .plan_apply
            .or(project_plan)
            .unwrap_or(routing.plan_apply);
    // The Editor that applies the plan (only when it's a different model).
    let applier = if plan_apply {
        let store = state.store();
        resolve_role(&store, Some(&project_id), AgentRole::Editor)?
    } else {
        None
    };
    let first_message = !prior.iter().any(|m| m.role == MessageRole::User);

    // Auto-compact when the next request passes the threshold (CX-5). A
    // failed compaction is reported and the run goes on with the full history.
    let settings = super::context::agent_settings_of(&state.store())?;
    let mut prior = prior;
    let ctx_req = super::context::ContextRequest {
        text: prompt.clone(),
        selection: request.selection.clone(),
        images: images.len() as u32,
        pin: request.pin.clone(),
        escalated: request.escalated_from.is_some(),
    };
    if let Some(ctx) = super::context::Ctx::load(&state, &project_id, &ctx_req)? {
        let summary = super::context::active_summary(&state.store(), &chat.id)?;
        if let Some(percent) = super::context::needs_compaction(
            &ctx,
            &prior,
            summary.as_ref().map(|c| c.summary.as_str()),
            &prompt,
            ctx.attachments(&ctx_req),
        ) {
            let model = resolve_role(&state.store(), Some(&project_id), AgentRole::Utility)?
                .map_or_else(|| acting.model.name.clone(), |r| r.model.name);
            let _ = on_event.send(ChatEvent::Compacting { model, percent });
            let (compaction, error) = match super::context::compact(&state, &project_id, true).await
            {
                Ok(c) => (Some(c), None),
                Err(e) => {
                    tracing::warn!(error = %e, "auto-compaction failed");
                    (None, Some(e.to_string()))
                }
            };
            let _ = on_event.send(ChatEvent::Compacted { compaction, error });
            prior = state.store().list_messages(&chat.id).map_err(db_err)?;
        }
    }
    let summary = super::context::active_summary(&state.store(), &chat.id)?;

    // Anything typed in the code view so far becomes its own revision; the run
    // starts from there.
    rt.flush(&project_id);
    state
        .workspace
        .snapshot(
            state.db(),
            &project_id,
            kiln_store::RevisionSource::External,
            "Unsaved changes",
        )
        .map_err(project_err)?;
    let base = state
        .store()
        .project(&project_id)
        .map_err(db_err)?
        .head_revision_id;

    let mut run = RunRow::new(
        &project_id,
        &chat.id,
        Some(acting.model.id.clone()),
        &acting.model.name,
        &acting.provider.name,
    );
    run.base_revision_id = base.clone();
    run.role = route.role;
    run.route_reason = Some(if plan_apply {
        format!(
            "{} · plan with Design lead, apply with Editor",
            route.reason
        )
    } else {
        route.reason.clone()
    });
    let mut user = MessageRow::new(&chat.id, Some(&run.id), MessageRole::User, &prompt);
    let mut notes = vec![];
    if request.escalated_from.is_some() {
        notes.push("Escalated from the Editor".to_string());
    }
    if !request.selection.is_empty() {
        notes.push(format!(
            "Selected: {}",
            request
                .selection
                .iter()
                .map(|s| s.label.as_str())
                .collect::<Vec<_>>()
                .join(" | ")
        ));
    }
    // Comments: found again in the current files and marked as sent.
    let sent_comments = if request.comments.is_empty() {
        vec![]
    } else {
        let ids: Vec<String> = request.comments.iter().map(|c| c.id.clone()).collect();
        super::comments::take_for_run(&state.store(), &project_id, &root, &ids, &run.id)?
    };
    if !sent_comments.is_empty() {
        notes.push(format!(
            "Comments: {}",
            sent_comments
                .iter()
                .map(|c| format!("#{}", c.row.n))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    user.notice = (!notes.is_empty()).then(|| notes.join("\n"));
    // Save attached images in app data.
    if !images.is_empty() {
        let dir = state.data_dir.join("attachments");
        std::fs::create_dir_all(&dir).map_err(|e| KilnError::Internal(e.to_string()))?;
        for (i, (name, mime, bytes)) in images.iter().enumerate() {
            let file = format!("{}-{i}.{}", user.id, image_ext(mime));
            std::fs::write(dir.join(&file), bytes)
                .map_err(|e| KilnError::Internal(e.to_string()))?;
            user.attachments.push(Attachment {
                name: name.chars().take(120).collect(),
                mime: mime.clone(),
                size: bytes.len() as u32,
                file,
            });
        }
    }
    {
        let store = state.store();
        store.insert_run(&run).map_err(db_err)?;
        store.insert_message(&mut user).map_err(db_err)?;
    }
    let _ = on_event.send(ChatEvent::RunStarted {
        run: run.clone(),
        message: user,
    });
    tracing::info!(
        run = %run.id, project = %project_id, role = route.role.as_str(), reason = %route.reason,
        model = %acting.model.name, plan_apply, images = images.len(), selected = request.selection.len(),
        "agent run started"
    );

    let fs = agent_fs(
        &root,
        state.workspace.project_lock(&project_id),
        rt.inner().clone(),
    );
    let design = design_doc(
        state.workspace.library(),
        project.design_system_id.as_deref(),
    );
    let extras = super::library::prompt_extras(&state, &project);
    let limits = settings.limits();
    let keep = match request.manual_edits {
        Some(ManualEditsChoice::Allow) => {
            let _ = state.store().forget_manual_edits(&project_id, None);
            None
        }
        Some(ManualEditsChoice::Keep) => keep_guard(&state.store(), &project_id, &root, false),
        None if settings.ask_before_overwrite => {
            keep_guard(&state.store(), &project_id, &root, true)
        }
        None => None,
    };
    let mut text_for_model = with_selection(&prompt, &root, &request.selection);
    // Screenshots go along only when the acting model reads images (CM-4).
    let crop_urls: Vec<String> = if acting.model.vision() == Some(true) {
        crops.iter().flatten().cloned().collect()
    } else {
        vec![]
    };
    if !sent_comments.is_empty() {
        let styles: HashMap<&str, &[(String, String)]> = request
            .comments
            .iter()
            .map(|c| (c.id.as_str(), c.styles.as_slice()))
            .collect();
        let mut shot = 0;
        let shots: HashMap<&str, Vec<usize>> = request
            .comments
            .iter()
            .zip(&crops)
            .filter(|(_, c)| !c.is_empty() && !crop_urls.is_empty())
            .map(|(c, imgs)| {
                let nums = imgs
                    .iter()
                    .map(|_| {
                        shot += 1;
                        shot
                    })
                    .collect();
                (c.id.as_str(), nums)
            })
            .collect();
        text_for_model.push_str(&with_comments(
            &root,
            &sent_comments,
            &styles,
            &shots,
            acting.model.tools() != Some(false),
        ));
    }
    if let Some(from) = &request.escalated_from {
        let reason = state
            .store()
            .run(from)
            .ok()
            .and_then(|r| r.escalation)
            .unwrap_or_default();
        text_for_model = format!(
            "The Editor stopped on this request because it needs more than a small edit. {reason}\nTake it over with the full scope it needs.\n\n{text_for_model}"
        );
    }
    let data_urls: Vec<String> = request.images.iter().map(|i| i.data_url.clone()).collect();
    let image_msg = |text: String, urls: &[String]| -> Message {
        if urls.is_empty() {
            return Message::user(text);
        }
        let mut parts = vec![Part::Text { text }];
        parts.extend(urls.iter().map(|u| Part::ImageUrl {
            image_url: ImageUrl {
                url: u.clone(),
                detail: None,
            },
        }));
        Message {
            role: Role::User,
            content: Some(Content::Parts(parts)),
            tool_calls: vec![],
            tool_call_id: None,
            reasoning_items: vec![],
        }
    };
    let with_images = |text: String| -> Message {
        let mut parts = vec![Part::Text { text }];
        parts.extend(data_urls.iter().map(|u| Part::ImageUrl {
            image_url: ImageUrl {
                url: u.clone(),
                detail: None,
            },
        }));
        Message {
            role: Role::User,
            content: Some(Content::Parts(parts)),
            tool_calls: vec![],
            tool_call_id: None,
            reasoning_items: vec![],
        }
    };

    let cancel = state.begin(&run_key(&project_id));
    let mut persist = Persist {
        state: &state,
        chan: &on_event,
        project_id: project_id.clone(),
        chat_id: chat.id.clone(),
        run_id: run.id.clone(),
        role: route.role,
        model: acting.model.clone(),
        provider: acting.provider.clone(),
        last_message: None,
        tools: HashMap::new(),
        estimate: None,
    };
    let mut total = RunOutcome {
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
    let history_msgs = history(&prior, summary.as_ref().map(|c| c.summary.as_str()));
    let phase_event = |r: &Resolved, role: AgentRole, step: &str| {
        let _ = on_event.send(ChatEvent::Phase {
            role,
            model: r.model.name.clone(),
            provider: r.provider.name.clone(),
            step: step.into(),
        });
    };

    'phases: {
        // 1. Vision reads the images when the acting model can't.
        let mut acting_text = text_for_model.clone();
        let mut send_images = !images.is_empty();
        if let Some(v) = &plan.vision {
            phase_event(v, AgentRole::Vision, "vision");
            persist.role = AgentRole::Vision;
            persist.model = v.model.clone();
            persist.provider = v.provider.clone();
            let client = match client_for(&state, v) {
                Ok(c) => c,
                Err(e) => {
                    total.status = RunEndStatus::Error;
                    total.error = Some(format!("Vision: {e}"));
                    break 'phases;
                }
            };
            let input = run_input(
                VISION_SYSTEM.into(),
                vec![],
                with_images(format!("The user's request: {prompt}")),
                &v.model,
                false,
                ToolSet::None,
                None,
                limits,
            );
            let out = kiln_agent::run(&client, &fs, None, input, &cancel, &mut persist).await;
            let description = out.final_text.clone();
            let ok = out.status == RunEndStatus::Done;
            merge(&mut total, out);
            if !ok {
                break 'phases;
            }
            acting_text
                .push_str("\n\nWhat the attached images show (described by the Vision model):\n");
            acting_text.push_str(&description);
            send_images = false;
        } else if plan.routed.vision_missing {
            let n = images.len();
            acting_text.push_str(&format!(
                "\n\n[{n} image{} attached, but no available model can read images.]",
                if n == 1 { "" } else { "s" }
            ));
            send_images = false;
        }

        // 2. Plan with the Design lead.
        let mut actor = acting.clone();
        let mut actor_role = route.role;
        let mut scope = (route.role == AgentRole::Editor && routing.escalate).then_some(Scope {
            max_files: routing.editor_max_files,
            max_lines: routing.editor_max_lines,
        });
        if plan_apply {
            phase_event(&acting, AgentRole::Lead, "plan");
            persist.role = AgentRole::Lead;
            persist.model = acting.model.clone();
            persist.provider = acting.provider.clone();
            let client = match client_for(&state, &acting) {
                Ok(c) => c,
                Err(e) => {
                    total.status = RunEndStatus::Error;
                    total.error = Some(e.to_string());
                    break 'phases;
                }
            };
            let files = fs.list().unwrap_or_default();
            let system = system_prompt(&PromptInput {
                project_name: &project.name,
                kind: extras.kind,
                design_system: design.as_ref().map(|d| d.name.as_str()),
                files: &files,
                use_tools: acting.model.tools() != Some(false),
                role: AgentRole::Lead,
                plan_only: true,
                skill: extras.skill(),
                craft: &extras.craft,
                deck: extras.deck,
            });
            let mut urls = if send_images && acting.model.vision() == Some(true) {
                data_urls.clone()
            } else {
                vec![]
            };
            urls.extend(crop_urls.iter().cloned());
            let msg = image_msg(acting_text.clone(), &urls);
            let input = run_input(
                system,
                history_msgs.clone(),
                msg,
                &acting.model,
                acting.model.tools() != Some(false),
                ToolSet::ReadOnly,
                None,
                limits,
            );
            let out =
                kiln_agent::run(&client, &fs, design.as_ref(), input, &cancel, &mut persist).await;
            let plan_text = out.final_text.trim().to_string();
            let ok = out.status == RunEndStatus::Done && !plan_text.is_empty();
            merge(&mut total, out);
            if !ok {
                break 'phases;
            }
            acting_text = format!(
                "{acting_text}\n\n## Plan from the Design lead\n{plan_text}\n\nCarry out this plan step by step."
            );
            if let Some(ed) = &applier {
                actor = ed.clone();
            }
            actor_role = AgentRole::Editor;
            scope = None;
            let _ = state.store().set_run_role(
                &run.id,
                AgentRole::Editor,
                Some(&actor.model.id),
                &actor.model.name,
                &actor.provider.name,
            );
        }

        // 3. The acting role does the work.
        phase_event(&actor, actor_role, "act");
        persist.role = actor_role;
        persist.model = actor.model.clone();
        persist.provider = actor.provider.clone();
        let client = match client_for(&state, &actor) {
            Ok(c) => c,
            Err(e) => {
                total.status = RunEndStatus::Error;
                total.error = Some(e.to_string());
                break 'phases;
            }
        };
        let use_tools = actor.model.tools() != Some(false);
        let files = fs.list().unwrap_or_default();
        let system = system_prompt(&PromptInput {
            project_name: &project.name,
            kind: extras.kind,
            design_system: design.as_ref().map(|d| d.name.as_str()),
            files: &files,
            use_tools,
            role: actor_role,
            plan_only: false,
            skill: extras.skill(),
            craft: &extras.craft,
            deck: extras.deck,
        });
        let mut urls = if send_images && actor.model.vision() != Some(false) {
            data_urls.clone()
        } else {
            vec![]
        };
        if actor.model.vision() == Some(true) {
            urls.extend(crop_urls.iter().cloned());
        }
        let msg = image_msg(acting_text, &urls);
        // The plan phase's own messages aren't replayed: the Editor gets the
        // plan in its prompt.
        let mut input = run_input(
            system,
            history_msgs,
            msg,
            &actor.model,
            use_tools,
            ToolSet::Full,
            scope.filter(|_| use_tools),
            limits,
        );
        input.keep = keep;
        input.comments = !sent_comments.is_empty() && use_tools;
        let out =
            kiln_agent::run(&client, &fs, design.as_ref(), input, &cancel, &mut persist).await;
        merge(&mut total, out);
    }
    state.end(&run_key(&project_id));
    let out = total;

    // Record the files as one revision, named for now by the prompt.
    let fallback = fallback_label(&prompt);
    let revision = state
        .workspace
        .snapshot_run(state.db(), &project_id, &fallback, &run.id)
        .map_err(project_err)?;
    let status = match out.status {
        RunEndStatus::Done | RunEndStatus::Escalated | RunEndStatus::ManualEdits => RunStatus::Done,
        RunEndStatus::Error => RunStatus::Error,
        RunEndStatus::Cancelled => RunStatus::Cancelled,
        RunEndStatus::Limit => RunStatus::Limit,
    };
    let run = state
        .store()
        .finish_run(
            &run.id,
            &RunEnd {
                status: Some(status),
                steps: out.steps,
                prompt_tokens: out.prompt_tokens.min(u32::MAX as u64) as u32,
                completion_tokens: out.completion_tokens.min(u32::MAX as u64) as u32,
                revision_id: revision.as_ref().map(|r| r.id.clone()),
                error: out.error.clone(),
                limit_reason: out.limit_reason.clone(),
                escalation: out.escalation.clone(),
                overwrite: out.overwrite.clone(),
            },
        )
        .map_err(db_err)?;
    if !sent_comments.is_empty() {
        let end = match out.status {
            RunEndStatus::Done => super::comments::RunEndKind::Done,
            RunEndStatus::Limit => super::comments::RunEndKind::Limit,
            _ => super::comments::RunEndKind::Interrupted,
        };
        if let Err(e) = super::comments::settle_after_run(
            &state.store(),
            &project_id,
            &root,
            &run.id,
            end,
            &out.comment_reports,
            !out.written.is_empty(),
        ) {
            tracing::warn!(error = %e, "couldn't update the comments after the run");
        }
    }
    let history = state.workspace.history(state.db(), &project_id).ok();
    if let Some(h) = &history {
        let _ = ProjectHistoryChanged {
            project_id: project_id.clone(),
            history: h.clone(),
        }
        .emit(&app);
    }
    tracing::info!(
        run = %run.id, status = ?run.status, role = run.role.as_str(), steps = run.steps, files = out.written.len(),
        escalation = ?run.escalation, prompt_tokens = run.prompt_tokens, completion_tokens = run.completion_tokens,
        "agent run finished"
    );
    let _ = on_event.send(ChatEvent::RunFinished {
        run: run.clone(),
        history,
    });

    // Utility: name the chat after its first message, and the revision after the run.
    let utility_model = {
        let store = state.store();
        resolve_role(&store, Some(&project_id), AgentRole::Utility)?
    };
    let (umodel, uprovider) = utility_model
        .map(|r| (r.model, r.provider))
        .unwrap_or((acting.model.clone(), acting.provider.clone()));
    let ctx = || CallContext {
        chat_id: Some(chat.id.clone()),
        project_id: Some(project_id.clone()),
        run_id: Some(run.id.clone()),
        role: Some("utility".into()),
    };
    let mut chat_title = None;
    if first_message && chat.title == "Chat" {
        let p = format!(
            "Write a title of 2 to 5 words for a design chat that starts with the request below. Reply with the title only.\n\nRequest: {}",
            prompt.chars().take(600).collect::<String>()
        );
        let title = utility(&state, &umodel, &uprovider, "title", p, ctx())
            .await
            .unwrap_or_else(|| fallback.clone());
        state
            .store()
            .set_chat_title(&chat.id, &title)
            .map_err(db_err)?;
        chat_title = Some(title);
    }
    let mut revision_label = None;
    if let Some(rev) = &revision
        && status != RunStatus::Error
    {
        let p = format!(
            "Write a label of 2 to 6 words, like a commit title, for this change to a design project (for example \"Added Journal link\"). Reply with the label only.\n\nRequest: {}\nFiles written: {}\nSummary: {}",
            prompt.chars().take(400).collect::<String>(),
            out.written.join(", "),
            out.final_text.chars().take(400).collect::<String>()
        );
        if let Some(label) = utility(&state, &umodel, &uprovider, "label", p, ctx()).await {
            state
                .store()
                .set_revision_label(&rev.id, &label)
                .map_err(db_err)?;
            if let Ok(h) = state.workspace.history(state.db(), &project_id) {
                let _ = ProjectHistoryChanged {
                    project_id: project_id.clone(),
                    history: h,
                }
                .emit(&app);
            }
            revision_label = Some(label);
        }
    }
    if chat_title.is_some() || revision_label.is_some() {
        let _ = on_event.send(ChatEvent::Named {
            chat_title,
            revision_label,
        });
    }
    Ok(run)
}

/// Stop the project's running agent. Returns whether one was running.
#[tauri::command]
#[specta::specta]
pub fn agent_cancel(state: State<'_, AppState>, project_id: String) -> bool {
    state.cancel(&run_key(&project_id))
}

/// The project's chat, for the Studio.
#[tauri::command]
#[specta::specta]
pub fn chat_transcript(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Transcript, KilnError> {
    let store = state.store();
    store.project(&project_id).map_err(db_err)?;
    let model = resolve_role(&store, Some(&project_id), AgentRole::Lead)?.map(|r| r.model);
    let chat = store.ensure_chat(&project_id).map_err(db_err)?;
    let messages = store
        .list_messages(&chat.id)
        .map_err(db_err)?
        .into_iter()
        .filter(|m| m.role != MessageRole::Tool)
        .collect();
    Ok(Transcript {
        compactions: store.active_compactions(&chat.id).map_err(db_err)?,
        tool_calls: store.list_tool_calls(&chat.id).map_err(db_err)?,
        runs: store.list_runs(&chat.id).map_err(db_err)?,
        messages,
        chat,
        model,
    })
}

/// Take back the files a run changed. If the run is the latest revision this is
/// a plain undo; otherwise its files are restored to how they were before it,
/// as a new revision, keeping later changes to other files.
#[tauri::command]
#[specta::specta]
pub fn undo_run(
    state: State<'_, AppState>,
    rt: State<'_, Arc<ProjectsRuntime>>,
    run_id: String,
) -> Result<HistoryChange, KilnError> {
    let run = state.store().run(&run_id).map_err(db_err)?;
    if run.status == RunStatus::Running {
        return Err(KilnError::Conflict("the run is still going".into()));
    }
    let Some(rev_id) = run.revision_id.clone() else {
        return Err(KilnError::Invalid(
            "this run didn't change any files".into(),
        ));
    };
    rt.flush(&run.project_id);
    let head = state
        .store()
        .project(&run.project_id)
        .map_err(db_err)?
        .head_revision_id;
    let m = if head.as_deref() == Some(rev_id.as_str()) {
        state.workspace.undo(state.db(), &run.project_id)
    } else {
        let Some(base) = run.base_revision_id.clone() else {
            return Err(KilnError::Invalid(
                "there's no revision from before this run".into(),
            ));
        };
        let (label, paths) = {
            let store = state.store();
            let rev = store.revision(&rev_id).map_err(db_err)?;
            let before = store.revision_files(&base).map_err(db_err)?;
            let after = store.revision_files(&rev_id).map_err(db_err)?;
            let map = |v: &[kiln_store::FileEntry]| -> HashMap<String, String> {
                v.iter().map(|f| (f.path.clone(), f.hash.clone())).collect()
            };
            let (b, a) = (map(&before), map(&after));
            let mut paths: Vec<String> = a
                .iter()
                .filter(|(p, h)| b.get(*p) != Some(*h))
                .map(|(p, _)| p.clone())
                .collect();
            paths.extend(b.keys().filter(|p| !a.contains_key(*p)).cloned());
            paths.sort();
            (rev.label, paths)
        };
        state.workspace.restore(
            state.db(),
            &run.project_id,
            &base,
            Some(&paths),
            &format!("Undid “{label}”"),
        )
    }
    .map_err(project_err)?;
    rt.note_written(&m.written);
    tracing::info!(run = %run_id, files = m.changed.len(), "undid run");
    Ok(HistoryChange {
        history: m.history,
        changed: m.changed,
    })
}

/// The prompt the Continue button sends after a run stops at a limit.
#[tauri::command]
#[specta::specta]
pub fn continue_prompt() -> String {
    CONTINUE_PROMPT.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_with_source_and_runtime_nodes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("index.html"),
            "<!doctype html><html><body>\n<ul class=\"list\">\n</ul>\n<h1>Hi</h1>\n</body></html>",
        )
        .unwrap();
        let map = kiln_preview::element_map(dir.path(), "index.html").unwrap();
        let id = |t: &str| map.elements.iter().find(|e| e.tag == t).unwrap().id.clone();
        let sel = vec![
            SelectionRef {
                file: "index.html".into(),
                element_id: id("h1"),
                label: "h1 · index.html:4".into(),
                runtime: None,
            },
            SelectionRef {
                file: "index.html".into(),
                element_id: "r1".into(),
                label: "li.item · runtime".into(),
                runtime: Some(RuntimeNode {
                    selector: "ul.list > li:nth-child(2)".into(),
                    html: "<li class=\"item\">Two</li>".into(),
                    anchor_id: Some(id("ul")),
                }),
            },
        ];
        let out = with_selection("Make them bigger", dir.path(), &sel);
        assert!(out.contains("these 2 elements"));
        assert!(out.contains("`h1` in index.html, line 4:\n```html\n<h1>Hi</h1>"));
        assert!(out.contains("`li.item` on index.html was created at runtime"));
        assert!(out.contains("It sits inside `<ul class=\"list\">` (index.html, line 2)."));
        assert!(out.contains("`ul.list > li:nth-child(2)`"));
        assert!(out.contains("<li class=\"item\">Two</li>"));
    }

    #[test]
    fn phrases_and_labels() {
        assert_eq!(
            clean_phrase("\"Coffee roaster landing.\"\n").as_deref(),
            Some("Coffee roaster landing")
        );
        assert_eq!(
            clean_phrase("Title: **Journal link**").as_deref(),
            Some("Journal link")
        );
        assert_eq!(clean_phrase("  \n").as_deref(), None);
        assert_eq!(
            fallback_label("add a journal link to the nav please now ok"),
            "Add a journal link to the…"
        );
    }

    #[test]
    fn history_drops_unanswered_tool_calls() {
        let call = |id: &str| ToolCall {
            id: id.into(),
            kind: "function".into(),
            function: kiln_providers::FunctionCall {
                name: "list_files".into(),
                arguments: "{}".into(),
            },
        };
        let mut a = MessageRow::new("c", None, MessageRole::Assistant, "");
        a.tool_calls_json = serde_json::to_string(&vec![call("1"), call("2")]).unwrap();
        let mut t = MessageRow::new("c", None, MessageRole::Tool, "files");
        t.tool_call_id = Some("1".into());
        let msgs = vec![
            MessageRow::new("c", None, MessageRole::User, "hi"),
            a,
            t,
            MessageRow::new("c", None, MessageRole::User, "next"),
        ];
        let h = history(&msgs, None);
        assert_eq!(h.len(), 4);
        assert_eq!(h[1].tool_calls.len(), 1);
        assert!(h[1].content.is_none());
        assert_eq!(h[2].tool_call_id.as_deref(), Some("1"));
    }
}
