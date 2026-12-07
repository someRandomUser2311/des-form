//! History (requirements §9): every revision of a project, what changed in each,
//! named checkpoints, restoring a revision and exporting one. Revision files
//! are previewed through `kiln-preview://…/p/<id>/~r/<revision>/<path>`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use kiln_core::KilnError;
use kiln_preview::ElementDiff;
use kiln_projects::{FileDiff, safe_rel, write_atomic};
use kiln_store::{CommentStatus, RevisionRow, RunBrief};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::State;

use crate::commands::projects::{ExportOutcome, HistoryChange, export_err, root};
use crate::projects_rt::ProjectsRuntime;
use crate::state::{AppState, db_err, project_err};

/// Most revisions listed.
const MAX_REVISIONS: u32 = 2_000;

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RevisionList {
    /// Newest first.
    pub revisions: Vec<RevisionRow>,
    /// The revision the folder is at.
    pub head: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct BriefComment {
    pub n: u32,
    pub body: String,
    pub status: CommentStatus,
}

/// What made a revision, beyond its label: the agent prompt and model, and the
/// comments the run addressed.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RevisionBrief {
    pub run: Option<RunBrief>,
    pub comments: Vec<BriefComment>,
}

#[derive(Debug, Clone, Copy, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum RevisionExport {
    Html,
    Zip,
}

#[tauri::command]
#[specta::specta]
pub fn history_list(
    state: State<'_, AppState>,
    rt: State<'_, Arc<ProjectsRuntime>>,
    id: String,
) -> Result<RevisionList, KilnError> {
    rt.flush(&id);
    let store = state.store();
    let head = store.project(&id).map_err(db_err)?.head_revision_id;
    Ok(RevisionList {
        revisions: store.list_revisions(&id, MAX_REVISIONS).map_err(db_err)?,
        head,
    })
}

#[tauri::command]
#[specta::specta]
pub fn history_brief(
    state: State<'_, AppState>,
    id: String,
    revision_id: String,
) -> Result<RevisionBrief, KilnError> {
    let store = state.store();
    let rev = store.revision(&revision_id).map_err(db_err)?;
    if rev.project_id != id {
        return Err(KilnError::Invalid(
            "revision belongs to another project".into(),
        ));
    }
    let Some(run_id) = rev.run_id else {
        return Ok(RevisionBrief {
            run: None,
            comments: vec![],
        });
    };
    let comments = store
        .comments(&id)
        .map_err(db_err)?
        .into_iter()
        .filter(|c| c.run_id.as_deref() == Some(run_id.as_str()))
        .map(|c| BriefComment {
            n: c.n,
            body: c.body,
            status: c.status,
        })
        .collect();
    Ok(RevisionBrief {
        run: store.run_brief(&run_id).map_err(db_err)?,
        comments,
    })
}

/// Line diffs from `from` (None: an empty project) to `to`.
#[tauri::command]
#[specta::specta]
pub fn history_diff(
    state: State<'_, AppState>,
    id: String,
    from: Option<String>,
    to: String,
) -> Result<Vec<FileDiff>, KilnError> {
    state
        .workspace
        .diff_revisions(state.db(), &id, from.as_deref(), &to)
        .map_err(project_err)
}

/// Elements of `file` that differ between two revisions, with each version's
/// element ids, so the previews can outline them.
#[tauri::command]
#[specta::specta]
pub fn history_marks(
    state: State<'_, AppState>,
    id: String,
    from: String,
    to: String,
    file: String,
) -> Result<ElementDiff, KilnError> {
    let read = |rev: &str| -> Result<String, KilnError> {
        match state.workspace.revision_file(state.db(), &id, rev, &file) {
            Ok(b) => Ok(String::from_utf8_lossy(&b).into_owned()),
            Err(kiln_projects::ProjectError::NotFound(_)) => Ok(String::new()),
            Err(e) => Err(project_err(e)),
        }
    };
    Ok(kiln_preview::changed_elements(&read(&from)?, &read(&to)?))
}

/// Name a revision (or the current version, with no `revision_id`) as a
/// checkpoint. An empty name clears it.
#[tauri::command]
#[specta::specta]
pub fn history_checkpoint(
    state: State<'_, AppState>,
    rt: State<'_, Arc<ProjectsRuntime>>,
    id: String,
    revision_id: Option<String>,
    name: String,
    note: Option<String>,
) -> Result<RevisionRow, KilnError> {
    rt.flush(&id);
    let out = state
        .workspace
        .checkpoint(
            state.db(),
            &id,
            revision_id.as_deref(),
            &name,
            note.as_deref(),
        )
        .map_err(project_err)?;
    Ok(out)
}

/// Bring back a revision's files as a new revision, optionally naming the
/// current version as a checkpoint first.
#[tauri::command]
#[specta::specta]
pub fn history_restore(
    state: State<'_, AppState>,
    rt: State<'_, Arc<ProjectsRuntime>>,
    id: String,
    revision_id: String,
    checkpoint_first: bool,
) -> Result<HistoryChange, KilnError> {
    root(&state, &id)?;
    rt.flush(&id);
    let m = state
        .workspace
        .restore_revision(state.db(), &id, &revision_id, checkpoint_first)
        .map_err(project_err)?;
    rt.note_written(&m.written);
    Ok(HistoryChange {
        history: m.history,
        changed: m.changed,
    })
}

/// Write a revision's files into `dir`.
fn write_revision(
    files: &BTreeMap<String, Vec<u8>>,
    dir: &std::path::Path,
) -> Result<(), KilnError> {
    for (path, bytes) in files {
        let rel = safe_rel(path).ok_or_else(|| KilnError::Invalid(format!("bad path {path}")))?;
        write_atomic(&dir.join(rel), bytes).map_err(|e| KilnError::Internal(e.to_string()))?;
    }
    Ok(())
}

/// Export a revision as one HTML file or a ZIP of its files. The project's
/// current files are not touched.
#[tauri::command]
#[specta::specta]
pub async fn history_export(
    state: State<'_, AppState>,
    id: String,
    revision_id: String,
    format: RevisionExport,
    path: String,
) -> Result<ExportOutcome, KilnError> {
    let files = state
        .workspace
        .revision_contents(state.db(), &id, &revision_id)
        .map_err(project_err)?;
    let project = state.store().project(&id).map_err(db_err)?;
    let entry = project.entry.clone();
    let prefix = PathBuf::from(&project.root)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "project".into());
    let out = PathBuf::from(&path);
    let result =
        tauri::async_runtime::spawn_blocking(move || -> Result<ExportOutcome, KilnError> {
            let tmp = tempfile::tempdir().map_err(|e| KilnError::Internal(e.to_string()))?;
            let dir = tmp.path().join(&prefix);
            write_revision(&files, &dir)?;
            let path = out.to_string_lossy().into_owned();
            Ok(match format {
                RevisionExport::Html => {
                    let r = kiln_export::export_html(&dir, &entry, &out).map_err(export_err)?;
                    ExportOutcome {
                        path,
                        files: r.files,
                        bytes: r.html.len() as u64,
                        warnings: r.warnings,
                        pages: None,
                    }
                }
                RevisionExport::Zip => {
                    let z = kiln_export::zip_folder(&dir, &out, &prefix).map_err(export_err)?;
                    ExportOutcome {
                        path,
                        files: z.files,
                        bytes: z.bytes,
                        warnings: vec![],
                        pages: None,
                    }
                }
            })
        })
        .await
        .map_err(|e| KilnError::Internal(e.to_string()))??;
    tracing::info!(%id, %revision_id, path = %result.path, "exported revision");
    Ok(result)
}
