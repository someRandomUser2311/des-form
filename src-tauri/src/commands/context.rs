//! The chat's context: how full the next request is (the meter and its
//! breakdown), compaction into a summary and its undo, agent settings, and
//! the chat's usage (requirements CX-1…CX-6, TU-3).

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use kiln_agent::{FolderFs, ProjectFs, PromptInput, RunLimits, ToolSet, system_prompt};
use kiln_core::KilnError;
use kiln_providers::{ChatRequest, Client, Content, Message, Part, Role, ToolDef};
use kiln_store::{
    AgentRole, ChatRow, ChatUsage, CompactionRow, MessageRole, MessageRow, ModelRow, ProjectRow,
    ProviderRow, Store, UsageFilter, UsageRow,
};
use kiln_tokens::{Breakdown, Family};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::State;

use super::agent::{SelectionRef, design_doc, history, with_selection};
use super::providers::provider_config;
use super::roles::{Pin, Resolved, RouteRequest, plan_route, resolve_role};
use super::usage::{CallContext, log_call};
use crate::state::{AppState, db_err};

// ------------------------------------------------------------------ settings

const SETTINGS_KEY: &str = "agent.settings";

/// Settings → Agent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentSettings {
    pub max_steps: u32,
    /// Prompt + completion tokens over one run.
    pub max_tokens: u32,
    pub auto_compact: bool,
    /// Percent of the acting model's window.
    pub compact_at: u32,
    /// Turns that stay word for word.
    pub keep_turns: u32,
    /// Stop and ask before the agent changes something the user edited by hand.
    pub ask_before_overwrite: bool,
}

impl Default for AgentSettings {
    fn default() -> Self {
        let l = RunLimits::default();
        Self {
            max_steps: l.max_steps,
            max_tokens: l.max_tokens as u32,
            auto_compact: true,
            compact_at: 85,
            keep_turns: 4,
            ask_before_overwrite: true,
        }
    }
}

impl AgentSettings {
    fn clamped(self) -> Self {
        Self {
            max_steps: self.max_steps.clamp(1, 200),
            max_tokens: self.max_tokens.clamp(10_000, 10_000_000),
            auto_compact: self.auto_compact,
            compact_at: self.compact_at.clamp(50, 95),
            keep_turns: self.keep_turns.clamp(1, 20),
            ask_before_overwrite: self.ask_before_overwrite,
        }
    }

    pub fn limits(&self) -> RunLimits {
        RunLimits {
            max_steps: self.max_steps,
            max_tokens: u64::from(self.max_tokens),
        }
    }
}

pub fn agent_settings_of(store: &Store) -> Result<AgentSettings, KilnError> {
    Ok(store
        .setting::<AgentSettings>(SETTINGS_KEY)
        .map_err(db_err)?
        .unwrap_or_default()
        .clamped())
}

#[tauri::command]
#[specta::specta]
pub fn agent_settings(state: State<'_, AppState>) -> Result<AgentSettings, KilnError> {
    agent_settings_of(&state.store())
}

#[tauri::command]
#[specta::specta]
pub fn set_agent_settings(
    state: State<'_, AppState>,
    settings: AgentSettings,
) -> Result<AgentSettings, KilnError> {
    let s = settings.clamped();
    state
        .store()
        .set_setting(SETTINGS_KEY, &s)
        .map_err(db_err)?;
    Ok(s)
}

// -------------------------------------------------------------- estimation

/// Token counts of message texts, by content hash and family: a chat's
/// history is re-measured on every keystroke, but rarely changes.
fn cache() -> &'static Mutex<HashMap<(u64, Family), u32>> {
    static C: OnceLock<Mutex<HashMap<(u64, Family), u32>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

