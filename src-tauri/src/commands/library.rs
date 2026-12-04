//! The content library (requirements PJ-4, PJ-5): skills, templates, craft
//! guides and design systems — browsing, importing, writing, and drafting a
//! design system with the agent. Also what of it goes into the agent's prompt.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kiln_core::KilnError;
use kiln_projects::{
    CraftGuide, DesignDraft, DesignSystem, FolderCheck, LibFile, NewSkill, Skill, Template, Token,
    parse_tokens,
};
use kiln_store::{ProjectKind, ProjectRow};
use serde::Serialize;
use specta::Type;
use tauri::State;

use crate::commands::projects::{ProjectInfo, info, root, tilde};
use crate::projects_rt::ProjectsRuntime;
use crate::state::{AppState, db_err, project_err};

/// Setting: ids of the craft guides added to the prompt (unset: the defaults).
pub const CRAFT_ENABLED: &str = "library.craft";

// ------------------------------------------------------------------- prompt

/// What the library adds to a project's system prompt.
#[derive(Debug, Clone, Default)]
pub(crate) struct PromptExtras {
    /// What the project is, for the prompt's first line.
    pub kind: &'static str,
    pub skill: Option<(String, String)>,
    pub craft: Vec<(String, String)>,
    pub deck: bool,
}

impl PromptExtras {
    pub fn skill(&self) -> Option<(&str, &str)> {
        self.skill.as_ref().map(|(n, b)| (n.as_str(), b.as_str()))
    }
}

fn craft_enabled(state: &AppState, guides: &[CraftGuide]) -> HashSet<String> {
    let saved: Option<Vec<String>> = state.store().setting(CRAFT_ENABLED).ok().flatten();
    match saved {
        Some(ids) => ids.into_iter().collect(),
        None => guides
            .iter()
            .filter(|g| g.default_on)
            .map(|g| g.id.clone())
            .collect(),
    }
}

pub(crate) fn prompt_extras(state: &AppState, project: &ProjectRow) -> PromptExtras {
    let lib = state.workspace.library();
    let guides = lib.craft_guides();
    let on = craft_enabled(state, &guides);
    PromptExtras {
        kind: if project.ds_draft.is_some() {
            "design system"
        } else {
            project.kind.label()
        },
        skill: project
            .skill_id
            .as_deref()
            .and_then(|id| lib.skill_instructions(id)),
        craft: guides
            .iter()
            .filter(|g| on.contains(&g.id))
            .filter_map(|g| Some((g.name.clone(), lib.craft_text(&g.id)?)))
            .collect(),
        deck: project.kind == ProjectKind::Deck,
    }
}

