//! Animate mode: read motion.json with its playback plan, and write edits made
//! on the timeline (which regenerates motion.css and motion.js).

use std::path::Path;
use std::sync::Arc;

use kiln_agent::motion::MotionState;
use kiln_core::KilnError;
use kiln_motion::MotionSpec;
use kiln_store::RevisionSource;
use serde::Serialize;
use specta::Type;
use tauri::State;

use crate::commands::projects::root;
use crate::projects_rt::{CODE_SNAPSHOT_DELAY, ProjectsRuntime};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MotionSaved {
    pub state: MotionState,
    /// Files written (motion.json, motion.css, motion.js, linked pages).
    pub changed: Vec<String>,
}

fn state_at(root: &Path) -> MotionState {
    kiln_agent::motion::state(&kiln_agent::FolderFs::new(root.to_path_buf()))
}

#[tauri::command]
#[specta::specta]
pub fn motion_state(state: State<'_, AppState>, id: String) -> Result<MotionState, KilnError> {
    Ok(state_at(&root(&state, &id)?))
}

/// Save a spec edited on the timeline. `regenerate` lists custom-code tracks to
/// overwrite with generated code; `label` names the edit in History (edits in
/// a burst, like a drag, become one revision).
#[tauri::command]
#[specta::specta]
pub fn motion_write(
    state: State<'_, AppState>,
    rt: State<'_, Arc<ProjectsRuntime>>,
    id: String,
    spec: MotionSpec,
    regenerate: Vec<String>,
    label: String,
) -> Result<MotionSaved, KilnError> {
    let errors = kiln_motion::validate(&spec);
    if !errors.is_empty() {
        return Err(KilnError::Invalid(errors.join("; ")));
    }
    let root = root(&state, &id)?;
    let applied = rt
        .apply_motion(&id, &root, &spec, &regenerate)
        .map_err(|e| KilnError::Internal(format!("couldn't write the animations: {e}")))?;
    let changed: Vec<String> = applied.changed.into_iter().map(|c| c.path).collect();
    if !changed.is_empty() {
        let label = if label.trim().is_empty() {
            "Edited animations"
        } else {
            label.trim()
        };
        rt.schedule(&id, RevisionSource::Manual, label, CODE_SNAPSHOT_DELAY);
    }
    Ok(MotionSaved {
        state: state_at(&root),
        changed,
    })
}