pub fn count(text: &str, family: Family) -> u32 {
    if text.len() < 256 {
        return kiln_tokens::count(text, family);
    }
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    let key = (h.finish(), family);
    if let Some(n) = cache().lock().unwrap_or_else(|p| p.into_inner()).get(&key) {
        return *n;
    }
    let n = kiln_tokens::count(text, family);
    let mut c = cache().lock().unwrap_or_else(|p| p.into_inner());
    if c.len() > 50_000 {
        c.clear();
    }
    c.insert(key, n);
    n
}

fn content_tokens(c: &Option<Content>, family: Family) -> u32 {
    match c {
        None => 0,
        Some(Content::Text(t)) => count(t, family),
        Some(Content::Parts(parts)) => parts
            .iter()
            .map(|p| match p {
                Part::Text { text } => count(text, family),
                Part::ImageUrl { .. } => kiln_tokens::PER_IMAGE,
            })
            .sum(),
    }
}

fn message_tokens(m: &Message, family: Family) -> u32 {
    kiln_tokens::PER_MESSAGE
        + content_tokens(&m.content, family)
        + m.tool_calls
            .iter()
            .map(|c| 3 + count(&c.function.name, family) + count(&c.function.arguments, family))
            .sum::<u32>()
}

fn tools_tokens(tools: &[ToolDef], family: Family) -> u32 {
    if tools.is_empty() {
        return 0;
    }
    count(&serde_json::to_string(tools).unwrap_or_default(), family)
}

/// Our estimate of a whole request's prompt tokens.
pub fn estimate_request(req: &ChatRequest, family: Family) -> u32 {
    kiln_tokens::PER_REQUEST
        + req
            .messages
            .iter()
            .map(|m| message_tokens(m, family))
            .sum::<u32>()
        + tools_tokens(&req.tools, family)
}

/// Sort the request's tokens into the meter's parts. `history` is what's
/// replayed (summary included); `next` is the new message's text.
fn measure(
    family: Family,
    system: &str,
    tools: &[ToolDef],
    history: &[Message],
    next: &str,
    attachments: u32,
) -> Breakdown {
    let mut b = Breakdown {
        system: kiln_tokens::PER_MESSAGE + count(system, family) + tools_tokens(tools, family),
        attachments,
        ..Default::default()
    };
    // In order: some providers reuse call ids across turns ("call_0").
    let mut names: HashMap<&str, &str> = HashMap::new();
    for m in history {
        for c in &m.tool_calls {
            names.insert(c.id.as_str(), c.function.name.as_str());
        }
        let n = message_tokens(m, family);
        let tool = m
            .tool_call_id
            .as_deref()
            .and_then(|id| names.get(id).copied());
        match (m.role, tool) {
            (Role::Tool, Some("read_design_system")) => b.design_system += n,
            (Role::Tool, Some("read_file" | "list_files")) => b.files += n,
            _ => b.history += n,
        }
    }
    b.history += kiln_tokens::PER_MESSAGE + kiln_tokens::PER_REQUEST + count(next, family);
    b
}

// ----------------------------------------------------------------- the meter

/// What the composer holds: the meter measures the request it would send.
#[derive(Debug, Clone, Default, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct ContextRequest {
    pub text: String,
    pub selection: Vec<SelectionRef>,
    pub images: u32,
    pub pin: Option<Pin>,
    pub escalated: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ContextParts {
    pub system: u32,
    pub design_system: u32,
    pub files: u32,
    pub history: u32,
    pub attachments: u32,
    pub reserve: u32,
}

impl From<Breakdown> for ContextParts {
    fn from(b: Breakdown) -> Self {
        Self {
            system: b.system,
            design_system: b.design_system,
            files: b.files,
            history: b.history,
            attachments: b.attachments,
            reserve: b.reserve,
        }
    }
}

/// The same tokens against another role's window.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RoleShare {
    pub role: AgentRole,
    pub model: String,
    pub window: u32,
    pub percent: f32,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UndoCheck {
    pub compaction_id: String,
    /// Tokens with the full history back.
    pub tokens: u32,
    /// The full history fits the acting model's window (with the reply reserve).
    pub fits: bool,
}

