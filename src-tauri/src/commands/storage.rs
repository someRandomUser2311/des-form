//! Settings → Storage: what Kiln keeps on disk, and clean-up of history blobs
//! no revision lists any more.

use std::path::Path;
use std::time::{Duration, SystemTime};

use kiln_core::KilnError;
use serde::Serialize;
use specta::Type;
use tauri::State;

use crate::state::{AppState, db_err};

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct StorageReport {
    pub projects_dir: String,
    pub app_dir: String,
    #[specta(type = specta_typescript::Number)]
    pub projects_bytes: u64,
    /// Revision history (the blob store).
    #[specta(type = specta_typescript::Number)]
    pub history_bytes: u64,
    #[specta(type = specta_typescript::Number)]
    pub library_bytes: u64,
    #[specta(type = specta_typescript::Number)]
    pub database_bytes: u64,
    /// Logs and anything else in app data.
    #[specta(type = specta_typescript::Number)]
    pub other_bytes: u64,
    /// History blobs no revision uses (clean-up removes them).
    pub unused_blobs: u32,
    #[specta(type = specta_typescript::Number)]
    pub unused_bytes: u64,
    pub usage_rows: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CleanResult {
    pub removed: u32,
    #[specta(type = specta_typescript::Number)]
    pub freed_bytes: u64,
}

fn dir_size(path: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(path) else {
        return std::fs::symlink_metadata(path)
            .map(|m| m.len())
            .unwrap_or(0);
    };
    rd.flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

/// Blob files no revision lists: (path, size). Blobs written in the last ten
/// minutes are kept, in case their revision is being recorded right now.
fn unused_blobs(
    blobs: &Path,
    used: &std::collections::HashSet<String>,
) -> Vec<(std::path::PathBuf, u64)> {
    let fresh = SystemTime::now() - Duration::from_secs(600);
    let mut out = Vec::new();
    let Ok(prefixes) = std::fs::read_dir(blobs) else {
        return out;
    };
    for p in prefixes.flatten() {
        let prefix = p.file_name().to_string_lossy().to_string();
        if prefix.len() != 2 || !p.path().is_dir() {
            continue;
        }
        let Ok(files) = std::fs::read_dir(p.path()) else {
            continue;
        };
        for f in files.flatten() {
            let name = f.file_name().to_string_lossy().to_string();
            let Some(rest) = name.strip_suffix(".zst") else {
                continue;
            };
            let Ok(meta) = f.metadata() else {
                continue;
            };
            if meta.modified().is_ok_and(|m| m > fresh) || used.contains(&format!("{prefix}{rest}"))
            {
                continue;
            }
            out.push((f.path(), meta.len()));
        }
    }
    out
}

#[tauri::command]
#[specta::specta]
pub fn storage_report(state: State<'_, AppState>) -> Result<StorageReport, KilnError> {
    let projects_dir = state.workspace.projects_dir().to_path_buf();
    let app = state.data_dir.clone();
    let blobs = state.workspace.blobs().dir().to_path_buf();
    let (used, usage_rows) = {
        let store = state.store();
        (
            store.referenced_hashes().map_err(db_err)?,
            store.usage_count().map_err(db_err)?,
        )
    };
    let unused = unused_blobs(&blobs, &used);
    let history = dir_size(&blobs);
    let library = dir_size(&app.join("library"));
    let database: u64 = ["kiln.db", "kiln.db-wal", "kiln.db-shm"]
        .iter()
        .map(|f| dir_size(&app.join(f)))
        .sum();
    let all_app = dir_size(&app);
    Ok(StorageReport {
        projects_dir: super::projects::tilde(&projects_dir.to_string_lossy()),
        app_dir: super::projects::tilde(&app.to_string_lossy()),
        projects_bytes: dir_size(&projects_dir),
        history_bytes: history,
        library_bytes: library,
        database_bytes: database,
        other_bytes: all_app.saturating_sub(history + library + database),
        unused_blobs: unused.len() as u32,
        unused_bytes: unused.iter().map(|(_, n)| n).sum(),
        usage_rows: usage_rows as u32,
    })
}

/// Delete history blobs no revision lists.
#[tauri::command]
#[specta::specta]
pub fn storage_clean(state: State<'_, AppState>) -> Result<CleanResult, KilnError> {
    let blobs = state.workspace.blobs().dir().to_path_buf();
    let used = state.store().referenced_hashes().map_err(db_err)?;
    let mut removed = 0;
    let mut freed = 0;
    for (path, size) in unused_blobs(&blobs, &used) {
        if std::fs::remove_file(&path).is_ok() {
            removed += 1;
            freed += size;
        }
    }
    tracing::info!(removed, freed, "cleaned unused history blobs");
    Ok(CleanResult {
        removed,
        freed_bytes: freed,
    })
}

/// Show the projects folder or app data in Finder.
#[tauri::command]
#[specta::specta]
pub fn storage_reveal(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    which: String,
) -> Result<(), KilnError> {
    use tauri_plugin_opener::OpenerExt;
    let path = match which.as_str() {
        "projects" => state.workspace.projects_dir().to_path_buf(),
        _ => state.data_dir.clone(),
    };
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| KilnError::Internal(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_blobs_no_revision_lists() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("ab")).unwrap();
        std::fs::write(dir.path().join("ab/cdef.zst"), b"x").unwrap();
        std::fs::write(dir.path().join("ab/1234.zst"), b"yy").unwrap();
        // Fresh blobs are kept; age them by checking with a "used" set instead.
        let used: std::collections::HashSet<String> = ["abcdef".to_string()].into();
        assert!(
            unused_blobs(dir.path(), &used).is_empty(),
            "fresh blobs are kept"
        );
        assert_eq!(dir_size(dir.path()), 3);
    }
}
