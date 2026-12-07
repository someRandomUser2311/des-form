//! Projects: create/import/rename/duplicate/trash, files for the code view,
//! undo/redo, design systems and exports.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use kiln_core::KilnError;
use kiln_projects::{DesignSystem, FileText, HistoryState, NewProject, ProjectFile, Skill};
use kiln_store::{ChatRow, ProjectRow, RevisionSource};
use serde::Serialize;
use specta::Type;
use tauri::State;

use crate::preview::PreviewState;
use crate::projects_rt::{CODE_SNAPSHOT_DELAY, ProjectsRuntime};
use crate::state::{AppState, db_err, project_err};

/// Setting: design system preselected on Home.
pub const DEFAULT_DESIGN_SYSTEM: &str = "designSystems.default";

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    pub project: ProjectRow,
    /// The folder is gone (moved or deleted outside Kiln).
    pub missing: bool,
    /// The folder, with the home directory shortened to `~`.
    pub folder: String,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct OpenedProject {
    pub info: ProjectInfo,
    pub files: Vec<ProjectFile>,
    pub history: HistoryState,
    pub chat: ChatRow,
    pub design_system: Option<DesignSystem>,
    /// The library skill the agent follows in this project.
    pub skill: Option<Skill>,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SavedFile {
    pub path: String,
    /// New content hash; the base for the next save.
    pub hash: String,
    /// Other files the save changed (saving motion.json regenerates motion.css and motion.js).
    pub also: Vec<String>,
    /// Something to tell the user about the save (e.g. errors in motion.json).
    pub notice: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HistoryChange {
    pub history: HistoryState,
    /// Relative paths whose content changed on disk.
    pub changed: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DesignSystems {
    pub items: Vec<DesignSystem>,
    pub default_id: String,
    /// Projects using each system (not trashed), by id.
    pub used: std::collections::HashMap<String, u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ExportOutcome {
    pub path: String,
    pub files: u32,
    #[specta(type = specta_typescript::Number)]
    pub bytes: u64,
    pub warnings: Vec<String>,
    /// PDF pages (PDF exports only).
    pub pages: Option<u32>,
}

pub(crate) fn tilde(path: &str) -> String {
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() && path.starts_with(&home) => {
            format!("~{}", &path[home.len()..])
        }
        _ => path.to_string(),
    }
}

pub(crate) fn info(project: ProjectRow) -> ProjectInfo {
    ProjectInfo {
        missing: !Path::new(&project.root).is_dir(),
        folder: tilde(&project.root),
        project,
    }
}

pub(crate) fn project(state: &AppState, id: &str) -> Result<ProjectRow, KilnError> {
    state.store().project(id).map_err(db_err)
}

/// The project's folder, which must exist.
pub(crate) fn root(state: &AppState, id: &str) -> Result<PathBuf, KilnError> {
    let p = project(state, id)?;
    let root = PathBuf::from(&p.root);
    if !root.is_dir() {
        return Err(KilnError::NotFound(format!(
            "the project folder {}",
            tilde(&p.root)
        )));
    }
    Ok(root)
}

#[tauri::command]
#[specta::specta]
pub fn list_projects(state: State<'_, AppState>) -> Result<Vec<ProjectInfo>, KilnError> {
    Ok(state
        .store()
        .list_projects()
        .map_err(db_err)?
        .into_iter()
        .map(info)
        .collect())
}

#[tauri::command]
#[specta::specta]
pub fn get_project(state: State<'_, AppState>, id: String) -> Result<ProjectInfo, KilnError> {
    project(&state, &id).map(info)
}

#[tauri::command]
#[specta::specta]
pub fn create_project(
    state: State<'_, AppState>,
    input: NewProject,
) -> Result<ProjectInfo, KilnError> {
    let p = state
        .workspace
        .create(state.db(), input)
        .map_err(project_err)?;
    Ok(info(p))
}

/// Add an existing folder (or relink a moved/trashed project).
#[tauri::command]
#[specta::specta]
pub fn import_project(state: State<'_, AppState>, path: String) -> Result<ProjectInfo, KilnError> {
    let p = state
        .workspace
        .import(state.db(), Path::new(&path))
        .map_err(project_err)?;
    Ok(info(p))
}

#[tauri::command]
#[specta::specta]
pub fn rename_project(
    state: State<'_, AppState>,
    rt: State<'_, Arc<ProjectsRuntime>>,
    preview: State<'_, PreviewState>,
    id: String,
    name: String,
) -> Result<ProjectInfo, KilnError> {
    rt.flush(&id);
    let watched = rt.watched_root(&id).is_some();
    rt.unwatch(&id);
    let result = state.workspace.rename(state.db(), &id, &name);
    let p = project(&state, &id)?;
    let root = PathBuf::from(&p.root);
    preview.register(id.clone(), root.clone());
    if watched {
        rt.watch(&id, &root);
    }
    result.map(info).map_err(project_err)
}

#[tauri::command]
#[specta::specta]
pub fn duplicate_project(state: State<'_, AppState>, id: String) -> Result<ProjectInfo, KilnError> {
    let p = state
        .workspace
        .duplicate(state.db(), &id)
        .map_err(project_err)?;
    Ok(info(p))
}

/// Move the project folder to the system Trash.
#[tauri::command]
#[specta::specta]
pub fn trash_project(
    state: State<'_, AppState>,
    rt: State<'_, Arc<ProjectsRuntime>>,
    id: String,
) -> Result<(), KilnError> {
    rt.flush(&id);
    rt.unwatch(&id);
    state.workspace.trash(state.db(), &id).map_err(project_err)
}

#[tauri::command]
#[specta::specta]
pub fn reveal_project(state: State<'_, AppState>, id: String) -> Result<(), KilnError> {
    let root = root(&state, &id)?;
    tauri_plugin_opener::reveal_item_in_dir(&root).map_err(|e| KilnError::Internal(e.to_string()))
}

/// Show an exported file in Finder.
#[tauri::command]
#[specta::specta]
pub fn reveal_path(path: String) -> Result<(), KilnError> {
    let p = PathBuf::from(&path);
    if !p.exists() {
        return Err(KilnError::NotFound(path));
    }
    tauri_plugin_opener::reveal_item_in_dir(&p).map_err(|e| KilnError::Internal(e.to_string()))
}

/// Open a project in the Studio: serve it to the preview, watch its folder and
/// record anything that changed while Kiln was closed.
#[tauri::command]
#[specta::specta]
pub fn open_project(
    state: State<'_, AppState>,
    rt: State<'_, Arc<ProjectsRuntime>>,
    preview: State<'_, PreviewState>,
    id: String,
) -> Result<OpenedProject, KilnError> {
    let root = root(&state, &id)?;
    preview.register(id.clone(), root.clone());
    rt.snapshot_now(&id, RevisionSource::External, "Edited outside Kiln");
    rt.watch(&id, &root);
    let chat = {
        let store = state.store();
        store.mark_project_opened(&id).map_err(db_err)?;
        store.ensure_chat(&id).map_err(db_err)?
    };
    let p = project(&state, &id)?;
    let lib = state.workspace.library();
    Ok(OpenedProject {
        design_system: p
            .design_system_id
            .as_deref()
            .and_then(|d| lib.design_system(d)),
        skill: p.skill_id.as_deref().and_then(|s| lib.skill(s)),
        files: state.workspace.list_files(&root).map_err(project_err)?,
        history: state
            .workspace
            .history(state.db(), &id)
            .map_err(project_err)?,
        info: info(p),
        chat,
    })
}

/// The Studio closed the project: record pending edits and stop watching.
#[tauri::command]
#[specta::specta]
pub fn close_project(rt: State<'_, Arc<ProjectsRuntime>>, id: String) {
    rt.flush(&id);
    rt.unwatch(&id);
}

#[tauri::command]
#[specta::specta]
pub fn project_files(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<ProjectFile>, KilnError> {
    let root = root(&state, &id)?;
    state.workspace.list_files(&root).map_err(project_err)
}

#[tauri::command]
#[specta::specta]
pub fn read_project_file(
    state: State<'_, AppState>,
    id: String,
    path: String,
) -> Result<FileText, KilnError> {
    let root = root(&state, &id)?;
    state.workspace.read_text(&root, &path).map_err(project_err)
}

/// Save a file from the code view. `base_hash` guards against overwriting a
/// change made elsewhere since the file was read (error kind `conflict`).
/// Saves in a burst become one revision.
#[tauri::command]
#[specta::specta]
pub fn write_project_file(
    state: State<'_, AppState>,
    rt: State<'_, Arc<ProjectsRuntime>>,
    id: String,
    path: String,
    text: String,
    base_hash: Option<String>,
) -> Result<SavedFile, KilnError> {
    let root = root(&state, &id)?;
    let lock = state.workspace.project_lock(&id);
    let written = {
        let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
        state
            .workspace
            .write_text(&root, &path, &text, base_hash.as_deref())
            .map_err(project_err)?
    };
    rt.note_written(std::slice::from_ref(&written));
    let rel = kiln_projects::safe_rel(&path).unwrap_or(path);
    let (also, notice) = if rel == kiln_motion::SPEC_FILE {
        rt.recompile_motion(&id, &root)
    } else {
        (vec![], None)
    };
    rt.schedule(
        &id,
        RevisionSource::Code,
        &format!("Edited {rel}"),
        CODE_SNAPSHOT_DELAY,
    );
    Ok(SavedFile {
        path: rel,
        hash: written.hash.unwrap_or_default(),
        also,
        notice,
    })
}

#[tauri::command]
#[specta::specta]
pub fn project_history(state: State<'_, AppState>, id: String) -> Result<HistoryState, KilnError> {
    state
        .workspace
        .history(state.db(), &id)
        .map_err(project_err)
}

fn step(
    state: &AppState,
    rt: &ProjectsRuntime,
    id: &str,
    back: bool,
) -> Result<HistoryChange, KilnError> {
    root(state, id)?;
    rt.flush(id);
    let m = if back {
        state.workspace.undo(state.db(), id)
    } else {
        state.workspace.redo(state.db(), id)
    }
    .map_err(project_err)?;
    rt.note_written(&m.written);
    Ok(HistoryChange {
        history: m.history,
        changed: m.changed,
    })
}

#[tauri::command]
#[specta::specta]
pub fn undo_project(
    state: State<'_, AppState>,
    rt: State<'_, Arc<ProjectsRuntime>>,
    id: String,
) -> Result<HistoryChange, KilnError> {
    step(&state, &rt, &id, true)
}

#[tauri::command]
#[specta::specta]
pub fn redo_project(
    state: State<'_, AppState>,
    rt: State<'_, Arc<ProjectsRuntime>>,
    id: String,
) -> Result<HistoryChange, KilnError> {
    step(&state, &rt, &id, false)
}

#[tauri::command]
#[specta::specta]
pub fn list_design_systems(state: State<'_, AppState>) -> Result<DesignSystems, KilnError> {
    let items = state.workspace.library().design_systems();
    let store = state.store();
    let saved: Option<String> = store.setting(DEFAULT_DESIGN_SYSTEM).map_err(db_err)?;
    let default_id = saved
        .filter(|id| items.iter().any(|d| &d.id == id))
        .unwrap_or_else(|| kiln_projects::DEFAULT_DESIGN_SYSTEM.to_string());
    let mut used = std::collections::HashMap::new();
    for p in store.list_projects().map_err(db_err)? {
        if p.trashed_at.is_none()
            && let Some(id) = p.design_system_id
        {
            *used.entry(id).or_insert(0) += 1;
        }
    }
    Ok(DesignSystems {
        items,
        default_id,
        used,
    })
}

#[tauri::command]
#[specta::specta]
pub fn set_default_design_system(state: State<'_, AppState>, id: String) -> Result<(), KilnError> {
    if state.workspace.library().design_system(&id).is_none() {
        return Err(KilnError::NotFound(format!("design system {id}")));
    }
    state
        .store()
        .set_setting(DEFAULT_DESIGN_SYSTEM, &id)
        .map_err(db_err)
}

pub(crate) fn export_err(e: kiln_export::ExportError) -> KilnError {
    match e {
        kiln_export::ExportError::NotFound(p) => KilnError::NotFound(p),
        other => KilnError::Internal(other.to_string()),
    }
}

/// Export the project's entry page as one self-contained HTML file.
#[tauri::command]
#[specta::specta]
pub async fn export_project_html(
    state: State<'_, AppState>,
    rt: State<'_, Arc<ProjectsRuntime>>,
    id: String,
    path: String,
) -> Result<ExportOutcome, KilnError> {
    rt.flush(&id);
    let root = root(&state, &id)?;
    let entry = project(&state, &id)?.entry;
    let out = PathBuf::from(&path);
    let result =
        tauri::async_runtime::spawn_blocking(move || kiln_export::export_html(&root, &entry, &out))
            .await
            .map_err(|e| KilnError::Internal(e.to_string()))?
            .map_err(export_err)?;
    tracing::info!(%path, files = result.files, warnings = result.warnings.len(), "exported HTML");
    Ok(ExportOutcome {
        bytes: result.html.len() as u64,
        files: result.files,
        warnings: result.warnings,
        path,
        pages: None,
    })
}

/// Export the project folder as a ZIP.
#[tauri::command]
#[specta::specta]
pub async fn export_project_zip(
    state: State<'_, AppState>,
    rt: State<'_, Arc<ProjectsRuntime>>,
    id: String,
    path: String,
) -> Result<ExportOutcome, KilnError> {
    rt.flush(&id);
    let root = root(&state, &id)?;
    let prefix = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "project".into());
    let out = PathBuf::from(&path);
    let z =
        tauri::async_runtime::spawn_blocking(move || kiln_export::zip_folder(&root, &out, &prefix))
            .await
            .map_err(|e| KilnError::Internal(e.to_string()))?
            .map_err(export_err)?;
    tracing::info!(%path, files = z.files, "exported ZIP");
    Ok(ExportOutcome {
        path,
        files: z.files,
        bytes: z.bytes,
        warnings: vec![],
        pages: None,
    })
}
