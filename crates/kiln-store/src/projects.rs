//! Project rows (one per project folder) and their chats.

use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::{Result, Store, StoreError, new_id, now_ms};

/// What kind of design a project is. Picks the starter template.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum ProjectKind {
    #[default]
    Prototype,
    Landing,
    Dashboard,
    Deck,
    Mobile,
}

impl ProjectKind {
    pub const ALL: [ProjectKind; 5] = [
        Self::Prototype,
        Self::Landing,
        Self::Dashboard,
        Self::Deck,
        Self::Mobile,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Prototype => "prototype",
            Self::Landing => "landing",
            Self::Dashboard => "dashboard",
            Self::Deck => "deck",
            Self::Mobile => "mobile",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "landing" => Self::Landing,
            "dashboard" => Self::Dashboard,
            "deck" => Self::Deck,
            "mobile" => Self::Mobile,
            _ => Self::Prototype,
        }
    }

    /// Human label, e.g. "Landing page".
    pub fn label(self) -> &'static str {
        match self {
            Self::Prototype => "Prototype",
            Self::Landing => "Landing page",
            Self::Dashboard => "Dashboard",
            Self::Deck => "Slide deck",
            Self::Mobile => "Mobile app",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ProjectRow {
    pub id: String,
    pub name: String,
    pub kind: ProjectKind,
    pub design_system_id: Option<String>,
    pub model_id: Option<String>,
    /// Absolute path of the project folder.
    pub root: String,
    /// Page shown first, relative to the root.
    pub entry: String,
    pub brief: Option<String>,
    pub head_revision_id: Option<String>,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub created_at: i64,
    /// Last edit (Unix ms).
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub updated_at: i64,
    #[cfg_attr(feature = "specta", specta(type = Option<specta_typescript::Number>))]
    pub opened_at: Option<i64>,
    #[cfg_attr(feature = "specta", specta(type = Option<specta_typescript::Number>))]
    pub trashed_at: Option<i64>,
    /// Library skill the agent follows on every run in this project.
    pub skill_id: Option<String>,
    /// The project drafts this design system (created or edited with the agent);
    /// "Save to library" writes it back.
    pub ds_draft: Option<String>,
}

impl ProjectRow {
    /// A new row with fresh timestamps. `id` may be reused when relinking a folder.
    pub fn new(id: Option<String>, name: &str, kind: ProjectKind, root: &str) -> Self {
        let now = now_ms();
        Self {
            id: id.unwrap_or_else(new_id),
            name: name.to_string(),
            kind,
            design_system_id: None,
            model_id: None,
            root: root.to_string(),
            entry: "index.html".into(),
            brief: None,
            head_revision_id: None,
            created_at: now,
            updated_at: now,
            opened_at: None,
            trashed_at: None,
            skill_id: None,
            ds_draft: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ChatRow {
    pub id: String,
    pub project_id: String,
    pub title: String,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub created_at: i64,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub updated_at: i64,
}

const PROJECT_COLS: &str = "id, name, kind, design_system_id, model_id, root, entry, brief, head_revision_id, created_at, updated_at, opened_at, trashed_at, skill_id, ds_draft";

fn project_from_row(r: &Row<'_>) -> rusqlite::Result<ProjectRow> {
    Ok(ProjectRow {
        id: r.get(0)?,
        name: r.get(1)?,
        kind: ProjectKind::parse(&r.get::<_, String>(2)?),
        design_system_id: r.get(3)?,
        model_id: r.get(4)?,
        root: r.get(5)?,
        entry: r.get(6)?,
        brief: r.get(7)?,
        head_revision_id: r.get(8)?,
        created_at: r.get(9)?,
        updated_at: r.get(10)?,
        opened_at: r.get(11)?,
        trashed_at: r.get(12)?,
        skill_id: r.get(13)?,
        ds_draft: r.get(14)?,
    })
}

fn chat_from_row(r: &Row<'_>) -> rusqlite::Result<ChatRow> {
    Ok(ChatRow {
        id: r.get(0)?,
        project_id: r.get(1)?,
        title: r.get(2)?,
        created_at: r.get(3)?,
        updated_at: r.get(4)?,
    })
}

impl Store {
    /// The library skill the project follows (None: none).
    pub fn set_project_skill(&self, id: &str, skill_id: Option<&str>) -> Result<()> {
        self.conn().execute(
            "UPDATE projects SET skill_id = ?2 WHERE id = ?1",
            params![id, skill_id],
        )?;
        Ok(())
    }

    /// Mark the project as drafting this design system (None: an ordinary project).
    pub fn set_project_ds_draft(&self, id: &str, ds: Option<&str>) -> Result<()> {
        self.conn().execute(
            "UPDATE projects SET ds_draft = ?2 WHERE id = ?1",
            params![id, ds],
        )?;
        Ok(())
    }

    /// Projects (not trashed) that use a design system.
    pub fn projects_using(&self, design_system_id: &str) -> Result<Vec<ProjectRow>> {
        let mut st = self.conn().prepare(&format!(
            "SELECT {PROJECT_COLS} FROM projects WHERE design_system_id = ?1 AND trashed_at IS NULL ORDER BY updated_at DESC"
        ))?;
        let rows = st
            .query_map(params![design_system_id], project_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn insert_project(&self, p: &ProjectRow) -> Result<()> {
        self.conn().execute(
            &format!("INSERT INTO projects ({PROJECT_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)"),
            params![
                p.id,
                p.name,
                p.kind.as_str(),
                p.design_system_id,
                p.model_id,
                p.root,
                p.entry,
                p.brief,
                p.head_revision_id,
                p.created_at,
                p.updated_at,
                p.opened_at,
                p.trashed_at,
                p.skill_id,
                p.ds_draft
            ],
        )?;
        Ok(())
    }

    pub fn project(&self, id: &str) -> Result<ProjectRow> {
        self.conn()
            .query_row(
                &format!("SELECT {PROJECT_COLS} FROM projects WHERE id = ?1"),
                [id],
                project_from_row,
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("project {id}")))
    }

    pub fn find_project(&self, id: &str) -> Result<Option<ProjectRow>> {
        Ok(self
            .conn()
            .query_row(
                &format!("SELECT {PROJECT_COLS} FROM projects WHERE id = ?1"),
                [id],
                project_from_row,
            )
            .optional()?)
    }

    pub fn find_project_by_root(&self, root: &str) -> Result<Option<ProjectRow>> {
        Ok(self
            .conn()
            .query_row(
                &format!(
                    "SELECT {PROJECT_COLS} FROM projects WHERE root = ?1 AND trashed_at IS NULL"
                ),
                [root],
                project_from_row,
            )
            .optional()?)
    }

    /// Projects not in the Trash, most recently edited first.
    pub fn list_projects(&self) -> Result<Vec<ProjectRow>> {
        let mut stmt = self.conn().prepare(&format!(
            "SELECT {PROJECT_COLS} FROM projects WHERE trashed_at IS NULL ORDER BY updated_at DESC"
        ))?;
        let rows = stmt.query_map([], project_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn rename_project(&self, id: &str, name: &str, root: &str) -> Result<()> {
        let n = self.conn().execute(
            "UPDATE projects SET name = ?2, root = ?3 WHERE id = ?1",
            params![id, name, root],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound(format!("project {id}")));
        }
        Ok(())
    }

    /// Point a project at a (moved) folder and bring it back from the Trash.
    pub fn relink_project(&self, id: &str, root: &str) -> Result<()> {
        self.conn().execute(
            "UPDATE projects SET root = ?2, trashed_at = NULL WHERE id = ?1",
            params![id, root],
        )?;
        Ok(())
    }

    /// Move HEAD. `edited` also bumps `updated_at`.
    pub fn set_project_head(&self, id: &str, revision_id: &str, edited: bool) -> Result<()> {
        if edited {
            self.conn().execute(
                "UPDATE projects SET head_revision_id = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, revision_id, now_ms()],
            )?;
        } else {
            self.conn().execute(
                "UPDATE projects SET head_revision_id = ?2 WHERE id = ?1",
                params![id, revision_id],
            )?;
        }
        Ok(())
    }

    pub fn mark_project_opened(&self, id: &str) -> Result<()> {
        self.conn().execute(
            "UPDATE projects SET opened_at = ?2 WHERE id = ?1",
            params![id, now_ms()],
        )?;
        Ok(())
    }

    pub fn set_project_trashed(&self, id: &str, trashed: bool) -> Result<()> {
        self.conn().execute(
            "UPDATE projects SET trashed_at = ?2 WHERE id = ?1",
            params![id, trashed.then(now_ms)],
        )?;
        Ok(())
    }

    /// The project's first chat, created if there is none yet.
    pub fn ensure_chat(&self, project_id: &str) -> Result<ChatRow> {
        let existing = self
            .conn()
            .query_row(
                "SELECT id, project_id, title, created_at, updated_at FROM chats
                 WHERE project_id = ?1 ORDER BY created_at LIMIT 1",
                [project_id],
                chat_from_row,
            )
            .optional()?;
        if let Some(c) = existing {
            return Ok(c);
        }
        let now = now_ms();
        let chat = ChatRow {
            id: new_id(),
            project_id: project_id.to_string(),
            title: "Chat".into(),
            created_at: now,
            updated_at: now,
        };
        self.conn().execute(
            "INSERT INTO chats (id, project_id, title, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![chat.id, chat.project_id, chat.title, chat.created_at, chat.updated_at],
        )?;
        Ok(chat)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_round_trip_and_trash() {
        let s = Store::open_in_memory().unwrap();
        let mut p = ProjectRow::new(None, "Fieldnote", ProjectKind::Landing, "/tmp/fieldnote");
        p.design_system_id = Some("editorial".into());
        p.brief = Some("A landing page".into());
        s.insert_project(&p).unwrap();
        assert_eq!(s.project(&p.id).unwrap(), p);
        assert_eq!(s.list_projects().unwrap().len(), 1);
        assert_eq!(
            s.find_project_by_root("/tmp/fieldnote")
                .unwrap()
                .unwrap()
                .id,
            p.id
        );

        s.rename_project(&p.id, "Fieldnote 2", "/tmp/fieldnote-2")
            .unwrap();
        assert_eq!(s.project(&p.id).unwrap().root, "/tmp/fieldnote-2");

        s.set_project_trashed(&p.id, true).unwrap();
        assert!(s.list_projects().unwrap().is_empty());
        assert!(s.project(&p.id).unwrap().trashed_at.is_some());
        s.relink_project(&p.id, "/elsewhere/fieldnote").unwrap();
        let back = s.project(&p.id).unwrap();
        assert!(back.trashed_at.is_none());
        assert_eq!(back.root, "/elsewhere/fieldnote");

        let c1 = s.ensure_chat(&p.id).unwrap();
        let c2 = s.ensure_chat(&p.id).unwrap();
        assert_eq!(c1, c2);
    }
}
