//! Manual edits the agent should ask about before changing (Settings → Agent →
//! "Ask before overwriting manual edits").

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::{Result, Store, now_ms};

/// Most kept edits per project; older ones are forgotten.
const MAX_PER_PROJECT: u32 = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualEdit {
    pub file: String,
    /// Text the edit left in the file.
    pub snippet: String,
    /// What was edited, e.g. `color of h1.title`.
    pub what: String,
}

impl Store {
    /// Remember an edit. A newer edit of the same thing replaces the older one.
    pub fn add_manual_edit(&self, project_id: &str, e: &ManualEdit) -> Result<()> {
        let c = self.conn();
        c.execute(
            "DELETE FROM manual_edits WHERE project_id = ?1 AND file = ?2 AND what = ?3",
            params![project_id, e.file, e.what],
        )?;
        c.execute(
            "INSERT INTO manual_edits (project_id, file, snippet, what, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![project_id, e.file, e.snippet, e.what, now_ms()],
        )?;
        c.execute(
            "DELETE FROM manual_edits WHERE project_id = ?1 AND id NOT IN
               (SELECT id FROM manual_edits WHERE project_id = ?1 ORDER BY id DESC LIMIT ?2)",
            params![project_id, MAX_PER_PROJECT],
        )?;
        Ok(())
    }

    /// Oldest first.
    pub fn manual_edits(&self, project_id: &str) -> Result<Vec<ManualEdit>> {
        let c = self.conn();
        let mut st = c.prepare(
            "SELECT file, snippet, what FROM manual_edits WHERE project_id = ?1 ORDER BY id",
        )?;
        let rows = st
            .query_map([project_id], |r| {
                Ok(ManualEdit {
                    file: r.get(0)?,
                    snippet: r.get(1)?,
                    what: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Forget edits: all of them, or those whose description is in `whats`.
    pub fn forget_manual_edits(&self, project_id: &str, whats: Option<&[String]>) -> Result<()> {
        let c = self.conn();
        match whats {
            None => {
                c.execute(
                    "DELETE FROM manual_edits WHERE project_id = ?1",
                    [project_id],
                )?;
            }
            Some(list) => {
                for w in list {
                    c.execute(
                        "DELETE FROM manual_edits WHERE project_id = ?1 AND what = ?2",
                        params![project_id, w],
                    )?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_latest_edit_per_thing() {
        let s = Store::open_in_memory().unwrap();
        let p = crate::ProjectRow::new(None, "P", crate::ProjectKind::Landing, "/tmp/p");
        s.insert_project(&p).unwrap();
        let e = |snippet: &str, what: &str| ManualEdit {
            file: "index.html".into(),
            snippet: snippet.into(),
            what: what.into(),
        };
        s.add_manual_edit(&p.id, &e("color: red", "color of h1"))
            .unwrap();
        s.add_manual_edit(&p.id, &e("padding: 8px", "padding of p"))
            .unwrap();
        s.add_manual_edit(&p.id, &e("color: blue", "color of h1"))
            .unwrap();
        let got = s.manual_edits(&p.id).unwrap();
        assert_eq!(
            got,
            [
                e("padding: 8px", "padding of p"),
                e("color: blue", "color of h1")
            ]
        );
        s.forget_manual_edits(&p.id, Some(&["padding of p".to_string()]))
            .unwrap();
        assert_eq!(s.manual_edits(&p.id).unwrap().len(), 1);
        s.forget_manual_edits(&p.id, None).unwrap();
        assert!(s.manual_edits(&p.id).unwrap().is_empty());
    }
}
