use std::path::PathBuf;
use std::sync::Arc;

use kiln_core::KilnError;
use kiln_preview::{AssetMode, FileMap, TextEditOutcome};
use serde::Serialize;
use specta::Type;
use tauri::State;

use kiln_store::{ManualEdit, RevisionSource};

use crate::preview::{self, PreviewState};
use crate::projects_rt::ProjectsRuntime;
use crate::state::{AppState, db_err};

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct OpenedFolder {
    pub id: String,
    pub name: String,
    pub root: String,
    /// `index.html` if present, else the first HTML file found at the top level.
    pub entry: Option<String>,
}

fn to_err(err: kiln_preview::PreviewError) -> KilnError {
    match err {
        kiln_preview::PreviewError::NotFound => KilnError::NotFound("file".into()),
        kiln_preview::PreviewError::Forbidden => {
            KilnError::Invalid("path is outside the project".into())
        }
        kiln_preview::PreviewError::Edit(e @ kiln_sourcemap::PatchError::Stale) => {
            KilnError::Conflict(e.to_string())
        }
        kiln_preview::PreviewError::Edit(e) => KilnError::Invalid(e.to_string()),
        kiln_preview::PreviewError::Io(e) => KilnError::Internal(e.to_string()),
    }
}

fn root_of(state: &PreviewState, project_id: &str) -> Result<PathBuf, KilnError> {
    state
        .root(project_id)
        .ok_or_else(|| KilnError::NotFound(format!("project {project_id}")))
}

/// Debug: serve any folder as a project (replaced by the projects store in M3).
#[tauri::command]
#[specta::specta]
pub fn debug_open_folder(
    state: State<'_, PreviewState>,
    path: String,
) -> Result<OpenedFolder, KilnError> {
    let root = PathBuf::from(&path)
        .canonicalize()
        .map_err(|_| KilnError::NotFound(path.clone()))?;
    if !root.is_dir() {
        return Err(KilnError::Invalid(format!("{path} is not a folder")));
    }
    let id = kiln_sourcemap::doc_hash(&root.to_string_lossy());
    let entry = if root.join("index.html").is_file() {
        Some("index.html".to_string())
    } else {
        let mut html: Vec<String> = std::fs::read_dir(&root)
            .map_err(|e| KilnError::Internal(e.to_string()))?
            .filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.ends_with(".html") && !n.starts_with('.'))
            .collect();
        html.sort();
        html.into_iter().next()
    };
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    tracing::info!(%id, root = %root.display(), "opened folder for preview");
    state.register(id.clone(), root.clone());
    Ok(OpenedFolder {
        id,
        name,
        root: root.to_string_lossy().into_owned(),
        entry,
    })
}

/// Origin of the preview scheme on this platform (e.g. `kiln-preview://localhost`).
#[tauri::command]
#[specta::specta]
pub fn preview_origin() -> String {
    preview::origin()
}

#[tauri::command]
#[specta::specta]
pub fn preview_element_map(
    state: State<'_, PreviewState>,
    project_id: String,
    file: String,
) -> Result<FileMap, KilnError> {
    kiln_preview::element_map(&root_of(&state, &project_id)?, &file).map_err(to_err)
}

/// One element's source for the Inspector.
#[tauri::command]
#[specta::specta]
pub fn preview_element_html(
    state: State<'_, PreviewState>,
    project_id: String,
    file: String,
    element_id: String,
) -> Result<kiln_preview::ElementHtml, KilnError> {
    kiln_preview::element_html(
        &root_of(&state, &project_id)?,
        &file,
        &element_id,
        ELEMENT_HTML_MAX,
    )
    .map_err(to_err)
}

/// Enough for a section; the Inspector says when it's cut.
const ELEMENT_HTML_MAX: usize = 24_000;

/// Write an inline text edit back to the source file and record it as a revision.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub fn preview_edit_text(
    state: State<'_, PreviewState>,
    app: State<'_, AppState>,
    rt: State<'_, Arc<ProjectsRuntime>>,
    project_id: String,
    file: String,
    element_id: String,
    text: String,
    base_hash: String,
) -> Result<TextEditOutcome, KilnError> {
    let root = root_of(&state, &project_id)?;
    let lock = app.workspace.project_lock(&project_id);
    let out = {
        let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
        kiln_preview::edit_text(&root, &file, &element_id, &text, &base_hash).map_err(to_err)?
    };
    tracing::info!(%file, %element_id, changed = out.changed, replaced = ?out.replaced, "text edit");
    if out.changed {
        let what = kiln_preview::element_map(&root, &file)
            .ok()
            .and_then(|m| m.elements.into_iter().find(|e| e.id == element_id))
            .map(|e| match e.classes.first() {
                Some(c) => format!("text of {}.{c}", e.tag),
                None => format!("text of {}", e.tag),
            })
            .unwrap_or_else(|| "text".into());
        let kept = kiln_preview::KeptEdit {
            snippet: kiln_sourcemap::escape_text(text.trim()),
            file: file.clone(),
            what,
        };
        record_manual(
            &app,
            &rt,
            &root,
            &project_id,
            std::slice::from_ref(&file),
            &format!("Edited text in {file}"),
            Some(kept),
        );
    }
    Ok(out)
}

