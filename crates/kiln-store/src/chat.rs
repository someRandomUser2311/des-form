//! Agent runs, the chat transcript (messages) and tool calls.

use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

pub use kiln_core::llm::AgentRole;

use crate::{ChatRow, Result, Store, StoreError, new_id, now_ms};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum RunStatus {
    Running,
    Done,
    Error,
    Cancelled,
    /// Stopped at the step or token limit; the user can continue.
    Limit,
}

impl RunStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Done => "done",
            Self::Error => "error",
            Self::Cancelled => "cancelled",
            Self::Limit => "limit",
        }
    }
    fn parse(s: &str) -> Self {
        match s {
            "running" => Self::Running,
            "done" => Self::Done,
            "cancelled" => Self::Cancelled,
            "limit" => Self::Limit,
            _ => Self::Error,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunRow {
    pub id: String,
    pub project_id: String,
    pub chat_id: String,
    pub status: RunStatus,
    pub model_id: Option<String>,
    pub model_name: String,
    pub provider_name: String,
    pub steps: u32,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub base_revision_id: Option<String>,
    pub revision_id: Option<String>,
    pub error: Option<String>,
    pub limit_reason: Option<String>,
    /// The role that did the work (the Editor in plan-then-apply).
    pub role: AgentRole,
    /// Why this role: "1 selected element", "pinned", …
    pub route_reason: Option<String>,
    /// Set when the Editor stopped because the change grew beyond its scope.
    pub escalation: Option<String>,
    /// Manual edits the run stopped before changing (the user is asked).
    pub overwrite: Vec<String>,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub started_at: i64,
    #[cfg_attr(feature = "specta", specta(type = Option<specta_typescript::Number>))]
    pub ended_at: Option<i64>,
}

impl RunRow {
    pub fn new(
        project_id: &str,
        chat_id: &str,
        model_id: Option<String>,
        model_name: &str,
        provider_name: &str,
    ) -> Self {
        Self {
            id: new_id(),
            project_id: project_id.into(),
            chat_id: chat_id.into(),
            status: RunStatus::Running,
            model_id,
            model_name: model_name.into(),
            provider_name: provider_name.into(),
            steps: 0,
            prompt_tokens: 0,
            completion_tokens: 0,
            base_revision_id: None,
            revision_id: None,
            error: None,
            limit_reason: None,
            role: AgentRole::Lead,
            route_reason: None,
            escalation: None,
            overwrite: Vec::new(),
            started_at: now_ms(),
            ended_at: None,
        }
    }
}

/// How a run ended.
#[derive(Debug, Clone, Default)]
pub struct RunEnd {
    pub status: Option<RunStatus>,
    pub steps: u32,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub revision_id: Option<String>,
    pub error: Option<String>,
    pub limit_reason: Option<String>,
    pub escalation: Option<String>,
    pub overwrite: Vec<String>,
}

/// An image attached to a user message. The bytes live in app data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Attachment {
    pub name: String,
    pub mime: String,
    pub size: u32,
    /// File name under the app data `attachments/` folder.
    pub file: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum MessageRole {
    User,
    Assistant,
    Tool,
}

impl MessageRole {
    fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
            Self::Tool => "tool",
        }
    }
    fn parse(s: &str) -> Self {
        match s {
            "assistant" => Self::Assistant,
            "tool" => Self::Tool,
            _ => Self::User,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MessageRow {
    pub id: String,
    pub chat_id: String,
    pub run_id: Option<String>,
    pub seq: u32,
    pub role: MessageRole,
    pub text: String,
    pub reasoning: String,
    /// Assistant messages: the model's tool calls, as Chat Completions JSON.
    /// Only needed to replay the conversation to the model.
    #[serde(skip)]
    pub tool_calls_json: String,
    pub tool_call_id: Option<String>,
    pub notice: Option<String>,
    pub model: Option<String>,
    /// Assistant messages: the role that wrote it.
    pub agent_role: Option<AgentRole>,
    /// User messages: attached images.
    pub attachments: Vec<Attachment>,
    /// The compaction that folded this message into a summary: it stays in
    /// the chat (dimmed) but is no longer sent.
    pub compacted_by: Option<String>,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub created_at: i64,
}

impl MessageRow {
    pub fn new(chat_id: &str, run_id: Option<&str>, role: MessageRole, text: &str) -> Self {
        Self {
            id: new_id(),
            chat_id: chat_id.into(),
            run_id: run_id.map(Into::into),
            seq: 0,
            role,
            text: text.into(),
            reasoning: String::new(),
            tool_calls_json: "[]".into(),
            tool_call_id: None,
            notice: None,
            model: None,
            agent_role: None,
            attachments: vec![],
            compacted_by: None,
            created_at: now_ms(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum ToolStatus {
    Running,
    Ok,
    Error,
}

impl ToolStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Ok => "ok",
            Self::Error => "error",
        }
    }
    fn parse(s: &str) -> Self {
        match s {
            "running" => Self::Running,
            "ok" => Self::Ok,
            _ => Self::Error,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ToolCallRow {
    pub id: String,
    pub run_id: String,
    pub message_id: String,
    pub call_id: String,
    pub name: String,
    /// Arguments JSON, with long file contents trimmed.
    pub args: String,
    pub status: ToolStatus,
    /// One line for the chat, e.g. "Wrote index.html".
    pub summary: String,
    pub path: Option<String>,
    pub added: u32,
    pub removed: u32,
    pub ms: u32,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub created_at: i64,
}

const RUN_COLS: &str = "id, project_id, chat_id, status, model_id, model_name, provider_name, steps, prompt_tokens, completion_tokens, base_revision_id, revision_id, error, limit_reason, started_at, ended_at, role, route_reason, escalation, overwrite";
const MSG_COLS: &str = "id, chat_id, run_id, seq, role, text, reasoning, tool_calls, tool_call_id, notice, model, created_at, agent_role, attachments, compacted_by";
const TOOL_COLS: &str = "id, run_id, message_id, call_id, name, args, status, summary, path, added, removed, ms, created_at";

fn run_from_row(r: &Row<'_>) -> rusqlite::Result<RunRow> {
    Ok(RunRow {
        id: r.get(0)?,
        project_id: r.get(1)?,
        chat_id: r.get(2)?,
        status: RunStatus::parse(&r.get::<_, String>(3)?),
        model_id: r.get(4)?,
        model_name: r.get(5)?,
        provider_name: r.get(6)?,
        steps: r.get(7)?,
        prompt_tokens: r.get(8)?,
        completion_tokens: r.get(9)?,
        base_revision_id: r.get(10)?,
        revision_id: r.get(11)?,
        error: r.get(12)?,
        limit_reason: r.get(13)?,
        started_at: r.get(14)?,
        ended_at: r.get(15)?,
        role: AgentRole::parse(&r.get::<_, String>(16)?).unwrap_or_default(),
        route_reason: r.get(17)?,
        escalation: r.get(18)?,
        overwrite: r
            .get::<_, Option<String>>(19)?
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or_default(),
    })
}

fn msg_from_row(r: &Row<'_>) -> rusqlite::Result<MessageRow> {
    Ok(MessageRow {
        id: r.get(0)?,
        chat_id: r.get(1)?,
        run_id: r.get(2)?,
        seq: r.get(3)?,
        role: MessageRole::parse(&r.get::<_, String>(4)?),
        text: r.get(5)?,
        reasoning: r.get(6)?,
        tool_calls_json: r.get(7)?,
        tool_call_id: r.get(8)?,
        notice: r.get(9)?,
        model: r.get(10)?,
        created_at: r.get(11)?,
        agent_role: r
            .get::<_, Option<String>>(12)?
            .and_then(|s| AgentRole::parse(&s)),
        attachments: serde_json::from_str(&r.get::<_, String>(13)?).unwrap_or_default(),
        compacted_by: r.get(14)?,
    })
}

fn tool_from_row(r: &Row<'_>) -> rusqlite::Result<ToolCallRow> {
    Ok(ToolCallRow {
        id: r.get(0)?,
        run_id: r.get(1)?,
        message_id: r.get(2)?,
        call_id: r.get(3)?,
        name: r.get(4)?,
        args: r.get(5)?,
        status: ToolStatus::parse(&r.get::<_, String>(6)?),
        summary: r.get(7)?,
        path: r.get(8)?,
        added: r.get(9)?,
        removed: r.get(10)?,
        ms: r.get(11)?,
        created_at: r.get(12)?,
    })
}

impl Store {
    // ------------------------------------------------------------------ chats

    pub fn chat(&self, id: &str) -> Result<ChatRow> {
        self.conn()
            .query_row(
                "SELECT id, project_id, title, created_at, updated_at FROM chats WHERE id = ?1",
                [id],
                |r| {
                    Ok(ChatRow {
                        id: r.get(0)?,
                        project_id: r.get(1)?,
                        title: r.get(2)?,
                        created_at: r.get(3)?,
                        updated_at: r.get(4)?,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("chat {id}")))
    }

    pub fn set_chat_title(&self, id: &str, title: &str) -> Result<()> {
        self.conn().execute(
            "UPDATE chats SET title = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, title, now_ms()],
        )?;
        Ok(())
    }

    // ------------------------------------------------------------------- runs

    pub fn insert_run(&self, run: &RunRow) -> Result<()> {
        self.conn().execute(
            &format!("INSERT INTO runs ({RUN_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)"),
            params![
                run.id,
                run.project_id,
                run.chat_id,
                run.status.as_str(),
                run.model_id,
                run.model_name,
                run.provider_name,
                run.steps,
                run.prompt_tokens,
                run.completion_tokens,
                run.base_revision_id,
                run.revision_id,
                run.error,
                run.limit_reason,
                run.started_at,
                run.ended_at,
                run.role.as_str(),
                run.route_reason,
                run.escalation,
                (!run.overwrite.is_empty())
                    .then(|| serde_json::to_string(&run.overwrite).unwrap_or_default())
            ],
        )?;
        Ok(())
    }

    pub fn run(&self, id: &str) -> Result<RunRow> {
        self.conn()
            .query_row(
                &format!("SELECT {RUN_COLS} FROM runs WHERE id = ?1"),
                [id],
                run_from_row,
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("run {id}")))
    }

    pub fn list_runs(&self, chat_id: &str) -> Result<Vec<RunRow>> {
        let mut stmt = self.conn().prepare(&format!(
            "SELECT {RUN_COLS} FROM runs WHERE chat_id = ?1 ORDER BY started_at"
        ))?;
        let rows = stmt.query_map([chat_id], run_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The project's running run, if any.
    pub fn active_run(&self, project_id: &str) -> Result<Option<RunRow>> {
        Ok(self
            .conn()
            .query_row(
                &format!("SELECT {RUN_COLS} FROM runs WHERE project_id = ?1 AND status = 'running' ORDER BY started_at DESC LIMIT 1"),
                [project_id],
                run_from_row,
            )
            .optional()?)
    }

    pub fn finish_run(&self, id: &str, end: &RunEnd) -> Result<RunRow> {
        self.conn().execute(
            "UPDATE runs SET status = ?2, steps = ?3, prompt_tokens = ?4, completion_tokens = ?5,
               revision_id = ?6, error = ?7, limit_reason = ?8, ended_at = ?9, escalation = ?10,
               overwrite = ?11 WHERE id = ?1",
            params![
                id,
                end.status.unwrap_or(RunStatus::Done).as_str(),
                end.steps,
                end.prompt_tokens,
                end.completion_tokens,
                end.revision_id,
                end.error,
                end.limit_reason,
                now_ms(),
                end.escalation,
                (!end.overwrite.is_empty())
                    .then(|| serde_json::to_string(&end.overwrite).unwrap_or_default())
            ],
        )?;
        self.run(id)
    }

    /// The run's role and model, once routing (or plan-then-apply) settles them.
    pub fn set_run_role(
        &self,
        id: &str,
        role: AgentRole,
        model_id: Option<&str>,
        model_name: &str,
        provider_name: &str,
    ) -> Result<()> {
        self.conn().execute(
            "UPDATE runs SET role = ?2, model_id = ?3, model_name = ?4, provider_name = ?5 WHERE id = ?1",
            params![id, role.as_str(), model_id, model_name, provider_name],
        )?;
        Ok(())
    }

    pub fn set_run_base(&self, id: &str, base_revision_id: Option<&str>) -> Result<()> {
        self.conn().execute(
            "UPDATE runs SET base_revision_id = ?2 WHERE id = ?1",
            params![id, base_revision_id],
        )?;
        Ok(())
    }

    /// Runs left `running` by a crash or quit become errors. Returns how many.
    pub fn close_interrupted_runs(&self) -> Result<usize> {
        Ok(self.conn().execute(
            "UPDATE runs SET status = 'error', error = 'Interrupted (Kiln was closed during the run)', ended_at = ?1 WHERE status = 'running'",
            [now_ms()],
        )?)
    }

    // --------------------------------------------------------------- messages

    /// Insert a message, assigning the next `seq` in its chat.
    pub fn insert_message(&self, m: &mut MessageRow) -> Result<()> {
        let tx = self.conn().unchecked_transaction()?;
        m.seq = tx.query_row(
            "SELECT COALESCE(MAX(seq), 0) + 1 FROM messages WHERE chat_id = ?1",
            [&m.chat_id],
            |r| r.get(0),
        )?;
        tx.execute(
            &format!("INSERT INTO messages ({MSG_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)"),
            params![
                m.id,
                m.chat_id,
                m.run_id,
                m.seq,
                m.role.as_str(),
                m.text,
                m.reasoning,
                m.tool_calls_json,
                m.tool_call_id,
                m.notice,
                m.model,
                m.created_at,
                m.agent_role.map(AgentRole::as_str),
                serde_json::to_string(&m.attachments)?,
                m.compacted_by
            ],
        )?;
        tx.execute(
            "UPDATE chats SET updated_at = ?2 WHERE id = ?1",
            params![m.chat_id, now_ms()],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Save an assistant message's final content.
    pub fn update_message(&self, m: &MessageRow) -> Result<()> {
        self.conn().execute(
            "UPDATE messages SET text = ?2, reasoning = ?3, tool_calls = ?4, notice = ?5 WHERE id = ?1",
            params![m.id, m.text, m.reasoning, m.tool_calls_json, m.notice],
        )?;
        Ok(())
    }

    pub fn list_messages(&self, chat_id: &str) -> Result<Vec<MessageRow>> {
        let mut stmt = self.conn().prepare(&format!(
            "SELECT {MSG_COLS} FROM messages WHERE chat_id = ?1 ORDER BY seq"
        ))?;
        let rows = stmt.query_map([chat_id], msg_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ------------------------------------------------------------- tool calls

    pub fn insert_tool_call(&self, t: &ToolCallRow) -> Result<()> {
        self.conn().execute(
            &format!("INSERT INTO tool_calls ({TOOL_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)"),
            params![
                t.id,
                t.run_id,
                t.message_id,
                t.call_id,
                t.name,
                t.args,
                t.status.as_str(),
                t.summary,
                t.path,
                t.added,
                t.removed,
                t.ms,
                t.created_at
            ],
        )?;
        Ok(())
    }

    pub fn update_tool_call(&self, t: &ToolCallRow) -> Result<()> {
        self.conn().execute(
            "UPDATE tool_calls SET status = ?2, summary = ?3, path = ?4, added = ?5, removed = ?6, ms = ?7 WHERE id = ?1",
            params![t.id, t.status.as_str(), t.summary, t.path, t.added, t.removed, t.ms],
        )?;
        Ok(())
    }

    /// Every tool call made in a chat, oldest first.
    pub fn list_tool_calls(&self, chat_id: &str) -> Result<Vec<ToolCallRow>> {
        let mut stmt = self.conn().prepare(&format!(
            "SELECT {} FROM tool_calls t JOIN runs r ON r.id = t.run_id WHERE r.chat_id = ?1 ORDER BY t.created_at, t.rowid",
            TOOL_COLS.split(", ").map(|c| format!("t.{c}")).collect::<Vec<_>>().join(", ")
        ))?;
        let rows = stmt.query_map([chat_id], tool_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ProjectKind, ProjectRow};

    #[test]
    fn runs_messages_and_tools() {
        let s = Store::open_in_memory().unwrap();
        let p = ProjectRow::new(None, "P", ProjectKind::Landing, "/tmp/p");
        s.insert_project(&p).unwrap();
        let chat = s.ensure_chat(&p.id).unwrap();

        let run = RunRow::new(&p.id, &chat.id, None, "mock-agent", "Mock");
        s.insert_run(&run).unwrap();
        assert_eq!(s.active_run(&p.id).unwrap().unwrap().id, run.id);

        let mut u = MessageRow::new(&chat.id, Some(&run.id), MessageRole::User, "Build it");
        s.insert_message(&mut u).unwrap();
        let mut a = MessageRow::new(&chat.id, Some(&run.id), MessageRole::Assistant, "");
        s.insert_message(&mut a).unwrap();
        assert_eq!((u.seq, a.seq), (1, 2));
        a.text = "Done.".into();
        a.tool_calls_json = r#"[{"id":"c1"}]"#.into();
        s.update_message(&a).unwrap();

        let mut t = ToolCallRow {
            id: format!("{}:c1", run.id),
            run_id: run.id.clone(),
            message_id: a.id.clone(),
            call_id: "c1".into(),
            name: "write_file".into(),
            args: "{}".into(),
            status: ToolStatus::Running,
            summary: String::new(),
            path: Some("index.html".into()),
            added: 0,
            removed: 0,
            ms: 0,
            created_at: now_ms(),
        };
        s.insert_tool_call(&t).unwrap();
        t.status = ToolStatus::Ok;
        t.added = 12;
        s.update_tool_call(&t).unwrap();

        let msgs = s.list_messages(&chat.id).unwrap();
        assert_eq!(msgs[1].text, "Done.");
        assert_eq!(msgs[1].tool_calls_json, r#"[{"id":"c1"}]"#);
        assert_eq!(s.list_tool_calls(&chat.id).unwrap()[0].added, 12);

        let done = s
            .finish_run(
                &run.id,
                &RunEnd {
                    status: Some(RunStatus::Done),
                    steps: 2,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(done.status, RunStatus::Done);
        assert!(s.active_run(&p.id).unwrap().is_none());

        let r2 = RunRow::new(&p.id, &chat.id, None, "m", "P");
        s.insert_run(&r2).unwrap();
        assert_eq!(s.close_interrupted_runs().unwrap(), 1);
        assert_eq!(s.run(&r2.id).unwrap().status, RunStatus::Error);

        s.set_chat_title(&chat.id, "Coffee landing").unwrap();
        assert_eq!(s.chat(&chat.id).unwrap().title, "Coffee landing");
    }
}
