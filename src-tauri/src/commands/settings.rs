//! Small app settings stored in the database.

use kiln_core::KilnError;
use serde::Serialize;
use specta::Type;
use tauri::State;

use crate::state::{AppState, db_err};

pub const DEFAULT_MODEL: &str = "models.default";
pub const ONBOARDED: &str = "app.onboarded";
pub const PREVIEW_ASSET_MODE: &str = "preview.assetMode";

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub default_model_id: Option<String>,
    pub onboarded: bool,
    /// The encrypted file API keys are saved in (`None` only in debug runs
    /// with `KILN_DEV_SECRETS=memory`, which keep them in memory).
    pub secrets_file: Option<String>,
    /// The file is in a folder the user chose (not the app data folder).
    pub secrets_custom: bool,
}

#[tauri::command]
#[specta::specta]
pub fn app_settings(state: State<'_, AppState>) -> Result<AppSettings, KilnError> {
    let store = state.store();
    Ok(AppSettings {
        default_model_id: store
            .setting::<Option<String>>(DEFAULT_MODEL)
            .map_err(db_err)?
            .flatten(),
        onboarded: store.setting(ONBOARDED).map_err(db_err)?.unwrap_or(false),
        secrets_file: state
            .secrets_file
            .as_ref()
            .map(|f| f.path().display().to_string()),
        secrets_custom: store
            .setting::<Option<String>>(crate::state::SECRETS_DIR)
            .map_err(db_err)?
            .flatten()
            .is_some(),
    })
}

/// Move the secrets file to `dir` (`None`: back to the app data folder).
/// Returns the new file path.
#[tauri::command]
#[specta::specta]
pub fn set_secrets_dir(
    state: State<'_, AppState>,
    dir: Option<String>,
) -> Result<String, KilnError> {
    let Some(file) = &state.secrets_file else {
        return Err(KilnError::Invalid(
            "API keys are kept in memory in this debug run".into(),
        ));
    };
    let target = match dir.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
        Some(d) => {
            let p = std::path::PathBuf::from(d);
            if !p.is_absolute() {
                return Err(KilnError::Invalid("choose a full folder path".into()));
            }
            p
        }
        None => state.data_dir.clone(),
    };
    let path = file.move_to(&target).map_err(db_err)?;
    let custom = (target != state.data_dir).then(|| target.display().to_string());
    state
        .store()
        .set_setting(crate::state::SECRETS_DIR, &custom)
        .map_err(db_err)?;
    tracing::info!(secrets = %path.display(), "secrets file moved");
    Ok(path.display().to_string())
}

#[tauri::command]
#[specta::specta]
pub fn set_default_model(
    state: State<'_, AppState>,
    model_id: Option<String>,
) -> Result<(), KilnError> {
    let store = state.store();
    if let Some(id) = &model_id {
        store.model(id).map_err(db_err)?;
    }
    store.set_setting(DEFAULT_MODEL, &model_id).map_err(db_err)
}

#[tauri::command]
#[specta::specta]
pub fn set_onboarded(state: State<'_, AppState>, done: bool) -> Result<(), KilnError> {
    state.store().set_setting(ONBOARDED, &done).map_err(db_err)
}