/// The context meter (CX-1…CX-3).
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ContextInfo {
    pub role: AgentRole,
    pub model: Option<ModelRow>,
    pub provider_name: Option<String>,
    pub window: u32,
    /// False when the model has no context window set (128k is assumed).
    pub window_known: bool,
    /// Tokens of the next request, without the reply reserve.
    pub used: u32,
    pub percent: f32,
    pub parts: ContextParts,
    pub design_system: Option<String>,
    /// Counts come from the model's own tokenizer.
    pub exact: bool,
    /// Corrected with the ratio the provider reported for this chat.
    pub calibrated: bool,
    /// A summary replaces older messages.
    pub compacted: bool,
    /// There are older turns to fold into a summary.
    pub compactable: bool,
    pub undo: Option<UndoCheck>,
    pub settings: AgentSettings,
    /// The Utility model that would compact.
    pub utility_model: Option<String>,
    pub others: Vec<RoleShare>,
}

const ASSUMED_WINDOW: u32 = 128_000;

fn window_of(m: &ModelRow) -> (u32, bool) {
    match m.context_window {
        Some(w) if w > 0 => (w, true),
        _ => (ASSUMED_WINDOW, false),
    }
}

/// Everything needed to measure a project's chat for one acting model.
pub(crate) struct Ctx {
    project: ProjectRow,
    pub chat: ChatRow,
    pub role: AgentRole,
    pub acting: Resolved,
    vision: bool,
    design: Option<kiln_agent::DesignDoc>,
    extras: super::library::PromptExtras,
    files: Vec<kiln_agent::FileInfo>,
    ratio: Option<f32>,
    settings: AgentSettings,
}

impl Ctx {
    pub fn load(
        state: &AppState,
        project_id: &str,
        req: &ContextRequest,
    ) -> Result<Option<Self>, KilnError> {
        let store = state.store();
        let project = store.project(project_id).map_err(db_err)?;
        let chat = store.ensure_chat(project_id).map_err(db_err)?;
        let plan = plan_route(
            &store,
            project_id,
            &RouteRequest {
                text: req.text.clone(),
                selected: req.selection.len() as u32,
                comments: 0,
                motion_comments: 0,
                images: req.images,
                pin: req.pin.clone(),
                escalated: req.escalated,
            },
        )?;
        let Some(acting) = plan.acting else {
            return Ok(None);
        };
        let family = Family::of(&acting.model.name);
        let ratio = store
            .token_ratio(&chat.id)
            .map_err(db_err)?
            .filter(|(f, _)| f == family.as_str())
            .map(|(_, r)| r);
        let settings = agent_settings_of(&store)?;
        drop(store);
        let files = FolderFs::new(PathBuf::from(&project.root))
            .list()
            .unwrap_or_default();
        Ok(Some(Self {
            design: design_doc(
                state.workspace.library(),
                project.design_system_id.as_deref(),
            ),
            extras: super::library::prompt_extras(state, &project),
            role: plan.routed.route.role,
            vision: plan.vision.is_some(),
            project,
            chat,
            acting,
            files,
            ratio,
            settings,
        }))
    }

    pub fn family(&self) -> Family {
        Family::of(&self.acting.model.name)
    }

    pub fn window(&self) -> u32 {
        window_of(&self.acting.model).0
    }

    pub fn reserve(&self) -> u32 {
        kiln_tokens::reply_reserve(self.acting.model.max_output, self.window())
    }

