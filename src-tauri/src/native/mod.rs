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

/// Run an async function body in the page and return the string it resolves to.
pub async fn eval_async(webview: &tauri::Webview, body: String) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        macos::eval_async(webview, body).await
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (webview, body);
        Err(UNSUPPORTED.into())
    }
}

/// A PDF of part of the page (None: all of it), drawn by the system webview.
pub async fn create_pdf(
    webview: &tauri::Webview,
    rect: Option<SnapRect>,
) -> Result<Vec<u8>, String> {
    #[cfg(target_os = "macos")]
    {
        macos::create_pdf(webview, rect).await
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (webview, rect);
        Err(UNSUPPORTED.into())
    }
}

/// One PDF with every page of `parts`, in order; with `ratio` (height ÷ width)
/// short pages are padded to that shape.
pub fn merge_pdfs(parts: &[Vec<u8>], ratio: Option<f64>) -> Result<Vec<u8>, String> {
    #[cfg(target_os = "macos")]
    {
        macos::merge_pdfs(parts, ratio)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (parts, ratio);
        Err(UNSUPPORTED.into())
    }
}

/// PNG of a PDF's first page at `scale` pixels per point.
pub fn rasterize(pdf: &[u8], scale: f64) -> Result<Vec<u8>, String> {
    #[cfg(target_os = "macos")]
    {
        macos::rasterize(pdf, scale)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (pdf, scale);
        Err(UNSUPPORTED.into())
    }
}

#[cfg(not(target_os = "macos"))]
const UNSUPPORTED: &str =
    "Built-in PDF and PNG export needs macOS for now. Use the Chromium engine for PDFs.";

/// The built-in (system webview) engine is available on this platform.
pub const BUILTIN_EXPORT: bool = cfg!(target_os = "macos");
