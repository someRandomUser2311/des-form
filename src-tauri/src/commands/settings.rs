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
    /// Whether keys go to the OS keychain (false only in debug runs with `KILN_DEV_SECRETS=memory`).
    pub keychain: bool,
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
        keychain: !(cfg!(debug_assertions)
            && std::env::var("KILN_DEV_SECRETS").as_deref() == Ok("memory")),
    })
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