    /// Measure the next request for `messages` (as stored) with `summary` in
    /// effect. Already scaled by the chat's ratio.
    pub fn measure(
        &self,
        messages: &[MessageRow],
        summary: Option<&str>,
        next: &str,
        attachments: u32,
    ) -> Breakdown {
        let use_tools = self.acting.model.tools() != Some(false);
        let system = system_prompt(&PromptInput {
            project_name: &self.project.name,
            kind: self.extras.kind,
            design_system: self.design.as_ref().map(|d| d.name.as_str()),
            files: &self.files,
            use_tools,
            role: self.role,
            plan_only: false,
            skill: self.extras.skill(),
            craft: &self.extras.craft,
            deck: self.extras.deck,
        });
        let tools = if use_tools {
            kiln_agent::tools::definitions_for(
                self.design.is_some(),
                ToolSet::Full,
                self.role == AgentRole::Editor,
                false,
            )
        } else {
            vec![]
        };
        let mut b = measure(
            self.family(),
            &system,
            &tools,
            &history(messages, summary),
            next,
            attachments,
        );
        if let Some(r) = self.ratio {
            b = b.scaled(r);
        }
        b.reserve = self.reserve();
        b
    }

    /// Tokens the composer's attachments add: selected elements' source, and
    /// images (or the Vision model's description of them).
    pub fn attachments(&self, req: &ContextRequest) -> u32 {
        let family = self.family();
        let root = PathBuf::from(&self.project.root);
        let with = with_selection(&req.text, &root, &req.selection);
        let selection = count(&with, family).saturating_sub(count(&req.text, family));
        let per_image = if self.vision {
            kiln_tokens::PER_DESCRIBED_IMAGE
        } else if self.acting.model.vision() != Some(false) {
            kiln_tokens::PER_IMAGE
        } else {
            0
        };
        selection + req.images * per_image
    }
}

/// The active summary: the latest compaction still in effect.
pub fn active_summary(store: &Store, chat_id: &str) -> Result<Option<CompactionRow>, KilnError> {
    Ok(store.active_compactions(chat_id).map_err(db_err)?.pop())
}

/// Messages not yet compacted, split into turns (each starts at a user message).
fn turns(messages: &[MessageRow]) -> Vec<Vec<&MessageRow>> {
    let mut out: Vec<Vec<&MessageRow>> = vec![];
    for m in messages.iter().filter(|m| m.compacted_by.is_none()) {
        if m.role == MessageRole::User || out.is_empty() {
            out.push(vec![]);
        }
        if let Some(t) = out.last_mut() {
            t.push(m);
        }
    }
    out
}

/// What undoing the latest compaction would cost.
fn undo_check(
    ctx: &Ctx,
    store: &Store,
    messages: &[MessageRow],
) -> Result<Option<UndoCheck>, KilnError> {
    let mut active = store.active_compactions(&ctx.chat.id).map_err(db_err)?;
    let Some(latest) = active.pop() else {
        return Ok(None);
    };
    let restored: Vec<MessageRow> = messages
        .iter()
        .cloned()
        .map(|mut m| {
            if m.compacted_by.as_deref() == Some(latest.id.as_str()) {
                m.compacted_by = None;
            }
            m
        })
        .collect();
    let b = ctx.measure(&restored, active.last().map(|c| c.summary.as_str()), "", 0);
    Ok(Some(UndoCheck {
        compaction_id: latest.id,
        tokens: b.used(),
        fits: b.used() + b.reserve <= ctx.window(),
    }))
}

pub fn context_info(
    state: &AppState,
    project_id: &str,
    req: &ContextRequest,
) -> Result<Option<ContextInfo>, KilnError> {
    let Some(ctx) = Ctx::load(state, project_id, req)? else {
        return Ok(None);
    };
    let store = state.store();
    let messages = store.list_messages(&ctx.chat.id).map_err(db_err)?;
    let summary = active_summary(&store, &ctx.chat.id)?;
    let b = ctx.measure(
        &messages,
        summary.as_ref().map(|c| c.summary.as_str()),
        &req.text,
        ctx.attachments(req),
    );
    let (window, window_known) = window_of(&ctx.acting.model);
    let used = b.used();
    let undo = undo_check(&ctx, &store, &messages)?;
    let utility_model =
        resolve_role(&store, Some(project_id), AgentRole::Utility)?.map(|r| r.model.name);
    let mut others = vec![];
    for role in [AgentRole::Lead, AgentRole::Editor] {
        if role == ctx.role {
            continue;
        }
        if let Some(r) = resolve_role(&store, Some(project_id), role)? {
            let (w, _) = window_of(&r.model);
            others.push(RoleShare {
                role,
                model: r.model.name,
                window: w,
                percent: kiln_tokens::percent(used, w),
            });
        }
    }
    Ok(Some(ContextInfo {
        role: ctx.role,
        provider_name: Some(ctx.acting.provider.name.clone()),
        window,
        window_known,
        used,
        percent: kiln_tokens::percent(used, window),
        parts: b.into(),
        design_system: ctx.design.as_ref().map(|d| d.name.clone()),
        exact: ctx.family().exact(),
        calibrated: ctx.ratio.is_some(),
        compacted: summary.is_some(),
        compactable: turns(&messages).len() >= 2,
        undo,
        settings: ctx.settings,
        utility_model,
        others,
        model: Some(ctx.acting.model.clone()),
    }))
}

