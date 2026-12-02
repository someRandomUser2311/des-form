use serde::Serialize;
use specta::Type;

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DevStartup {
    /// Folder to open in the debug preview page (`KILN_DEV_OPEN`).
    pub open_folder: Option<String>,
}

/// Debug builds only: lets `KILN_DEV_OPEN=/path npm run tauri dev` jump straight
/// into the preview spike page. Always `None` in release builds.
#[tauri::command]
#[specta::specta]
pub fn dev_startup() -> Option<DevStartup> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var("KILN_DEV_OPEN").ok().map(|f| DevStartup {
        open_folder: Some(f),
    })
}

/// Debug builds only: forward a line from the UI to the app log.
#[tauri::command]
#[specta::specta]
pub fn dev_log(message: String) {
    if cfg!(debug_assertions) {
        let message: String = message.chars().take(8_000).collect();
        tracing::info!(target: "kiln::ui", "{message}");
    }
}