/// After a manual edit: suppress the watcher echo, record a revision, and
/// remember what the edit left so the agent asks before changing it.
fn record_manual(
    app: &AppState,
    rt: &ProjectsRuntime,
    root: &std::path::Path,
    project_id: &str,
    files: &[String],
    label: &str,
    kept: Option<kiln_preview::KeptEdit>,
) {
    let written: Vec<_> = files
        .iter()
        .map(|f| {
            let path = root.join(f);
            let hash = std::fs::read(&path)
                .ok()
                .map(|b| kiln_projects::hash_bytes(&b));
            kiln_projects::Written { path, hash }
        })
        .collect();
    rt.note_written(&written);
    // Projects opened from the debug page aren't in the database; nothing to record.
    let store = app.store();
    if store.find_project(project_id).ok().flatten().is_none() {
        return;
    }
    if let Some(k) = kept
        && !k.snippet.trim().is_empty()
    {
        let _ = store.add_manual_edit(
            project_id,
            &ManualEdit {
                file: k.file,
                snippet: k.snippet,
                what: k.what,
            },
        );
    }
    drop(store);
    rt.flush(project_id);
    rt.snapshot_now(project_id, RevisionSource::Manual, label);
}

/// Where a style change for an element can go: its class rule, or inline.
#[tauri::command]
#[specta::specta]
pub fn preview_style_targets(
    state: State<'_, PreviewState>,
    project_id: String,
    file: String,
    element_id: String,
) -> Result<kiln_preview::StyleTargets, KilnError> {
    kiln_preview::style_targets(&root_of(&state, &project_id)?, &file, &element_id).map_err(to_err)
}

/// A manual edit from the Studio (style, link or image, delete, duplicate,
/// move), written to the source and recorded as a revision.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub fn preview_edit_element(
    state: State<'_, PreviewState>,
    app: State<'_, AppState>,
    rt: State<'_, Arc<ProjectsRuntime>>,
    project_id: String,
    file: String,
    element_id: String,
    edit: kiln_preview::ElementEdit,
    base_hash: String,
) -> Result<kiln_preview::EditResult, KilnError> {
    let root = root_of(&state, &project_id)?;
    let lock = app.workspace.project_lock(&project_id);
    let out = {
        let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
        kiln_preview::edit_element(&root, &file, &element_id, &edit, &base_hash).map_err(to_err)?
    };
    tracing::info!(%file, %element_id, changed = out.changed, label = %out.label, "manual edit");
    if out.changed {
        record_manual(
            &app,
            &rt,
            &root,
            &project_id,
            &out.files,
            &out.label,
            out.kept.clone(),
        );
    }
    Ok(out)
}

#[tauri::command]
#[specta::specta]
pub fn preview_asset_mode(state: State<'_, PreviewState>) -> AssetMode {
    state.asset_mode()
}

#[tauri::command]
#[specta::specta]
pub fn set_preview_asset_mode(
    state: State<'_, PreviewState>,
    app: State<'_, AppState>,
    mode: AssetMode,
) -> Result<(), KilnError> {
    tracing::info!(?mode, "preview asset mode");
    state.set_asset_mode(mode);
    app.store()
        .set_setting(super::settings::PREVIEW_ASSET_MODE, &mode)
        .map_err(db_err)
}

/// A screenshot of part of the window (an element of the preview), as a PNG
/// data URL. None where the platform can't take one.
#[tauri::command]
#[specta::specta]
pub async fn preview_snapshot(
    webview: tauri::Webview,
    rect: crate::native::SnapRect,
) -> Result<Option<String>, KilnError> {
    use base64::Engine as _;
    let png = crate::native::snapshot(&webview, rect)
        .await
        .map_err(KilnError::Internal)?;
    Ok(png.map(|b| {
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(b)
        )
    }))
}