/// How full the next request is, for the meter.
#[tauri::command]
#[specta::specta]
pub fn chat_context(
    state: State<'_, AppState>,
    project_id: String,
    request: ContextRequest,
) -> Result<Option<ContextInfo>, KilnError> {
    context_info(&state, &project_id, &request)
}

/// Record the provider's reported prompt tokens against our estimate.
pub fn calibrate(state: &AppState, chat_id: &str, model: &str, estimated: u32, reported: u32) {
    let family = Family::of(model);
    let Some(r) = kiln_tokens::calibrate(estimated, reported) else {
        return;
    };
    let store = state.store();
    let old = store
        .token_ratio(chat_id)
        .ok()
        .flatten()
        .filter(|(f, _)| f == family.as_str())
        .map(|(_, r)| r);
    if let Err(e) = store.set_token_ratio(chat_id, family.as_str(), kiln_tokens::blend(old, r)) {
        tracing::warn!(error = %e, "couldn't save the token ratio");
    }
}

// ---------------------------------------------------------------- compaction

const COMPACT_SYSTEM: &str = "You are compacting the earlier part of a design chat so the design agent can keep working with a shorter context. \
Write a structured summary in Markdown with exactly these sections:\n\
## Decisions made\n## Current state of the design\n## Open comments\n## User preferences\n\
Use short bullet points. Keep the file names, sections, colours, fonts, copy and other specifics that later requests may depend on. \
Write \"None\" under a section with nothing to say. Only include what the conversation says.";

/// The messages as plain text for the summarizer. File contents the agent
/// read are left out (it can read them again); what it wrote is noted.
fn render(messages: &[&MessageRow]) -> String {
    let mut out = String::new();
    for m in messages {
        match m.role {
            MessageRole::User => {
                out.push_str("User: ");
                out.push_str(m.text.trim());
                if let Some(n) = &m.notice {
                    out.push_str(&format!(" ({})", n.replace('\n', "; ")));
                }
                if !m.attachments.is_empty() {
                    out.push_str(&format!(" [{} image(s) attached]", m.attachments.len()));
                }
                out.push('\n');
            }
            MessageRole::Assistant => {
                let who = m.agent_role.map_or("Agent", |r| r.label());
                if !m.text.trim().is_empty() {
                    out.push_str(&format!("{who}: {}\n", m.text.trim()));
                }
                let calls: Vec<kiln_providers::ToolCall> =
                    serde_json::from_str(&m.tool_calls_json).unwrap_or_default();
                for c in calls {
                    let path = serde_json::from_str::<serde_json::Value>(&c.function.arguments)
                        .ok()
                        .and_then(|v| v["path"].as_str().map(str::to_string));
                    match path {
                        Some(p) => {
                            out.push_str(&format!("  ({who} used {} on {p})\n", c.function.name))
                        }
                        None => out.push_str(&format!("  ({who} used {})\n", c.function.name)),
                    }
                }
            }
            MessageRole::Tool => {}
        }
    }
    out
}

