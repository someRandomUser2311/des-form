//! PDF and PNG export commands (requirements EX-3, EX-4).

use std::path::PathBuf;
use std::sync::Arc;

use kiln_core::KilnError;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, State};

use crate::commands::projects::{ExportOutcome, project, root};
use crate::export::{PdfEngine, PdfLayout, PngTarget, Source};
use crate::projects_rt::ProjectsRuntime;
use crate::state::AppState;

/// Which PDF engines this Mac has.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ExportEngines {
    /// The system webview can make PDFs and PNGs (macOS).
    pub builtin: bool,
    /// The installed Chrome or Edge, by name.
    pub chromium: Option<String>,
    pub chromium_path: Option<String>,
}

#[tauri::command]
#[specta::specta]
pub fn export_engines() -> ExportEngines {
    let found = kiln_export::chromium::find_browser();
    ExportEngines {
        builtin: crate::native::BUILTIN_EXPORT,
        chromium: found.as_deref().map(kiln_export::chromium::browser_name),
        chromium_path: found.map(|p| super::projects::tilde(&p.to_string_lossy())),
    }
}

#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PdfOptions {
    pub layout: PdfLayout,
    pub engine: PdfEngine,
    /// Layout width in CSS pixels (the viewport preset).
    pub width: u32,
}

#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PngOptions {
    pub target: PngTarget,
    pub width: u32,
    /// Viewport height, for the first-screen target.
    pub height: u32,
    /// Pixels per CSS pixel (1–3).
    pub scale: f64,
}

fn source(state: &AppState, id: &str, width: u32, height: u32) -> Result<Source, KilnError> {
    Ok(Source {
        project_id: id.to_string(),
        root: root(state, id)?,
        entry: project(state, id)?.entry,
        width,
        height,
    })
}

fn engine_err(e: String) -> KilnError {
    KilnError::Internal(e)
}

/// Export the page or deck as a PDF.
#[tauri::command]
#[specta::specta]
pub async fn export_project_pdf(
    app: AppHandle,
    state: State<'_, AppState>,
    rt: State<'_, Arc<ProjectsRuntime>>,
    id: String,
    path: String,
    options: PdfOptions,
) -> Result<ExportOutcome, KilnError> {
    rt.flush(&id);
    let src = source(&state, &id, options.width, 900)?;
    let out = PathBuf::from(&path);
    let written = match options.engine {
        PdfEngine::Builtin => crate::export::pdf_builtin(&app, &src, options.layout, &out).await,
        PdfEngine::Chromium => {
            let out = out.clone();
            tauri::async_runtime::spawn_blocking(move || {
                crate::export::pdf_chromium(&src, options.layout, &out)
            })
            .await
            .map_err(|e| KilnError::Internal(e.to_string()))?
        }
    }
    .map_err(engine_err)?;
    tracing::info!(%path, pages = written.pages, engine = ?options.engine, layout = ?options.layout, "exported PDF");
    Ok(ExportOutcome {
        path,
        files: 1,
        bytes: written.bytes,
        warnings: written.warnings,
        pages: Some(written.pages),
    })
}

/// Export the page, the first screen, one element or one slide as a PNG.
#[tauri::command]
#[specta::specta]
pub async fn export_project_png(
    app: AppHandle,
    state: State<'_, AppState>,
    rt: State<'_, Arc<ProjectsRuntime>>,
    id: String,
    path: String,
    options: PngOptions,
) -> Result<ExportOutcome, KilnError> {
    rt.flush(&id);
    let src = source(&state, &id, options.width, options.height)?;
    let out = PathBuf::from(&path);
    let written = crate::export::png(&app, &src, &options.target, options.scale, &out)
        .await
        .map_err(engine_err)?;
    tracing::info!(%path, bytes = written.bytes, target = ?options.target, "exported PNG");
    Ok(ExportOutcome {
        path,
        files: 1,
        bytes: written.bytes,
        warnings: written.warnings,
        pages: None,
    })
}
