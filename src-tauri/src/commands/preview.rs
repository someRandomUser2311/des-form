use std::path::PathBuf;

use kiln_core::KilnError;
use kiln_preview::{AssetMode, FileMap, TextEditOutcome};
use serde::Serialize;
use specta::Type;
use tauri::State;

use crate::preview::{self, PreviewState};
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

/// Write an inline text edit back to the source file.
#[tauri::command]
#[specta::specta]
pub fn preview_edit_text(
    state: State<'_, PreviewState>,
    project_id: String,
    file: String,
    element_id: String,
    text: String,
    base_hash: String,
) -> Result<TextEditOutcome, KilnError> {
    let root = root_of(&state, &project_id)?;
    let out =
        kiln_preview::edit_text(&root, &file, &element_id, &text, &base_hash).map_err(to_err)?;
    tracing::info!(%file, %element_id, changed = out.changed, replaced = ?out.replaced, "text edit");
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
