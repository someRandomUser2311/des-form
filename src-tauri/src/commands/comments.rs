//! Comments on elements for the agent (requirements §6.5): left in the preview,
//! shown as numbered pins, sent to the agent, then resolved, flagged for
//! review or orphaned. Each comment keeps an anchor per element so it can find
//! the element again after the page changes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kiln_core::KilnError;
use kiln_sourcemap::Anchor;
use kiln_store::{CommentRow, CommentStatus, Store};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::State;

use super::agent::RuntimeNode;
use crate::state::{AppState, db_err};

/// Longest comment.
const MAX_BODY: usize = 4_000;
const MAX_QUOTE: usize = 500;
const MAX_TARGETS: usize = 20;

/// An element a comment is about, as stored (JSON in the comments table).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StoredTarget {
    /// Its id now (`e12`); None once it can't be found.
    pub element_id: Option<String>,
    pub label: String,
    pub line: Option<u32>,
    pub end_line: Option<u32>,
    /// Made by the page's script: found through its nearest ancestor with source.
    #[serde(default)]
    pub runtime: Option<StoredRuntime>,
    /// For a runtime element, its ancestor's anchor.
    #[serde(default)]
    pub anchor: Option<Anchor>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StoredRuntime {
    pub selector: String,
    pub html: String,
}

/// The animation moment a comment is pinned to (Animate, AN-15).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MotionAnchor {
    pub scene_id: String,
    pub track_id: String,
    /// Seconds from the start of the scene.
    #[specta(type = specta_typescript::Number)]
    pub at: f64,
    /// The track's selector when the comment was left.
    pub selector: String,
}

impl MotionAnchor {
    fn clean(mut self) -> Result<Self, KilnError> {
        if !self.at.is_finite() || !(0.0..=600.0).contains(&self.at) {
            return Err(KilnError::Invalid(
                "the comment's time is out of range".into(),
            ));
        }
        self.at = (self.at * 1000.0).round() / 1000.0;
        for v in [&mut self.scene_id, &mut self.track_id, &mut self.selector] {
            if v.is_empty() || v.chars().count() > 300 {
                return Err(KilnError::Invalid("the comment's track is invalid".into()));
            }
        }
        Ok(self)
    }
}

pub(crate) fn motion_of(row: &CommentRow) -> Option<MotionAnchor> {
    row.motion
        .as_deref()
        .and_then(|m| serde_json::from_str(m).ok())
}

/// Whether a track still exists in the project's motion.json.
fn track_exists(root: &Path, track_id: &str) -> Option<bool> {
    let text = std::fs::read_to_string(root.join(kiln_motion::SPEC_FILE)).ok()?;
    let spec: serde_json::Value = serde_json::from_str(&text).ok()?;
    Some(
        spec.get("scenes")?
            .as_array()?
            .iter()
            .filter_map(|s| s.get("tracks")?.as_array())
            .flatten()
            .any(|t| t.get("id").and_then(|i| i.as_str()) == Some(track_id)),
    )
}

/// An element a comment is about, as the Studio shows it.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CommentTarget {
    /// Where the pin goes (for a runtime element, its nearest ancestor with source).
    pub element_id: Option<String>,
    pub label: String,
    pub line: Option<u32>,
    pub end_line: Option<u32>,
    pub runtime: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Comment {
    pub id: String,
    pub n: u32,
    pub file: String,
    pub body: String,
    pub quote: Option<String>,
    pub targets: Vec<CommentTarget>,
    pub status: CommentStatus,
    /// The run it was last sent with.
    pub run_id: Option<String>,
    /// Why it needs review, or what happened to it.
    pub note: Option<String>,
    /// Pinned to a moment of an animation.
    pub motion: Option<MotionAnchor>,
    #[specta(type = specta_typescript::Number)]
    pub created_at: i64,
    #[specta(type = specta_typescript::Number)]
    pub updated_at: i64,
}

pub(crate) fn targets_of(row: &CommentRow) -> Vec<StoredTarget> {
    serde_json::from_str(&row.targets).unwrap_or_default()
}

