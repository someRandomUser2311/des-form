//! Agent runs in a project's chat: streaming, persistence, cancel, undo and the
//! Utility calls that name chats and revisions.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kiln_agent::{
    AgentEvent, CONTINUE_PROMPT, DesignDoc, FolderFs, Observer, ProjectFs, PromptInput,
    RunEndStatus, RunInput, RunLimits, system_prompt,
};
use kiln_core::KilnError;
use kiln_projects::{
    HistoryState, Written, design_system, design_system_file, hash_bytes, write_atomic,
};
use kiln_providers::{CallOutcome, ChatRequest, Client, Content, Message, Role, ToolCall};
use kiln_store::{
    ChatRow, MessageRole, MessageRow, ModelRow, ProviderRow, RunEnd, RunRow, RunStatus,
    ToolCallRow, ToolStatus,
};
use serde::Serialize;
use specta::Type;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};
use tauri_specta::Event;

use super::projects::HistoryChange;
use super::providers::provider_config;
use super::settings::DEFAULT_MODEL;
use super::usage::{CallContext, log_call};
use crate::projects_rt::{ProjectHistoryChanged, ProjectsRuntime};
use crate::state::{AppState, db_err, project_err};

/// Streamed to the Studio while a run is going.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ChatEvent {
    /// The user's message is saved and the run has begun.
    RunStarted { run: RunRow, message: MessageRow },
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
}

fn run_key(project_id: &str) -> String {
    format!("run:{project_id}")
}

/// The model a project's runs use: its own choice, else the app default.
fn resolve_model(
    state: &AppState,
    project_model: Option<&str>,
) -> Result<Option<(ModelRow, ProviderRow)>, KilnError> {
    let store = state.store();
    let default: Option<String> = store
        .setting::<Option<String>>(DEFAULT_MODEL)
        .map_err(db_err)?
        .flatten();
    for id in [project_model.map(str::to_string), default]
        .into_iter()
        .flatten()
    {
        if let Ok(m) = store.model(&id) {
            let p = store.provider(&m.provider_id).map_err(db_err)?;
            return Ok(Some((m, p)));
        }
    }
    Ok(None)
}

/// Rebuild the conversation for the model from saved messages. Tool calls
/// without results (an interrupted run) are dropped so the history stays valid.
fn history(messages: &[MessageRow]) -> Vec<Message> {
    let answered: std::collections::HashSet<&str> = messages
        .iter()
        .filter_map(|m| m.tool_call_id.as_deref())
        .collect();
    let mut out: Vec<Message> = Vec::with_capacity(messages.len());
    let mut open: std::collections::HashSet<String> = Default::default();
    for m in messages {
        match m.role {
            MessageRole::User => out.push(Message::user(m.text.clone())),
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
                    });
                }
            }
        }
    }
    out
}

fn design_doc(id: Option<&str>) -> Option<DesignDoc> {
    let id = id?;
    let ds = design_system(id)?;
    Some(DesignDoc {
        name: ds.name,
        guide: design_system_file(id, "DESIGN.md")
            .unwrap_or_default()
            .to_string(),
        tokens: design_system_file(id, "tokens.css")
            .unwrap_or_default()
            .to_string(),
    })
}

