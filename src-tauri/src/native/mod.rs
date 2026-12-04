//! Native webview calls.

#[cfg(target_os = "macos")]
mod macos;

/// A rectangle in the main webview, in CSS pixels.
#[derive(Debug, Clone, Copy, serde::Deserialize, specta::Type)]
pub struct SnapRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// PNG of part of the webview as it's drawn now (requirements CM-4: an
/// element's screenshot for the agent). None where the platform can't.
pub async fn snapshot(webview: &tauri::Webview, rect: SnapRect) -> Result<Option<Vec<u8>>, String> {
    #[cfg(target_os = "macos")]
    {
        macos::snapshot(webview, rect).await.map(Some)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (webview, rect);
        Ok(None)
    }
}
