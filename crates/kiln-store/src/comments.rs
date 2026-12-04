//! Comments left on elements for the agent (requirements §6.5). The elements
//! they point at are stored as JSON the app layer owns (ids plus anchors).

use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::{Result, Store, StoreError, new_id, now_ms};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum CommentStatus {
    Open,
    /// Sent to the agent; the run hasn't finished.
    Sent,
    Resolved,
    /// The agent finished but didn't address it (or said why it couldn't).
    Review,
    /// Its element no longer exists.
    Orphaned,
}

impl CommentStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Sent => "sent",
            Self::Resolved => "resolved",
            Self::Review => "review",
            Self::Orphaned => "orphaned",
        }
    }
    fn parse(s: &str) -> Self {
        match s {
            "sent" => Self::Sent,
            "resolved" => Self::Resolved,
            "review" => Self::Review,
            "orphaned" => Self::Orphaned,
            _ => Self::Open,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CommentRow {
    pub id: String,
    pub project_id: String,
    pub n: u32,
    pub file: String,
    pub body: String,
    pub quote: Option<String>,
    /// JSON owned by the app layer.
    pub targets: String,
    pub status: CommentStatus,
    pub run_id: Option<String>,
    pub note: Option<String>,
    /// JSON owned by the app layer: the animation moment it is pinned to.
    pub motion: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl CommentRow {
    pub fn new(
        project_id: &str,
        file: &str,
        body: &str,
        quote: Option<String>,
        targets: String,
    ) -> Self {
        let now = now_ms();
        Self {
            id: new_id(),
            project_id: project_id.into(),
            n: 0,
            file: file.into(),
            body: body.into(),
            quote,
            targets,
            status: CommentStatus::Open,
            run_id: None,
            note: None,
            motion: None,
            created_at: now,
            updated_at: now,
        }
    }
}

const COLS: &str = "id, project_id, n, file, body, quote, targets, status, run_id, note, created_at, updated_at, motion";

fn row(r: &Row) -> rusqlite::Result<CommentRow> {
    Ok(CommentRow {
        id: r.get(0)?,
        project_id: r.get(1)?,
        n: r.get(2)?,
        file: r.get(3)?,
        body: r.get(4)?,
        quote: r.get(5)?,
        targets: r.get(6)?,
        status: CommentStatus::parse(&r.get::<_, String>(7)?),
        run_id: r.get(8)?,
        note: r.get(9)?,
        created_at: r.get(10)?,
        updated_at: r.get(11)?,
        motion: r.get(12)?,
    })
}

impl Store {
    /// Save a new comment; it gets the project's next number.
    pub fn insert_comment(&self, c: &mut CommentRow) -> Result<()> {
        let conn = self.conn();
        let n: u32 = conn.query_row(
            "SELECT COALESCE(MAX(n), 0) + 1 FROM comments WHERE project_id = ?1",
            [&c.project_id],
            |r| r.get(0),
        )?;
        c.n = n;
        conn.execute(
            &format!("INSERT INTO comments ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)"),
            params![
                c.id,
                c.project_id,
                c.n,
                c.file,
                c.body,
                c.quote,
                c.targets,
                c.status.as_str(),
                c.run_id,
                c.note,
                c.created_at,
                c.updated_at,
                c.motion
            ],
        )?;
        Ok(())
    }

    /// A project's comments, by number.
    pub fn comments(&self, project_id: &str) -> Result<Vec<CommentRow>> {
        let conn = self.conn();
        let mut st = conn.prepare(&format!(
            "SELECT {COLS} FROM comments WHERE project_id = ?1 ORDER BY n"
        ))?;
        let rows = st
            .query_map([project_id], row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn comment(&self, id: &str) -> Result<CommentRow> {
        self.conn()
            .query_row(
                &format!("SELECT {COLS} FROM comments WHERE id = ?1"),
                [id],
                row,
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("comment {id}")))
    }

    /// Write back everything but the number and creation time.
    pub fn update_comment(&self, c: &CommentRow) -> Result<()> {
        let n = self.conn().execute(
            "UPDATE comments SET body = ?2, quote = ?3, targets = ?4, status = ?5, run_id = ?6, note = ?7, updated_at = ?8 WHERE id = ?1",
            params![c.id, c.body, c.quote, c.targets, c.status.as_str(), c.run_id, c.note, now_ms()],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound(format!("comment {}", c.id)));
        }
        Ok(())
    }

    pub fn delete_comment(&self, id: &str) -> Result<()> {
        self.conn()
            .execute("DELETE FROM comments WHERE id = ?1", [id])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_updates() {
        let s = Store::open_in_memory().unwrap();
        let p = crate::ProjectRow::new(None, "P", crate::ProjectKind::Landing, "/tmp/p");
        s.insert_project(&p).unwrap();
        let mut a = CommentRow::new(&p.id, "index.html", "Bigger", None, "[]".into());
        let mut b = CommentRow::new(
            &p.id,
            "index.html",
            "Bluer",
            Some("Fast".into()),
            "[]".into(),
        );
        s.insert_comment(&mut a).unwrap();
        s.insert_comment(&mut b).unwrap();
        assert_eq!((a.n, b.n), (1, 2));
        b.status = CommentStatus::Review;
        b.note = Some("Couldn't find the colour".into());
        s.update_comment(&b).unwrap();
        let got = s.comments(&p.id).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(got[1].status, CommentStatus::Review);
        assert_eq!(got[1].quote.as_deref(), Some("Fast"));
        s.delete_comment(&a.id).unwrap();
        // Numbers aren't reused while a later comment exists.
        let mut c = CommentRow::new(&p.id, "index.html", "Again", None, "[]".into());
        s.insert_comment(&mut c).unwrap();
        assert_eq!(c.n, 3);
        assert_eq!(s.comment(&c.id).unwrap().body, "Again");
    }
}
