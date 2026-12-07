//! Revisions: a full manifest of a project's files (path → content hash) at one
//! point, linked to its parent. Undo/redo move the project's HEAD along this tree;
//! a new edit after an undo starts a branch.

use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::{Result, Store, StoreError, new_id, now_ms};

/// What made a revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum RevisionSource {
    /// Project created (template or duplicate).
    #[default]
    Create,
    /// An existing folder was imported.
    Import,
    /// An edit in the preview (text, styles, …).
    Manual,
    /// An edit in the code view.
    Code,
    /// An agent run.
    Agent,
    /// Files changed outside Kiln.
    External,
    /// A restored older revision.
    Restore,
}

impl RevisionSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Import => "import",
            Self::Manual => "manual",
            Self::Code => "code",
            Self::Agent => "agent",
            Self::External => "external",
            Self::Restore => "restore",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "import" => Self::Import,
            "manual" => Self::Manual,
            "code" => Self::Code,
            "agent" => Self::Agent,
            "external" => Self::External,
            "restore" => Self::Restore,
            _ => Self::Create,
        }
    }
}

/// One file in a revision's manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FileEntry {
    /// Relative, `/`-separated.
    pub path: String,
    /// BLAKE3 hex of the content.
    pub hash: String,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RevisionRow {
    pub id: String,
    pub project_id: String,
    pub parent_id: Option<String>,
    /// 1, 2, 3… per project.
    pub seq: u32,
    pub source: RevisionSource,
    pub label: String,
    pub checkpoint: Option<String>,
    /// What's in a checkpoint, in the user's words.
    pub note: Option<String>,
    pub run_id: Option<String>,
    pub files_added: u32,
    pub files_changed: u32,
    pub files_removed: u32,
    /// Changed paths (at most 50).
    pub paths: Vec<String>,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub created_at: i64,
}

/// What to record; `seq`, `id` and the timestamp are assigned on insert.
#[derive(Debug, Clone, Default)]
pub struct NewRevision {
    pub project_id: String,
    pub parent_id: Option<String>,
    pub source: RevisionSource,
    pub label: String,
    pub run_id: Option<String>,
    pub files_added: u32,
    pub files_changed: u32,
    pub files_removed: u32,
    pub paths: Vec<String>,
}

const REV_COLS: &str = "id, project_id, parent_id, seq, source, label, checkpoint, run_id, files_added, files_changed, files_removed, paths, created_at, checkpoint_note";

fn rev_from_row(r: &Row<'_>) -> rusqlite::Result<RevisionRow> {
    let paths: String = r.get(11)?;
    Ok(RevisionRow {
        id: r.get(0)?,
        project_id: r.get(1)?,
        parent_id: r.get(2)?,
        seq: r.get(3)?,
        source: RevisionSource::parse(&r.get::<_, String>(4)?),
        label: r.get(5)?,
        checkpoint: r.get(6)?,
        run_id: r.get(7)?,
        files_added: r.get(8)?,
        files_changed: r.get(9)?,
        files_removed: r.get(10)?,
        paths: serde_json::from_str(&paths).unwrap_or_default(),
        created_at: r.get(12)?,
        note: r.get(13)?,
    })
}

/// The message that started an agent run, and the model that ran it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunBrief {
    pub prompt: String,
    pub model: String,
    pub provider: String,
}

impl Store {
    /// Record a revision with its full manifest and make it the project's HEAD.
    pub fn set_revision_label(&self, id: &str, label: &str) -> Result<()> {
        self.conn().execute(
            "UPDATE revisions SET label = ?2 WHERE id = ?1",
            params![id, label],
        )?;
        Ok(())
    }

