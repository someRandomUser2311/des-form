//! Projects on disk: templates, design systems, the blob store and revision
//! history (snapshots, undo/redo). No Tauri dependency, so it is tested directly.

mod blobs;
mod diff;
mod fsx;
mod library;
mod resources;
mod workspace;

pub use blobs::{BlobStore, hash_bytes};
pub use diff::{DiffLine, FileDiff, FileStatus, LineKind, diff_file, diff_files};
pub use fsx::{is_ignored_name, safe_rel, write_atomic};
pub use library::{
    CheckRow, CraftGuide, DS_AUTHOR_SKILL, DS_TEMPLATE, FolderCheck, LibFile, Library, NewSkill,
    Skill, Template, Token, front_matter, manifest_from, parse_tokens,
};
pub use resources::{DEFAULT_DESIGN_SYSTEM, DesignSystem, Fonts, Swatches};
pub use workspace::{
    DesignDraft, FileKind, FileText, HistoryMove, HistoryState, MAX_TEXT_BYTES, NewProject,
    ProjectFile, Workspace, Written, slugify, title_from_brief,
};

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("{0}")]
    Invalid(String),
    /// The file changed on disk since it was read.
    #[error("{0}")]
    Conflict(String),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Store(#[from] kiln_store::StoreError),
    #[error("bad project metadata: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T, E = ProjectError> = std::result::Result<T, E>;
