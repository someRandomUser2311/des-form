//! Context compaction: older messages folded into a summary (they stay in the
//! chat, dimmed, but aren't sent), and the provider's token ratio per chat.

use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::{Result, Store, StoreError, now_ms};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CompactionRow {
    pub id: String,
    pub chat_id: String,
    /// Markdown: decisions, current state, open comments, preferences.
    pub summary: String,
    pub tokens_before: u32,
    pub tokens_after: u32,
    /// The threshold was reached (as opposed to "Compact now").
    pub auto: bool,
    /// Percent, for automatic compactions.
    pub threshold: Option<u32>,
    /// The Utility model that wrote the summary.
    pub model: String,
    /// Messages folded into the summary.
    pub messages: u32,
    pub kept_turns: u32,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub created_at: i64,
    #[cfg_attr(feature = "specta", specta(type = Option<specta_typescript::Number>))]
    pub undone_at: Option<i64>,
}

const COLS: &str = "id, chat_id, summary, tokens_before, tokens_after, auto, threshold, model, messages, kept_turns, created_at, undone_at";

fn from_row(r: &Row<'_>) -> rusqlite::Result<CompactionRow> {
    Ok(CompactionRow {
        id: r.get(0)?,
        chat_id: r.get(1)?,
        summary: r.get(2)?,
        tokens_before: r.get(3)?,
        tokens_after: r.get(4)?,
        auto: r.get(5)?,
        threshold: r.get(6)?,
        model: r.get(7)?,
        messages: r.get(8)?,
        kept_turns: r.get(9)?,
        created_at: r.get(10)?,
        undone_at: r.get(11)?,
    })
}