/// Keep the end of `text` within `max` characters.
fn tail(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut cut = text.len() - max;
    while !text.is_char_boundary(cut) {
        cut += 1;
    }
    let start = text[cut..].find('\n').map_or(cut, |i| cut + i + 1);
    format!("[earlier messages left out]\n{}", &text[start..])
}

async fn summarize(
    state: &AppState,
    model: &ModelRow,
    provider: &ProviderRow,
    prompt: String,
    ctx: CallContext,
) -> Result<String, KilnError> {
    let client = Client::new(provider_config(state, provider)?)
        .map_err(|e| KilnError::Invalid(e.to_string()))?;
    let req = ChatRequest {
        model: model.name.clone(),
        messages: vec![Message::system(COMPACT_SYSTEM), Message::user(prompt)],
        max_output: Some(model.max_output.map_or(1500, |m| m.min(1500))),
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
        "compaction",
        &out,
        Some(ctx),
    ) {
        tracing::warn!(error = %e, "couldn't log usage");
    }
    if let Some(e) = out.error {
        return Err(KilnError::Invalid(format!(
            "the Utility model couldn't summarize: {e}"
        )));
    }
    let text = out.completion.text.trim().to_string();
    if text.is_empty() {
        return Err(KilnError::Invalid(
            "the Utility model returned an empty summary".into(),
        ));
    }
    Ok(text)
}

/// Fold the older turns into a summary written by the Utility model. The last
/// `keep_turns` turns stay word for word (fewer when the chat is short; at
/// least one older turn must exist).
pub async fn compact(
    state: &AppState,
    project_id: &str,
    auto: bool,
) -> Result<CompactionRow, KilnError> {
    let Some(ctx) = Ctx::load(state, project_id, &ContextRequest::default())? else {
        return Err(KilnError::Invalid(
            "choose a default model in Settings → Models first".into(),
        ));
    };
    let (messages, previous, utility) = {
        let store = state.store();
        (
            store.list_messages(&ctx.chat.id).map_err(db_err)?,
            active_summary(&store, &ctx.chat.id)?,
            resolve_role(&store, Some(project_id), AgentRole::Utility)?,
        )
    };
    let all = turns(&messages);
    if all.len() < 2 {
        return Err(KilnError::Invalid(
            "nothing to compact yet: the chat has only one turn".into(),
        ));
    }
    let keep = (ctx.settings.keep_turns as usize).min(all.len() - 1);
    let folded: Vec<&MessageRow> = all[..all.len() - keep].iter().flatten().copied().collect();
    let ids: Vec<String> = folded.iter().map(|m| m.id.clone()).collect();

    let (umodel, uprovider) = utility
        .map(|r| (r.model, r.provider))
        .unwrap_or_else(|| (ctx.acting.model.clone(), ctx.acting.provider.clone()));
    // Leave room in the Utility model's window for its reply.
    let budget = (window_of(&umodel).0 as usize).saturating_sub(4000) * 3;
    let mut prompt = String::new();
    if let Some(p) = &previous {
        prompt.push_str("Summary of the conversation before this part:\n");
        prompt.push_str(&p.summary);
        prompt.push_str("\n\n");
    }
    prompt.push_str("The conversation to summarize:\n");
    prompt.push_str(&tail(&render(&folded), budget.clamp(8_000, 400_000)));
    let summary = summarize(
        state,
        &umodel,
        &uprovider,
        prompt,
        CallContext {
            chat_id: Some(ctx.chat.id.clone()),
            project_id: Some(project_id.to_string()),
            run_id: None,
            role: Some("utility".into()),
        },
    )
    .await?;

    let before = ctx.measure(
        &messages,
        previous.as_ref().map(|c| c.summary.as_str()),
        "",
        0,
    );
    let id = kiln_store::new_id();
    let after_msgs: Vec<MessageRow> = messages
        .iter()
        .cloned()
        .map(|mut m| {
            if ids.contains(&m.id) {
                m.compacted_by = Some(id.clone());
            }
            m
        })
        .collect();
    let after = ctx.measure(&after_msgs, Some(&summary), "", 0);
    let row = CompactionRow {
        id,
        chat_id: ctx.chat.id.clone(),
        summary,
        tokens_before: before.used(),
        tokens_after: after.used(),
        auto,
        threshold: auto.then_some(ctx.settings.compact_at),
        model: umodel.name.clone(),
        messages: ids.len() as u32,
        kept_turns: keep as u32,
        created_at: kiln_store::now_ms(),
        undone_at: None,
    };
    state
        .store()
        .insert_compaction(&row, &ids)
        .map_err(db_err)?;
    tracing::info!(
        chat = %row.chat_id, auto, messages = row.messages, kept = keep,
        before = row.tokens_before, after = row.tokens_after, model = %row.model,
        "context compacted"
    );
    Ok(row)
}