    /// Name a revision as a checkpoint (or clear the name with `None`).
    pub fn set_checkpoint(&self, id: &str, name: Option<&str>, note: Option<&str>) -> Result<()> {
        let n = self.conn().execute(
            "UPDATE revisions SET checkpoint = ?2, checkpoint_note = ?3 WHERE id = ?1",
            params![id, name, note],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound(format!("revision {id}")));
        }
        Ok(())
    }

    /// The prompt and model of an agent run, for History.
    pub fn run_brief(&self, run_id: &str) -> Result<Option<RunBrief>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT COALESCE((SELECT text FROM messages WHERE run_id = r.id AND role = 'user' ORDER BY seq LIMIT 1), ''), \
                 r.model_name, r.provider_name FROM runs r WHERE r.id = ?1",
                [run_id],
                |r| {
                    Ok(RunBrief {
                        prompt: r.get(0)?,
                        model: r.get(1)?,
                        provider: r.get(2)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn insert_revision(&self, rev: NewRevision, files: &[FileEntry]) -> Result<RevisionRow> {
        let tx = self.conn().unchecked_transaction()?;
        let seq: u32 = tx.query_row(
            "SELECT COALESCE(MAX(seq), 0) + 1 FROM revisions WHERE project_id = ?1",
            [&rev.project_id],
            |r| r.get(0),
        )?;
        let mut paths = rev.paths;
        paths.truncate(50);
        let row = RevisionRow {
            id: new_id(),
            project_id: rev.project_id,
            parent_id: rev.parent_id,
            seq,
            source: rev.source,
            label: rev.label,
            checkpoint: None,
            note: None,
            run_id: rev.run_id,
            files_added: rev.files_added,
            files_changed: rev.files_changed,
            files_removed: rev.files_removed,
            paths,
            created_at: now_ms(),
        };
        tx.execute(
            &format!("INSERT INTO revisions ({REV_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)"),
            params![
                row.id,
                row.project_id,
                row.parent_id,
                row.seq,
                row.source.as_str(),
                row.label,
                row.checkpoint,
                row.run_id,
                row.files_added,
                row.files_changed,
                row.files_removed,
                serde_json::to_string(&row.paths)?,
                row.created_at,
                row.note
            ],
        )?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO revision_files (revision_id, path, hash, size) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for f in files {
                stmt.execute(params![row.id, f.path, f.hash, f.size as i64])?;
            }
        }
        tx.execute(
            "UPDATE projects SET head_revision_id = ?2, updated_at = ?3 WHERE id = ?1",
            params![row.project_id, row.id, row.created_at],
        )?;
        tx.commit()?;
        Ok(row)
    }

    pub fn revision(&self, id: &str) -> Result<RevisionRow> {
        self.conn()
            .query_row(
                &format!("SELECT {REV_COLS} FROM revisions WHERE id = ?1"),
                [id],
                rev_from_row,
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("revision {id}")))
    }

    /// The revision's manifest, sorted by path.
    pub fn revision_files(&self, id: &str) -> Result<Vec<FileEntry>> {
        let mut stmt = self.conn().prepare(
            "SELECT path, hash, size FROM revision_files WHERE revision_id = ?1 ORDER BY path",
        )?;
        let rows = stmt.query_map([id], |r| {
            Ok(FileEntry {
                path: r.get(0)?,
                hash: r.get(1)?,
                size: r.get::<_, i64>(2)? as u64,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Revisions whose parent is `id`, newest first (the first one is what redo restores).
    pub fn revision_children(&self, id: &str) -> Result<Vec<RevisionRow>> {
        let mut stmt = self.conn().prepare(&format!(
            "SELECT {REV_COLS} FROM revisions WHERE parent_id = ?1 ORDER BY seq DESC"
        ))?;
        let rows = stmt.query_map([id], rev_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A project's revisions, newest first.
    pub fn list_revisions(&self, project_id: &str, limit: u32) -> Result<Vec<RevisionRow>> {
        let mut stmt = self.conn().prepare(&format!(
            "SELECT {REV_COLS} FROM revisions WHERE project_id = ?1 ORDER BY seq DESC LIMIT ?2"
        ))?;
        let rows = stmt.query_map(params![project_id, limit.clamp(1, 10_000)], rev_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn count_revisions(&self, project_id: &str) -> Result<u32> {
        Ok(self.conn().query_row(
            "SELECT COUNT(*) FROM revisions WHERE project_id = ?1",
            [project_id],
            |r| r.get(0),
        )?)
    }
}

impl Store {
    /// Every blob hash a revision still lists (storage clean-up keeps these).
    pub fn referenced_hashes(&self) -> Result<std::collections::HashSet<String>> {
        let mut stmt = self
            .conn()
            .prepare("SELECT DISTINCT hash FROM revision_files")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ProjectKind, ProjectRow};

    fn file(path: &str, hash: &str) -> FileEntry {
        FileEntry {
            path: path.into(),
            hash: hash.into(),
            size: 3,
        }
    }

    #[test]
    fn revisions_form_a_tree_and_move_head() {
        let s = Store::open_in_memory().unwrap();
        let p = ProjectRow::new(None, "P", ProjectKind::Prototype, "/tmp/p");
        s.insert_project(&p).unwrap();

        let r1 = s
            .insert_revision(
                NewRevision {
                    project_id: p.id.clone(),
                    label: "Created".into(),
                    files_added: 2,
                    paths: vec!["index.html".into(), "styles.css".into()],
                    ..Default::default()
                },
                &[file("index.html", "a"), file("styles.css", "b")],
            )
            .unwrap();
        assert_eq!(r1.seq, 1);
        assert_eq!(
            s.project(&p.id).unwrap().head_revision_id.as_deref(),
            Some(r1.id.as_str())
        );

        let r2 = s
            .insert_revision(
                NewRevision {
                    project_id: p.id.clone(),
                    parent_id: Some(r1.id.clone()),
                    source: RevisionSource::Code,
                    label: "Edited styles.css".into(),
                    files_changed: 1,
                    paths: vec!["styles.css".into()],
                    ..Default::default()
                },
                &[file("index.html", "a"), file("styles.css", "c")],
            )
            .unwrap();
        // A branch from r1 (after an undo).
        let r3 = s
            .insert_revision(
                NewRevision {
                    project_id: p.id.clone(),
                    parent_id: Some(r1.id.clone()),
                    source: RevisionSource::Manual,
                    label: "Edited text".into(),
                    ..Default::default()
                },
                &[file("index.html", "d"), file("styles.css", "b")],
            )
            .unwrap();
        assert_eq!((r2.seq, r3.seq), (2, 3));
        let kids = s.revision_children(&r1.id).unwrap();
        assert_eq!(
            kids.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            [r3.id.as_str(), r2.id.as_str()]
        );
        assert_eq!(s.revision(&r2.id).unwrap().paths, ["styles.css"]);
        assert_eq!(
            s.revision_files(&r2.id).unwrap(),
            [file("index.html", "a"), file("styles.css", "c")]
        );
        assert_eq!(s.count_revisions(&p.id).unwrap(), 3);
        assert_eq!(s.list_revisions(&p.id, 2).unwrap()[0].id, r3.id);

        s.set_project_head(&p.id, &r1.id, false).unwrap();
        assert_eq!(
            s.project(&p.id).unwrap().head_revision_id.as_deref(),
            Some(r1.id.as_str())
        );
    }
}
