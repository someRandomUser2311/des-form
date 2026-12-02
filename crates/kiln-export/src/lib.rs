//! Exports: a single self-contained HTML file, and a ZIP of the project folder.
//! (PDF and PNG come with the native capture work in M14.)

mod css;
mod inline;
mod zip_folder;

use std::path::Path;

pub use inline::{Inlined, inline_html};
pub use zip_folder::{Zipped, zip_folder};

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),
}

/// Inline `entry` and write it to `out` (atomically).
pub fn export_html(root: &Path, entry: &str, out: &Path) -> Result<Inlined, ExportError> {
    let inlined = inline_html(root, entry)?;
    write_atomic(out, inlined.html.as_bytes())?;
    Ok(inlined)
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(
        ".{}.kiln-export-{}",
        path.file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default(),
        std::process::id()
    ));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}