fn to_view(row: &CommentRow) -> Comment {
    Comment {
        id: row.id.clone(),
        n: row.n,
        file: row.file.clone(),
        body: row.body.clone(),
        quote: row.quote.clone(),
        targets: targets_of(row)
            .into_iter()
            .map(|t| CommentTarget {
                element_id: t.element_id,
                label: t.label,
                line: t.line,
                end_line: t.end_line,
                runtime: t.runtime.is_some(),
            })
            .collect(),
        status: row.status,
        run_id: row.run_id.clone(),
        note: row.note.clone(),
        motion: motion_of(row),
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

fn preview_err(e: kiln_preview::PreviewError) -> KilnError {
    match e {
        kiln_preview::PreviewError::NotFound => KilnError::NotFound("element".into()),
        kiln_preview::PreviewError::Forbidden => {
            KilnError::Invalid("path is outside the project".into())
        }
        e => KilnError::Internal(e.to_string()),
    }
}

fn project_root(store: &Store, project_id: &str) -> Result<PathBuf, KilnError> {
    let p = store.project(project_id).map_err(db_err)?;
    Ok(PathBuf::from(p.root))
}

/// Find every comment's elements again and update ids, lines and statuses: a
/// comment whose elements are all gone is orphaned, and one whose element is
/// back (an undo) is open again. Returns the comments, by number.
pub(crate) fn reconcile(
    store: &Store,
    project_id: &str,
    root: &Path,
) -> Result<Vec<CommentRow>, KilnError> {
    let mut rows = store.comments(project_id).map_err(db_err)?;
    // Time-pinned comments follow their animation track.
    for row in rows.iter_mut() {
        let Some(m) = motion_of(row) else { continue };
        let Some(exists) = track_exists(root, &m.track_id) else {
            continue;
        };
        let before = (row.status, row.note.clone());
        if !exists
            && matches!(
                row.status,
                CommentStatus::Open | CommentStatus::Sent | CommentStatus::Review
            )
        {
            row.status = CommentStatus::Orphaned;
            row.note = Some("Its animation track was removed.".into());
        } else if exists && row.status == CommentStatus::Orphaned && targets_of(row).is_empty() {
            row.status = CommentStatus::Open;
            row.note = None;
        }
        if before != (row.status, row.note.clone()) {
            store.update_comment(row).map_err(db_err)?;
        }
    }
    let mut by_file: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, r) in rows.iter().enumerate() {
        by_file.entry(r.file.clone()).or_default().push(i);
    }
    for (file, idx) in by_file {
        // Every anchor of every comment on this page, in one pass over the file.
        let mut anchors = vec![];
        let mut owners = vec![];
        let mut targets: Vec<Vec<StoredTarget>> =
            idx.iter().map(|&i| targets_of(&rows[i])).collect();
        for (k, ts) in targets.iter().enumerate() {
            for (j, t) in ts.iter().enumerate() {
                if let Some(a) = &t.anchor {
                    anchors.push(a.clone());
                    owners.push((k, j));
                }
            }
        }
        let found = match kiln_preview::locate_anchors(root, &file, &anchors) {
            Ok(f) => f,
            Err(e) => {
                tracing::warn!(%file, error = %e, "couldn't re-anchor comments");
                continue;
            }
        };
        for ((k, j), hit) in owners.into_iter().zip(found) {
            let t = &mut targets[k][j];
            match hit {
                Some((anchor, at)) => {
                    t.element_id = Some(at.id);
                    t.line = Some(at.line);
                    t.end_line = Some(at.end_line);
                    if t.runtime.is_none() {
                        t.label = at.label;
                    }
                    t.anchor = Some(anchor);
                }
                None => {
                    t.element_id = None;
                    t.line = None;
                    t.end_line = None;
                }
            }
        }
        for (k, &i) in idx.iter().enumerate() {
            let ts = &targets[k];
            let anchored = ts.iter().filter(|t| t.anchor.is_some()).count();
            let present = ts.iter().filter(|t| t.element_id.is_some()).count();
            let row = &mut rows[i];
            let before = (row.status, row.note.clone(), row.targets.clone());
            if anchored > 0 && present == 0 {
                if matches!(
                    row.status,
                    CommentStatus::Open | CommentStatus::Sent | CommentStatus::Review
                ) {
                    row.status = CommentStatus::Orphaned;
                    row.note = Some("Its element was removed.".into());
                }
            } else if row.status == CommentStatus::Orphaned && present > 0 {
                row.status = CommentStatus::Open;
                row.note = None;
            }
            row.targets = serde_json::to_string(ts).unwrap_or_else(|_| "[]".into());
            if before != (row.status, row.note.clone(), row.targets.clone()) {
                store.update_comment(row).map_err(db_err)?;
            }
        }
    }
    Ok(rows)
}

/// A comment's elements, for the agent: where they are and what they look like.
pub(crate) struct ForAgent {
    pub row: CommentRow,
    pub targets: Vec<StoredTarget>,
}

/// Comments to send, found again in the current files and marked as sent with `run_id`.
pub(crate) fn take_for_run(
    store: &Store,
    project_id: &str,
    root: &Path,
    ids: &[String],
    run_id: &str,
) -> Result<Vec<ForAgent>, KilnError> {
    let rows = reconcile(store, project_id, root)?;
    let mut out = vec![];
    for id in ids {
        let Some(row) = rows.iter().find(|r| &r.id == id) else {
            return Err(KilnError::NotFound(format!("comment {id}")));
        };
        if row.status == CommentStatus::Orphaned {
            return Err(KilnError::Invalid(format!(
                "comment #{}'s element no longer exists",
                row.n
            )));
        }
        let mut row = row.clone();
        row.status = CommentStatus::Sent;
        row.run_id = Some(run_id.to_string());
        row.note = None;
        store.update_comment(&row).map_err(db_err)?;
        out.push(ForAgent {
            targets: targets_of(&row),
            row,
        });
    }
    out.sort_by_key(|c| c.row.n);
    Ok(out)
}

/// How a run ended, for its comments.
pub(crate) enum RunEndKind {
    /// Finished: use the agent's reports.
    Done,
    /// Stopped at a limit: reports so far count, the rest need review.
    Limit,
    /// Cancelled, failed, or stopped to ask: the comments are open again.
    Interrupted,
}

/// After a run: resolved or flagged for review by what the agent reported,
/// orphaned when the element is gone, or open again if the run didn't finish.
pub(crate) fn settle_after_run(
    store: &Store,
    project_id: &str,
    root: &Path,
    run_id: &str,
    end: RunEndKind,
    reports: &[kiln_agent::CommentReport],
    wrote: bool,
) -> Result<(), KilnError> {
    let rows = reconcile(store, project_id, root)?;
    for mut row in rows {
        if row.run_id.as_deref() != Some(run_id) || row.status != CommentStatus::Sent {
            continue;
        }
        let report = reports.iter().find(|r| r.n == row.n);
        (row.status, row.note) = match (&end, report) {
            (RunEndKind::Interrupted, _) => (CommentStatus::Open, None),
            (_, Some(r)) if r.resolved => (CommentStatus::Resolved, r.note.clone()),
            (_, Some(r)) => (
                CommentStatus::Review,
                Some(
                    r.note
                        .clone()
                        .unwrap_or_else(|| "The agent couldn't do this.".into()),
                ),
            ),
            (RunEndKind::Limit, None) => (
                CommentStatus::Review,
                Some("The run stopped at its limit before getting to this.".into()),
            ),
            (RunEndKind::Done, None) if wrote => (
                CommentStatus::Review,
                Some("The agent changed files but didn't say whether this is done.".into()),
            ),
            (RunEndKind::Done, None) => (
                CommentStatus::Review,
                Some("The agent didn't change anything for this.".into()),
            ),
        };
        store.update_comment(&row).map_err(db_err)?;
    }
    Ok(())
}

#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct NewTarget {
    pub element_id: String,
    /// Set for an element the page's own script created.
    #[serde(default)]
    pub runtime: Option<RuntimeNode>,
    /// What the chip shows, for a runtime element.
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct NewComment {
    pub file: String,
    pub targets: Vec<NewTarget>,
    pub body: String,
    /// The text selected in the element, when the comment is about part of it.
    #[serde(default)]
    pub quote: Option<String>,
    /// Pinned to a moment of an animation (then `targets` may be empty).
    #[serde(default)]
    pub motion: Option<MotionAnchor>,
}

/// Anchors for the new comment's elements.
fn new_targets(
    root: &Path,
    file: &str,
    req: &[NewTarget],
    motion: bool,
) -> Result<Vec<StoredTarget>, KilnError> {
    if req.is_empty() && motion {
        return Ok(vec![]);
    }
    if req.is_empty() {
        return Err(KilnError::Invalid("select an element to comment on".into()));
    }
    if req.len() > MAX_TARGETS {
        return Err(KilnError::Invalid(format!(
            "a comment can be about at most {MAX_TARGETS} elements"
        )));
    }
    let mut out = vec![];
    for t in req {
        if let Some(rt) = &t.runtime {
            let ancestor = rt.anchor_id.as_deref().and_then(|a| {
                kiln_preview::anchor_elements(root, file, &[a.to_string()])
                    .ok()
                    .and_then(|mut v| v.pop())
            });
            out.push(StoredTarget {
                element_id: ancestor.as_ref().map(|(_, l)| l.id.clone()),
                label: t
                    .label
                    .clone()
                    .unwrap_or_else(|| "runtime element".into())
                    .chars()
                    .take(120)
                    .collect(),
                line: ancestor.as_ref().map(|(_, l)| l.line),
                end_line: ancestor.as_ref().map(|(_, l)| l.end_line),
                runtime: Some(StoredRuntime {
                    selector: rt.selector.chars().take(1000).collect(),
                    html: rt.html.chars().take(4000).collect(),
                }),
                anchor: ancestor.map(|(a, _)| a),
            });
        } else {
            let (anchor, at) =
                kiln_preview::anchor_elements(root, file, std::slice::from_ref(&t.element_id))
                    .map_err(preview_err)?
                    .pop()
                    .ok_or_else(|| KilnError::NotFound("element".into()))?;
            out.push(StoredTarget {
                element_id: Some(at.id),
                label: at.label,
                line: Some(at.line),
                end_line: Some(at.end_line),
                runtime: None,
                anchor: Some(anchor),
            });
        }
    }
    Ok(out)
}

fn clean_body(body: &str) -> Result<String, KilnError> {
    let body = body.trim();
    if body.is_empty() {
        return Err(KilnError::Invalid("write the comment first".into()));
    }
    if body.chars().count() > MAX_BODY {
        return Err(KilnError::Invalid("the comment is too long".into()));
    }
    Ok(body.to_string())
}

/// The project's comments, with their elements found again in the current files.
#[tauri::command]
#[specta::specta]
pub fn comments_list(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<Comment>, KilnError> {
    let store = state.store();
    let root = project_root(&store, &project_id)?;
    Ok(reconcile(&store, &project_id, &root)?
        .iter()
        .map(to_view)
        .collect())
}

#[tauri::command]
#[specta::specta]
pub fn comment_add(
    state: State<'_, AppState>,
    project_id: String,
    comment: NewComment,
) -> Result<Comment, KilnError> {
    let store = state.store();
    let root = project_root(&store, &project_id)?;
    let body = clean_body(&comment.body)?;
    kiln_preview::resolve_file(&root, &comment.file).map_err(preview_err)?;
    let motion = comment.motion.map(MotionAnchor::clean).transpose()?;
    if let Some(m) = &motion
        && track_exists(&root, &m.track_id) != Some(true)
    {
        return Err(KilnError::NotFound(format!(
            "animation track {}",
            m.track_id
        )));
    }
    let targets = new_targets(&root, &comment.file, &comment.targets, motion.is_some())?;
    let quote = comment
        .quote
        .map(|q| q.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|q| !q.is_empty())
        .map(|q| q.chars().take(MAX_QUOTE).collect());
    let mut row = CommentRow::new(
        &project_id,
        &comment.file,
        &body,
        quote,
        serde_json::to_string(&targets).map_err(|e| KilnError::Internal(e.to_string()))?,
    );
    row.motion = motion
        .map(|m| serde_json::to_string(&m))
        .transpose()
        .map_err(|e| KilnError::Internal(e.to_string()))?;
    store.insert_comment(&mut row).map_err(db_err)?;
    tracing::info!(project = %project_id, n = row.n, targets = targets.len(), "comment added");
    Ok(to_view(&row))
}

/// Edit a comment's text, or resolve / reopen it.
#[tauri::command]
#[specta::specta]
pub fn comment_update(
    state: State<'_, AppState>,
    id: String,
    body: Option<String>,
    status: Option<CommentStatus>,
) -> Result<Comment, KilnError> {
    let store = state.store();
    let mut row = store.comment(&id).map_err(db_err)?;
    if let Some(b) = body {
        row.body = clean_body(&b)?;
    }
    if let Some(s) = status {
        if !matches!(s, CommentStatus::Open | CommentStatus::Resolved) {
            return Err(KilnError::Invalid(
                "a comment can only be resolved or reopened".into(),
            ));
        }
        row.status = s;
        row.note = None;
    }
    store.update_comment(&row).map_err(db_err)?;
    Ok(to_view(&row))
}

#[tauri::command]
#[specta::specta]
pub fn comment_delete(state: State<'_, AppState>, id: String) -> Result<(), KilnError> {
    state.store().delete_comment(&id).map_err(db_err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orphaned_when_the_element_goes_and_back_after_an_undo() {
        let dir = tempfile::tempdir().unwrap();
        let page = "<body>\n<h1 class=\"title\">Hello</h1>\n<p class=\"lead\">Lead</p>\n</body>\n";
        std::fs::write(dir.path().join("index.html"), page).unwrap();
        let store = Store::open_in_memory().unwrap();
        let p = kiln_store::ProjectRow::new(
            None,
            "P",
            kiln_store::ProjectKind::Landing,
            &dir.path().to_string_lossy(),
        );
        store.insert_project(&p).unwrap();
        let targets = new_targets(
            dir.path(),
            "index.html",
            &[NewTarget {
                element_id: "e2".into(),
                runtime: None,
                label: None,
            }],
            false,
        )
        .unwrap();
        assert_eq!(targets[0].label, "p.lead");
        let mut row = CommentRow::new(
            &p.id,
            "index.html",
            "Warmer",
            None,
            serde_json::to_string(&targets).unwrap(),
        );
        store.insert_comment(&mut row).unwrap();

        // Sent, then the run removed the element.
        let sent = take_for_run(&store, &p.id, dir.path(), &[row.id.clone()], "run1").unwrap();
        assert_eq!(sent[0].row.status, CommentStatus::Sent);
        std::fs::write(
            dir.path().join("index.html"),
            page.replace("<p class=\"lead\">Lead</p>\n", ""),
        )
        .unwrap();
        settle_after_run(
            &store,
            &p.id,
            dir.path(),
            "run1",
            RunEndKind::Done,
            &[],
            true,
        )
        .unwrap();
        assert_eq!(
            store.comment(&row.id).unwrap().status,
            CommentStatus::Orphaned
        );

        // Undo brings it back.
        std::fs::write(dir.path().join("index.html"), page).unwrap();
        let rows = reconcile(&store, &p.id, dir.path()).unwrap();
        assert_eq!(rows[0].status, CommentStatus::Open);
        assert_eq!(targets_of(&rows[0])[0].element_id.as_deref(), Some("e2"));
    }

    #[test]
    fn reports_resolve_or_flag_for_review() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("index.html"),
            "<body><h1>A</h1><h2>B</h2><h3>C</h3></body>",
        )
        .unwrap();
        let store = Store::open_in_memory().unwrap();
        let p = kiln_store::ProjectRow::new(
            None,
            "P",
            kiln_store::ProjectKind::Landing,
            &dir.path().to_string_lossy(),
        );
        store.insert_project(&p).unwrap();
        let mut ids = vec![];
        for e in ["e1", "e2", "e3"] {
            let t = new_targets(
                dir.path(),
                "index.html",
                &[NewTarget {
                    element_id: e.into(),
                    runtime: None,
                    label: None,
                }],
                false,
            )
            .unwrap();
            let mut row = CommentRow::new(
                &p.id,
                "index.html",
                "Fix",
                None,
                serde_json::to_string(&t).unwrap(),
            );
            store.insert_comment(&mut row).unwrap();
            ids.push(row.id);
        }
        take_for_run(&store, &p.id, dir.path(), &ids, "r").unwrap();
        let reports = [
            kiln_agent::CommentReport {
                n: 1,
                resolved: true,
                note: None,
            },
            kiln_agent::CommentReport {
                n: 2,
                resolved: false,
                note: Some("Needs a photo".into()),
            },
        ];
        settle_after_run(
            &store,
            &p.id,
            dir.path(),
            "r",
            RunEndKind::Done,
            &reports,
            true,
        )
        .unwrap();
        let rows = store.comments(&p.id).unwrap();
        let got: Vec<_> = rows.iter().map(|r| (r.status, r.note.as_deref())).collect();
        assert_eq!(
            got,
            [
                (CommentStatus::Resolved, None),
                (CommentStatus::Review, Some("Needs a photo")),
                (
                    CommentStatus::Review,
                    Some("The agent changed files but didn't say whether this is done.")
                ),
            ]
        );
        // A cancelled run puts them back.
        take_for_run(&store, &p.id, dir.path(), &ids[2..], "r2").unwrap();
        settle_after_run(
            &store,
            &p.id,
            dir.path(),
            "r2",
            RunEndKind::Interrupted,
            &[],
            false,
        )
        .unwrap();
        assert_eq!(store.comment(&ids[2]).unwrap().status, CommentStatus::Open);
    }

    #[test]
    fn time_pinned_comments_follow_their_track() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.html"), "<body><h1>Hi</h1></body>").unwrap();
        let spec = r#"{"version":1,"scenes":[{"id":"load","trigger":{"type":"load"},"tracks":[{"id":"title","selector":"h1","duration":0.5,"keyframes":[]}]}]}"#;
        std::fs::write(dir.path().join("motion.json"), spec).unwrap();
        let store = Store::open_in_memory().unwrap();
        let p = kiln_store::ProjectRow::new(
            None,
            "P",
            kiln_store::ProjectKind::Landing,
            &dir.path().to_string_lossy(),
        );
        store.insert_project(&p).unwrap();
        assert!(
            new_targets(dir.path(), "index.html", &[], true)
                .unwrap()
                .is_empty()
        );
        assert!(new_targets(dir.path(), "index.html", &[], false).is_err());
        let anchor = MotionAnchor {
            scene_id: "load".into(),
            track_id: "title".into(),
            at: 0.4004,
            selector: "h1".into(),
        }
        .clean()
        .unwrap();
        assert_eq!(anchor.at, 0.4);
        assert!(
            MotionAnchor {
                at: f64::NAN,
                ..anchor.clone()
            }
            .clean()
            .is_err()
        );
        let mut row = CommentRow::new(&p.id, "index.html", "Overshoots", None, "[]".into());
        row.motion = Some(serde_json::to_string(&anchor).unwrap());
        store.insert_comment(&mut row).unwrap();
        let rows = reconcile(&store, &p.id, dir.path()).unwrap();
        assert_eq!(rows[0].status, CommentStatus::Open);
        assert_eq!(to_view(&rows[0]).motion, Some(anchor));
        assert!(motion_track_json_for_test(dir.path()).contains("\"selector\": \"h1\""));

        // The track goes: orphaned. It comes back: open again.
        std::fs::write(
            dir.path().join("motion.json"),
            spec.replace("\"title\"", "\"other\""),
        )
        .unwrap();
        let rows = reconcile(&store, &p.id, dir.path()).unwrap();
        assert_eq!(rows[0].status, CommentStatus::Orphaned);
        std::fs::write(dir.path().join("motion.json"), spec).unwrap();
        let rows = reconcile(&store, &p.id, dir.path()).unwrap();
        assert_eq!(rows[0].status, CommentStatus::Open);
    }

    fn motion_track_json_for_test(root: &Path) -> String {
        let row = CommentRow {
            motion: Some(r#"{"sceneId":"load","trackId":"title","at":0.4,"selector":"h1"}"#.into()),
            ..CommentRow::new("p", "index.html", "Overshoots", None, "[]".into())
        };
        let c = ForAgent {
            row,
            targets: vec![],
        };
        let shots = std::collections::HashMap::from([(c.row.id.as_str(), vec![2, 3, 4])]);
        let text = super::super::agent::with_comments(
            root,
            std::slice::from_ref(&c),
            &Default::default(),
            &shots,
            true,
        );
        assert!(text.contains("pinned to 0.40s on the animation track `title`"));
        assert!(text.contains("(images 2, 3, 4)"));
        text
    }
}