impl Store {
    /// Save a compaction and mark `message_ids` as folded into it.
    pub fn insert_compaction(&self, c: &CompactionRow, message_ids: &[String]) -> Result<()> {
        let tx = self.conn().unchecked_transaction()?;
        tx.execute(
            &format!("INSERT INTO compactions ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)"),
            params![
                c.id,
                c.chat_id,
                c.summary,
                c.tokens_before,
                c.tokens_after,
                c.auto,
                c.threshold,
                c.model,
                c.messages,
                c.kept_turns,
                c.created_at,
                c.undone_at
            ],
        )?;
        {
            let mut stmt = tx.prepare(
                "UPDATE messages SET compacted_by = ?1 WHERE id = ?2 AND chat_id = ?3 AND compacted_by IS NULL",
            )?;
            for id in message_ids {
                stmt.execute(params![c.id, id, c.chat_id])?;
            }
        }
        tx.execute(
            "UPDATE chats SET updated_at = ?1 WHERE id = ?2",
            params![now_ms(), c.chat_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Compactions still in effect, oldest first. The last one's summary is
    /// what's sent (it includes the earlier ones).
    pub fn active_compactions(&self, chat_id: &str) -> Result<Vec<CompactionRow>> {
        let mut stmt = self.conn().prepare(&format!(
            "SELECT {COLS} FROM compactions WHERE chat_id = ?1 AND undone_at IS NULL ORDER BY created_at, rowid"
        ))?;
        let rows = stmt.query_map([chat_id], from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn compaction(&self, id: &str) -> Result<CompactionRow> {
        self.conn()
            .query_row(
                &format!("SELECT {COLS} FROM compactions WHERE id = ?1"),
                [id],
                from_row,
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("compaction {id}")))
    }

    /// Put the messages of the latest compaction back in the context.
    /// Only the latest one can be undone.
    pub fn undo_compaction(&self, chat_id: &str, id: &str) -> Result<()> {
        let latest = self.active_compactions(chat_id)?.pop();
        if latest.as_ref().map(|c| c.id.as_str()) != Some(id) {
            return Err(StoreError::Conflict(
                "only the latest compaction can be undone".into(),
            ));
        }
        let tx = self.conn().unchecked_transaction()?;
        tx.execute(
            "UPDATE messages SET compacted_by = NULL WHERE chat_id = ?1 AND compacted_by = ?2",
            params![chat_id, id],
        )?;
        tx.execute(
            "UPDATE compactions SET undone_at = ?1 WHERE id = ?2",
            params![now_ms(), id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// All compactions of a chat, undone ones included.
    pub fn count_compactions(&self, chat_id: &str) -> Result<(u32, u32)> {
        Ok(self.conn().query_row(
            "SELECT COUNT(*), COALESCE(SUM(auto), 0) FROM compactions WHERE chat_id = ?1 AND undone_at IS NULL",
            [chat_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }

    /// The chat's reported ÷ estimated token ratio, with the tokenizer family
    /// it was measured for.
    pub fn token_ratio(&self, chat_id: &str) -> Result<Option<(String, f32)>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT token_family, token_ratio FROM chats WHERE id = ?1",
                [chat_id],
                |r| {
                    Ok(
                        match (r.get::<_, Option<String>>(0)?, r.get::<_, Option<f64>>(1)?) {
                            (Some(f), Some(x)) => Some((f, x as f32)),
                            _ => None,
                        },
                    )
                },
            )
            .optional()?
            .flatten())
    }

    pub fn set_token_ratio(&self, chat_id: &str, family: &str, ratio: f32) -> Result<()> {
        self.conn().execute(
            "UPDATE chats SET token_family = ?1, token_ratio = ?2 WHERE id = ?3",
            params![family, f64::from(ratio), chat_id],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MessageRole, MessageRow, new_id};

    #[test]
    fn compact_and_undo() {
        let s = Store::open_in_memory().unwrap();
        let p = crate::ProjectRow::new(None, "P", crate::ProjectKind::Landing, "/tmp/p");
        s.insert_project(&p).unwrap();
        let chat = s.ensure_chat(&p.id).unwrap();
        let mut ids = vec![];
        for t in ["one", "two", "three"] {
            let mut m = MessageRow::new(&chat.id, None, MessageRole::User, t);
            s.insert_message(&mut m).unwrap();
            ids.push(m.id);
        }
        let row = |auto| CompactionRow {
            id: new_id(),
            chat_id: chat.id.clone(),
            summary: "## Decisions made\n- one".into(),
            tokens_before: 1000,
            tokens_after: 100,
            auto,
            threshold: auto.then_some(85),
            model: "mini".into(),
            messages: 1,
            kept_turns: 1,
            created_at: now_ms(),
            undone_at: None,
        };
        let a = row(false);
        s.insert_compaction(&a, &ids[..1]).unwrap();
        let b = row(true);
        s.insert_compaction(&b, &ids[..2]).unwrap();
        let msgs = s.list_messages(&chat.id).unwrap();
        assert_eq!(msgs[0].compacted_by.as_deref(), Some(a.id.as_str()));
        assert_eq!(msgs[1].compacted_by.as_deref(), Some(b.id.as_str()));
        assert_eq!(msgs[2].compacted_by, None);
        assert_eq!(s.count_compactions(&chat.id).unwrap(), (2, 1));
        assert!(s.undo_compaction(&chat.id, &a.id).is_err());
        s.undo_compaction(&chat.id, &b.id).unwrap();
        let msgs = s.list_messages(&chat.id).unwrap();
        assert_eq!(msgs[0].compacted_by.as_deref(), Some(a.id.as_str()));
        assert_eq!(msgs[1].compacted_by, None);
        assert_eq!(s.active_compactions(&chat.id).unwrap().len(), 1);
        assert!(s.compaction(&b.id).unwrap().undone_at.is_some());

        assert_eq!(s.token_ratio(&chat.id).unwrap(), None);
        s.set_token_ratio(&chat.id, "o200k", 1.25).unwrap();
        assert_eq!(
            s.token_ratio(&chat.id).unwrap(),
            Some(("o200k".into(), 1.25))
        );
    }
}