/// Saves the run as it happens and forwards progress to the Studio.
struct Persist<'a> {
    state: &'a AppState,
    chan: &'a Channel<ChatEvent>,
    project_id: String,
    chat_id: String,
    run_id: String,
    model: ModelRow,
    provider: ProviderRow,
    last_message: Option<String>,
    tools: HashMap<String, ToolCallRow>,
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

    fn call(&mut self, _step: u32, out: &CallOutcome) {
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
                role: Some("lead".into()),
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

/// Send a message to the project's agent and stream the run on `on_event`.
/// Returns the finished run.
#[tauri::command]
#[specta::specta]
pub async fn agent_send(
    app: AppHandle,
    state: State<'_, AppState>,
    rt: State<'_, Arc<ProjectsRuntime>>,
    project_id: String,
    prompt: String,
    on_event: Channel<ChatEvent>,
) -> Result<RunRow, KilnError> {
    let prompt = prompt.trim().to_string();
    if prompt.is_empty() {
        return Err(KilnError::Invalid("write a message first".into()));
    }
    if prompt.len() > 100_000 {
        return Err(KilnError::Invalid("the message is too long".into()));
    }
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
    let Some((model, provider)) = resolve_model(&state, project.model_id.as_deref())? else {
        return Err(KilnError::Invalid(
            "choose a default model in Settings → Models first".into(),
        ));
    };
    let client = Client::new(provider_config(&state, &provider)?)
        .map_err(|e| KilnError::Invalid(e.to_string()))?;

    let (chat, prior) = {
        let store = state.store();
        let chat = store.ensure_chat(&project_id).map_err(db_err)?;
        let prior = store.list_messages(&chat.id).map_err(db_err)?;
        (chat, prior)
    };
    let first_message = !prior.iter().any(|m| m.role == MessageRole::User);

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
        Some(model.id.clone()),
        &model.name,
        &provider.name,
    );
    run.base_revision_id = base.clone();
    let mut user = MessageRow::new(&chat.id, Some(&run.id), MessageRole::User, &prompt);
    {
        let store = state.store();
        store.insert_run(&run).map_err(db_err)?;
        store.insert_message(&mut user).map_err(db_err)?;
    }
    let _ = on_event.send(ChatEvent::RunStarted {
        run: run.clone(),
        message: user,
    });
    tracing::info!(run = %run.id, project = %project_id, model = %model.name, "agent run started");

    let fs = agent_fs(
        &root,
        state.workspace.project_lock(&project_id),
        rt.inner().clone(),
    );
    let files = fs.list().unwrap_or_default();
    let design = design_doc(project.design_system_id.as_deref());
    let use_tools = model.tools() != Some(false);
    let system = system_prompt(&PromptInput {
        project_name: &project.name,
        kind: project.kind.label(),
        design_system: design.as_ref().map(|d| d.name.as_str()),
        files: &files,
        use_tools,
    });
    let input = RunInput {
        system,
        history: history(&prior),
        prompt: Message::user(prompt.clone()),
        model: model.name.clone(),
        token_param: model.token_param,
        max_output: model.max_output,
        temperature: None,
        stream_usage: model.stream_usage != Some(false),
        use_tools,
        limits: RunLimits::default(),
    };

    let cancel = state.begin(&run_key(&project_id));
    let mut persist = Persist {
        state: &state,
        chan: &on_event,
        project_id: project_id.clone(),
        chat_id: chat.id.clone(),
        run_id: run.id.clone(),
        model: model.clone(),
        provider: provider.clone(),
        last_message: None,
        tools: HashMap::new(),
    };
    let out = kiln_agent::run(&client, &fs, design.as_ref(), input, &cancel, &mut persist).await;
    state.end(&run_key(&project_id));

    // Record the files as one revision, named for now by the prompt.
    let fallback = fallback_label(&prompt);
    let revision = state
        .workspace
        .snapshot_run(state.db(), &project_id, &fallback, &run.id)
        .map_err(project_err)?;
    let status = match out.status {
        RunEndStatus::Done => RunStatus::Done,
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
            },
        )
        .map_err(db_err)?;
    let history = state.workspace.history(state.db(), &project_id).ok();
    if let Some(h) = &history {
        let _ = ProjectHistoryChanged {
            project_id: project_id.clone(),
            history: h.clone(),
        }
        .emit(&app);
    }
    tracing::info!(
        run = %run.id, status = ?run.status, steps = run.steps, files = out.written.len(),
        prompt_tokens = run.prompt_tokens, completion_tokens = run.completion_tokens, "agent run finished"
    );
    let _ = on_event.send(ChatEvent::RunFinished {
        run: run.clone(),
        history,
    });

    // Utility: name the chat after its first message, and the revision after the run.
    let (umodel, uprovider) =
        resolve_model(&state, None)?.unwrap_or((model.clone(), provider.clone()));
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
    let project = state.store().project(&project_id).map_err(db_err)?;
    let model = resolve_model(&state, project.model_id.as_deref())?.map(|(m, _)| m);
    let store = state.store();
    let chat = store.ensure_chat(&project_id).map_err(db_err)?;
    let messages = store
        .list_messages(&chat.id)
        .map_err(db_err)?
        .into_iter()
        .filter(|m| m.role != MessageRole::Tool)
        .collect();
    Ok(Transcript {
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
        let h = history(&msgs);
        assert_eq!(h.len(), 4);
        assert_eq!(h[1].tool_calls.len(), 1);
        assert!(h[1].content.is_none());
        assert_eq!(h[2].tool_call_id.as_deref(), Some("1"));
    }
}