/// Whether the next request is past the auto-compact threshold.
pub fn needs_compaction(
    ctx: &Ctx,
    messages: &[MessageRow],
    summary: Option<&str>,
    next: &str,
    attachments: u32,
) -> Option<f32> {
    if !ctx.settings.auto_compact || turns(messages).len() < 2 {
        return None;
    }
    let b = ctx.measure(messages, summary, next, attachments);
    let pct = kiln_tokens::percent(b.used(), ctx.window());
    (pct >= ctx.settings.compact_at as f32).then_some(pct)
}

/// Compact the chat now ("Compact now" in the meter's popover).
#[tauri::command]
#[specta::specta]
pub async fn compact_chat(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<CompactionRow, KilnError> {
    if state
        .store()
        .active_run(&project_id)
        .map_err(db_err)?
        .is_some()
    {
        return Err(KilnError::Conflict(
            "wait for the agent to finish first".into(),
        ));
    }
    compact(&state, &project_id, false).await
}

/// Undo the latest compaction if the full history still fits (CX-6).
#[tauri::command]
#[specta::specta]
pub fn undo_compaction(
    state: State<'_, AppState>,
    project_id: String,
    compaction_id: String,
) -> Result<(), KilnError> {
    if state
        .store()
        .active_run(&project_id)
        .map_err(db_err)?
        .is_some()
    {
        return Err(KilnError::Conflict(
            "wait for the agent to finish first".into(),
        ));
    }
    let Some(ctx) = Ctx::load(&state, &project_id, &ContextRequest::default())? else {
        return Err(KilnError::Invalid(
            "choose a default model in Settings → Models first".into(),
        ));
    };
    let store = state.store();
    let messages = store.list_messages(&ctx.chat.id).map_err(db_err)?;
    if let Some(check) = undo_check(&ctx, &store, &messages)?
        && check.compaction_id == compaction_id
        && !check.fits
    {
        return Err(KilnError::Invalid(format!(
            "the full history ({}k tokens) no longer fits {}'s context window",
            check.tokens / 1000,
            ctx.acting.model.name
        )));
    }
    store
        .undo_compaction(&ctx.chat.id, &compaction_id)
        .map_err(db_err)
}

// --------------------------------------------------------------------- usage

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ChatUsageInfo {
    pub chat: ChatRow,
    pub totals: ChatUsage,
    /// Newest first.
    pub recent: Vec<UsageRow>,
    pub compactions: u32,
    pub auto_compactions: u32,
    pub settings: AgentSettings,
}

/// This chat's usage (TU-3).
#[tauri::command]
#[specta::specta]
pub fn chat_usage(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<ChatUsageInfo, KilnError> {
    let store = state.store();
    let chat = store.ensure_chat(&project_id).map_err(db_err)?;
    let (compactions, auto_compactions) = store.count_compactions(&chat.id).map_err(db_err)?;
    Ok(ChatUsageInfo {
        totals: store.chat_usage(&chat.id).map_err(db_err)?,
        recent: store
            .recent_usage(&UsageFilter {
                chat_id: Some(chat.id.clone()),
                limit: Some(200),
                ..Default::default()
            })
            .map_err(db_err)?,
        compactions,
        auto_compactions,
        settings: agent_settings_of(&store)?,
        chat,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(role: MessageRole, text: &str) -> MessageRow {
        MessageRow::new("c", None, role, text)
    }

    #[test]
    fn turns_and_render() {
        let mut ms = vec![
            msg(MessageRole::User, "Build a coffee landing page"),
            msg(MessageRole::Assistant, "Done."),
            msg(MessageRole::User, "Add a Journal link"),
            msg(MessageRole::Assistant, ""),
            msg(MessageRole::Tool, "<html>…</html>"),
            msg(MessageRole::User, "Make it darker"),
        ];
        ms[3].tool_calls_json = r#"[{"id":"c1","type":"function","function":{"name":"edit_file","arguments":"{\"path\":\"index.html\"}"}}]"#.into();
        ms[3].agent_role = Some(AgentRole::Editor);
        assert_eq!(turns(&ms).len(), 3);
        ms[0].compacted_by = Some("x".into());
        ms[1].compacted_by = Some("x".into());
        assert_eq!(turns(&ms).len(), 2);
        let all: Vec<&MessageRow> = ms.iter().collect();
        let text = render(&all);
        assert!(text.contains("User: Add a Journal link"));
        assert!(text.contains("(Editor used edit_file on index.html)"));
        assert!(!text.contains("<html>"));
        assert_eq!(tail("abc\ndef\nghi", 100), "abc\ndef\nghi");
        assert_eq!(tail("abc\ndef\nghi", 5), "[earlier messages left out]\nghi");
    }

    #[test]
    fn measures_by_part() {
        use kiln_providers::{FunctionCall, ToolCall};
        let f = Family::O200k;
        let call = |id: &str, name: &str| ToolCall {
            id: id.into(),
            kind: "function".into(),
            function: FunctionCall {
                name: name.into(),
                arguments: "{}".into(),
            },
        };
        let tool = |id: &str, text: &str| Message {
            role: Role::Tool,
            content: Some(Content::Text(text.into())),
            tool_calls: vec![],
            tool_call_id: Some(id.into()),
            reasoning_items: vec![],
        };
        let history = vec![
            Message::user("Build a page"),
            Message {
                role: Role::Assistant,
                content: None,
                tool_calls: vec![call("a", "read_design_system"), call("b", "read_file")],
                tool_call_id: None,
                reasoning_items: vec![],
            },
            tool("a", &"--accent: #b4532a;\n".repeat(100)),
            tool("b", &"<h1 class=\"title\">Hello</h1>\n".repeat(100)),
        ];
        // The same call id later names another tool: results still sort by their own call.
        let mut history = history;
        history.push(Message {
            role: Role::Assistant,
            content: None,
            tool_calls: vec![call("a", "write_file")],
            tool_call_id: None,
            reasoning_items: vec![],
        });
        history.push(tool("a", "Wrote index.html"));
        let b = measure(f, "You are a designer.", &[], &history, "next", 50);
        assert!(b.design_system > 500, "{b:?}");
        assert!(b.files > 500, "{b:?}");
        assert!(b.history < 100, "{b:?}");
        assert_eq!(b.attachments, 50);
        let req = ChatRequest {
            messages: history,
            ..Default::default()
        };
        let total = estimate_request(&req, f);
        assert!(total > b.design_system + b.files);
    }

    #[test]
    fn settings_clamp() {
        let s = AgentSettings {
            max_steps: 0,
            max_tokens: 5,
            auto_compact: false,
            compact_at: 99,
            keep_turns: 50,
            ask_before_overwrite: true,
        }
        .clamped();
        assert_eq!(
            (s.max_steps, s.max_tokens, s.compact_at, s.keep_turns),
            (1, 10_000, 95, 20)
        );
        assert_eq!(AgentSettings::default().limits(), RunLimits::default());
    }
}