// ------------------------------------------------------------------ library

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CraftItem {
    pub guide: CraftGuide,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryList {
    pub skills: Vec<Skill>,
    pub templates: Vec<Template>,
    pub craft: Vec<CraftItem>,
    /// The user's library folder, `~`-shortened.
    pub folder: String,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryItem {
    /// SKILL.md or TEMPLATE.md as written.
    pub doc: String,
    pub files: Vec<LibFile>,
    /// The user's folder (their own items only).
    pub folder: Option<String>,
}

#[tauri::command]
#[specta::specta]
pub fn library_list(state: State<'_, AppState>) -> Result<LibraryList, KilnError> {
    let lib = state.workspace.library();
    let guides = lib.craft_guides();
    let on = craft_enabled(&state, &guides);
    Ok(LibraryList {
        skills: lib.skills().into_iter().filter(|s| !s.hidden).collect(),
        templates: lib.templates().into_iter().filter(|t| !t.hidden).collect(),
        craft: guides
            .into_iter()
            .map(|g| CraftItem {
                enabled: on.contains(&g.id),
                guide: g,
            })
            .collect(),
        folder: tilde(&lib.root().to_string_lossy()),
    })
}

#[tauri::command]
#[specta::specta]
pub fn library_skill(state: State<'_, AppState>, id: String) -> Result<LibraryItem, KilnError> {
    let lib = state.workspace.library();
    let doc = lib
        .skill_doc(&id)
        .ok_or_else(|| KilnError::NotFound(format!("skill {id}")))?;
    Ok(LibraryItem {
        doc,
        files: lib.skill_files(&id),
        folder: lib.skill_folder(&id).map(|p| tilde(&p.to_string_lossy())),
    })
}

#[tauri::command]
#[specta::specta]
pub fn library_template(state: State<'_, AppState>, id: String) -> Result<LibraryItem, KilnError> {
    let lib = state.workspace.library();
    let doc = lib
        .template_doc(&id)
        .ok_or_else(|| KilnError::NotFound(format!("template {id}")))?;
    Ok(LibraryItem {
        doc,
        files: lib.template_listing(&id),
        folder: None,
    })
}

/// A craft guide's rules, as the agent reads them.
#[tauri::command]
#[specta::specta]
pub fn library_craft_text(state: State<'_, AppState>, id: String) -> Result<String, KilnError> {
    state
        .workspace
        .library()
        .craft_text(&id)
        .ok_or_else(|| KilnError::NotFound(format!("craft guide {id}")))
}

#[tauri::command]
#[specta::specta]
pub fn library_set_craft(state: State<'_, AppState>, ids: Vec<String>) -> Result<(), KilnError> {
    let known: HashSet<String> = state
        .workspace
        .library()
        .craft_guides()
        .into_iter()
        .map(|g| g.id)
        .collect();
    let ids: Vec<String> = ids.into_iter().filter(|i| known.contains(i)).collect();
    state
        .store()
        .set_setting(CRAFT_ENABLED, &ids)
        .map_err(db_err)
}

#[tauri::command]
#[specta::specta]
pub fn library_check_skill(
    state: State<'_, AppState>,
    path: String,
) -> Result<FolderCheck, KilnError> {
    state
        .workspace
        .library()
        .check_skill_folder(Path::new(&path))
        .map_err(project_err)
}

#[tauri::command]
#[specta::specta]
pub fn library_import_skill(state: State<'_, AppState>, path: String) -> Result<Skill, KilnError> {
    state
        .workspace
        .library()
        .import_skill(Path::new(&path))
        .map_err(project_err)
}

#[tauri::command]
#[specta::specta]
pub fn library_write_skill(
    state: State<'_, AppState>,
    input: NewSkill,
) -> Result<Skill, KilnError> {
    state
        .workspace
        .library()
        .write_skill(&input)
        .map_err(project_err)
}

#[tauri::command]
#[specta::specta]
pub fn library_delete_skill(state: State<'_, AppState>, id: String) -> Result<(), KilnError> {
    state
        .workspace
        .library()
        .delete_skill(&id)
        .map_err(project_err)
}

/// Show a library folder in Finder: the library itself, or one item's folder.
#[tauri::command]
#[specta::specta]
pub fn library_reveal(
    state: State<'_, AppState>,
    shelf: String,
    id: Option<String>,
) -> Result<(), KilnError> {
    let lib = state.workspace.library();
    let path: PathBuf = match (shelf.as_str(), id.as_deref()) {
        ("skills", Some(id)) => lib.skill_folder(id),
        ("design-systems", Some(id)) => lib.design_folder(id),
        ("skills" | "templates" | "design-systems", None) => Some(lib.root().join(&shelf)),
        _ => None,
    }
    .ok_or_else(|| KilnError::NotFound("that folder".into()))?;
    std::fs::create_dir_all(&path).map_err(|e| KilnError::Internal(e.to_string()))?;
    tauri_plugin_opener::reveal_item_in_dir(&path).map_err(|e| KilnError::Internal(e.to_string()))
}

/// The library skill the agent follows in a project (None: none).
#[tauri::command]
#[specta::specta]
pub fn project_set_skill(
    state: State<'_, AppState>,
    project_id: String,
    skill_id: Option<String>,
) -> Result<Option<Skill>, KilnError> {
    let skill = match skill_id.as_deref() {
        Some(id) => Some(
            state
                .workspace
                .library()
                .skill(id)
                .filter(|s| !s.hidden)
                .ok_or_else(|| KilnError::NotFound(format!("skill {id}")))?,
        ),
        None => None,
    };
    state
        .store()
        .set_project_skill(&project_id, skill.as_ref().map(|s| s.id.as_str()))
        .map_err(db_err)?;
    Ok(skill)
}

// ----------------------------------------------------------- design systems

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRef {
    pub id: String,
    pub name: String,
    pub kind: ProjectKind,
    #[specta(type = specta_typescript::Number)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DesignDetail {
    pub system: DesignSystem,
    pub guide: String,
    pub tokens: String,
    pub parsed: Vec<Token>,
    pub files: Vec<LibFile>,
    /// The user's folder (their own systems only).
    pub folder: Option<String>,
    pub used_by: Vec<ProjectRef>,
    /// A draft project revising this system, if one is open.
    pub draft: Option<ProjectRef>,
}

#[tauri::command]
#[specta::specta]
pub fn ds_detail(state: State<'_, AppState>, id: String) -> Result<DesignDetail, KilnError> {
    let lib = state.workspace.library();
    let system = lib
        .design_system(&id)
        .ok_or_else(|| KilnError::NotFound(format!("design system {id}")))?;
    let tokens = lib.design_file(&id, "tokens.css").unwrap_or_default();
    let store = state.store();
    let to_ref = |p: ProjectRow| ProjectRef {
        id: p.id,
        name: p.name,
        kind: p.kind,
        updated_at: p.updated_at,
    };
    let used_by = store
        .projects_using(&id)
        .map_err(db_err)?
        .into_iter()
        .map(to_ref)
        .collect();
    let draft = store
        .list_projects()
        .map_err(db_err)?
        .into_iter()
        .find(|p| p.trashed_at.is_none() && p.ds_draft.as_deref() == Some(id.as_str()))
        .map(to_ref);
    Ok(DesignDetail {
        guide: lib.design_file(&id, "DESIGN.md").unwrap_or_default(),
        parsed: parse_tokens(&tokens),
        tokens,
        files: lib.design_files(&id),
        folder: lib.design_folder(&id).map(|p| tilde(&p.to_string_lossy())),
        system,
        used_by,
        draft,
    })
}

#[tauri::command]
#[specta::specta]
pub fn ds_check(state: State<'_, AppState>, path: String) -> Result<FolderCheck, KilnError> {
    state
        .workspace
        .library()
        .check_design_folder(Path::new(&path))
        .map_err(project_err)
}

#[tauri::command]
#[specta::specta]
pub fn ds_import(
    state: State<'_, AppState>,
    path: String,
    name: String,
) -> Result<DesignSystem, KilnError> {
    state
        .workspace
        .library()
        .import_design_system(Path::new(&path), &name)
        .map_err(project_err)
}

#[tauri::command]
#[specta::specta]
pub fn ds_delete(state: State<'_, AppState>, id: String) -> Result<(), KilnError> {
    state
        .workspace
        .library()
        .delete_design_system(&id)
        .map_err(project_err)
}

/// Start a project that drafts a design system with the agent (create, or
/// revise one). Its brief is sent to the agent when the Studio opens.
#[tauri::command]
#[specta::specta]
pub fn ds_draft(state: State<'_, AppState>, input: DesignDraft) -> Result<ProjectInfo, KilnError> {
    let p = state
        .workspace
        .create_design_draft(state.db(), input)
        .map_err(project_err)?;
    Ok(info(p))
}

/// Save a draft project to the library as its design system.
#[tauri::command]
#[specta::specta]
pub fn ds_save(
    state: State<'_, AppState>,
    rt: State<'_, Arc<ProjectsRuntime>>,
    project_id: String,
) -> Result<DesignSystem, KilnError> {
    let project = state.store().project(&project_id).map_err(db_err)?;
    let target = project
        .ds_draft
        .clone()
        .ok_or_else(|| KilnError::Invalid("This project doesn't draft a design system.".into()))?;
    let root = root(&state, &project_id)?;
    // Unsaved edits in the code view are on disk already; record them first.
    rt.snapshot_now(
        &project_id,
        kiln_store::RevisionSource::Code,
        "Saved design system",
    );
    let fallback = project
        .name
        .trim_end_matches(" (design system)")
        .to_string();
    state
        .workspace
        .library()
        .save_design_system(&target, &root, &fallback)
        .map_err(project_err)
}
