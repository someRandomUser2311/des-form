//! Project folders and their revision history.
//!
//! A project is a plain folder (`index.html`, `styles.css`, `tokens.css`, assets)
//! plus `.kiln/project.json` holding its id. Every snapshot records the full list
//! of tracked files (path → BLAKE3) as a revision; file contents go to the blob
//! store. Undo/redo write an older or newer revision back to the folder and move
//! the project's HEAD.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::SystemTime;

use kiln_store::{
    FileEntry, NewRevision, ProjectKind, ProjectRow, RevisionRow, RevisionSource, Store,
};
use serde::{Deserialize, Serialize};

use crate::blobs::{BlobStore, hash_bytes};
use crate::fsx::{prune_empty_dirs, safe_rel, walk, write_atomic};
use crate::library::{DS_AUTHOR_SKILL, DS_TEMPLATE, Library};
use crate::resources::DEFAULT_DESIGN_SYSTEM;
use crate::{ProjectError, Result};

/// Most files a project may track; more are left out of revisions.
pub const MAX_FILES: usize = 5_000;
/// Larger files are not versioned.
pub const MAX_TRACKED_BYTES: u64 = 64 * 1024 * 1024;
/// Largest file the code view reads or writes.
pub const MAX_TEXT_BYTES: usize = 5 * 1024 * 1024;

/// What the UI asks for when creating a project.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct NewProject {
    /// Defaults to a title derived from the brief.
    pub name: Option<String>,
    pub kind: ProjectKind,
    pub design_system_id: Option<String>,
    pub brief: Option<String>,
    /// Start from this library template instead of the kind's own.
    #[serde(default)]
    pub template_id: Option<String>,
    /// The agent follows this library skill on every run.
    #[serde(default)]
    pub skill_id: Option<String>,
}

/// A project that drafts a design system with the agent: a new one from a
/// brief, or a revision of one already in the library.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DesignDraft {
    pub name: String,
    /// What the user asked for; sent to the agent as the first message.
    pub brief: String,
    /// Start from this system's files (a new system based on it).
    pub base_id: Option<String>,
    /// Revise this user system (saving replaces it). Bundled systems are copied instead.
    pub edit_id: Option<String>,
    /// Copy this folder's stylesheets into `reference/` for the agent to read.
    pub reference_dir: Option<String>,
}

/// Undo/redo state for the Studio toolbar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct HistoryState {
    pub head: Option<RevisionRow>,
    pub can_undo: bool,
    pub can_redo: bool,
    /// Label of the revision undo would take back.
    pub undo_label: Option<String>,
    /// Label of the revision redo would bring back.
    pub redo_label: Option<String>,
    pub revisions: u32,
}

/// A file Kiln itself wrote or deleted (`hash: None`), so the folder watcher can
/// tell its own writes from edits made in other apps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub path: PathBuf,
    pub hash: Option<String>,
}

/// Result of undo/redo.
#[derive(Debug, Clone)]
pub struct HistoryMove {
    pub history: HistoryState,
    /// Relative paths whose content changed on disk.
    pub changed: Vec<String>,
    pub written: Vec<Written>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum FileKind {
    Html,
    Css,
    Js,
    Json,
    Svg,
    Markdown,
    Text,
    Image,
    Font,
    Other,
}

impl FileKind {
    pub fn of(path: &str) -> Self {
        let ext = path
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "html" | "htm" => Self::Html,
            "css" => Self::Css,
            "js" | "mjs" => Self::Js,
            "json" => Self::Json,
            "svg" => Self::Svg,
            "md" | "markdown" => Self::Markdown,
            "txt" | "csv" | "xml" | "webmanifest" => Self::Text,
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "ico" | "bmp" => Self::Image,
            "woff" | "woff2" | "ttf" | "otf" => Self::Font,
            _ => Self::Other,
        }
    }

    /// Opens in the code view.
    pub fn is_text(self) -> bool {
        !matches!(self, Self::Image | Self::Font | Self::Other)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ProjectFile {
    pub path: String,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub size: u64,
    pub kind: FileKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FileText {
    pub path: String,
    pub text: String,
    /// BLAKE3 hex of the bytes on disk; send back as `base_hash` when saving.
    pub hash: String,
}

#[derive(Serialize, Deserialize)]
struct Marker {
    id: String,
    kiln: u32,
}

const MARKER: &str = ".kiln/project.json";

/// Remembers file hashes by (size, mtime) so snapshots don't re-read unchanged files.
type HashCache = Mutex<HashMap<PathBuf, (u64, SystemTime, String)>>;

pub struct Workspace {
    blobs: BlobStore,
    library: Library,
    projects_dir: PathBuf,
    cache: HashCache,
    locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn manifest_map(files: &[FileEntry]) -> BTreeMap<&str, &FileEntry> {
    files.iter().map(|f| (f.path.as_str(), f)).collect()
}

impl Workspace {
    /// `blob_dir` holds revision contents; new projects go in `projects_dir`;
    /// the user's skills, templates and design systems live in `library_dir`.
    pub fn new(
        blob_dir: impl Into<PathBuf>,
        projects_dir: impl Into<PathBuf>,
        library_dir: impl Into<PathBuf>,
    ) -> Result<Self> {
        Ok(Self {
            blobs: BlobStore::new(blob_dir)?,
            library: Library::new(library_dir),
            projects_dir: projects_dir.into(),
            cache: Mutex::new(HashMap::new()),
            locks: Mutex::new(HashMap::new()),
        })
    }

    pub fn projects_dir(&self) -> &Path {
        &self.projects_dir
    }

    /// The projects folder, created if needed, as a canonical path (so roots
    /// compare equal however the folder was reached).
    fn base_dir(&self) -> Result<PathBuf> {
        std::fs::create_dir_all(&self.projects_dir)?;
        Ok(self.projects_dir.canonicalize()?)
    }

    pub fn library(&self) -> &Library {
        &self.library
    }

    pub fn blobs(&self) -> &BlobStore {
        &self.blobs
    }

    /// The project's write lock. Everything that changes a project's files or
    /// HEAD holds it (snapshots, undo, agent runs).
    pub fn project_lock(&self, id: &str) -> Arc<Mutex<()>> {
        lock(&self.locks).entry(id.to_string()).or_default().clone()
    }

    // ---------------------------------------------------------------- create

    /// Create a project folder from a template (the kind's own unless one is
    /// picked) and the design system's tokens, and record the first revision.
    pub fn create(&self, db: &Mutex<Store>, input: NewProject) -> Result<ProjectRow> {
        let template = input
            .template_id
            .as_deref()
            .and_then(|id| self.library.template(id))
            .filter(|t| !t.hidden);
        let kind = template.as_ref().map(|t| t.kind).unwrap_or(input.kind);
        let ds_id = input
            .design_system_id
            .filter(|id| self.library.design_system(id).is_some())
            .unwrap_or_else(|| DEFAULT_DESIGN_SYSTEM.to_string());
        let skill_id = input
            .skill_id
            .filter(|id| self.library.skill(id).is_some_and(|s| !s.hidden));
        let template_id = template
            .as_ref()
            .map(|t| t.id.clone())
            .unwrap_or_else(|| kind.as_str().to_string());
        let label = match &template {
            Some(t) => format!("Created from the {} template", t.name),
            None => format!("Created from the {} template", kind.label().to_lowercase()),
        };
        let tokens = self.library.design_file(&ds_id, "tokens.css");
        self.create_from(
            db,
            Seed {
                name: input.name,
                brief: input.brief,
                kind,
                template_id: &template_id,
                extra: tokens
                    .map(|t| ("tokens.css".to_string(), t.into_bytes()))
                    .into_iter()
                    .collect(),
                design_system_id: Some(ds_id),
                skill_id,
                ds_draft: None,
                label,
            },
        )
    }

    /// Create a project that drafts a design system with the agent. It starts
    /// from a specimen page and the base system's files (or the one being
    /// revised), follows the design-system skill, and its brief is the request.
    pub fn create_design_draft(&self, db: &Mutex<Store>, input: DesignDraft) -> Result<ProjectRow> {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(ProjectError::Invalid(
                "Give the design system a name.".into(),
            ));
        }
        let editing = input
            .edit_id
            .as_deref()
            .and_then(|id| self.library.design_system(id));
        let base = editing.clone().or_else(|| {
            input
                .base_id
                .as_deref()
                .and_then(|id| self.library.design_system(id))
        });
        // Revising a user system saves over it; anything else is a new system.
        let target = match &editing {
            Some(ds) if !ds.builtin => ds.id.clone(),
            _ => self.library.new_design_id(name),
        };
        let mut extra: Vec<(String, Vec<u8>)> = match &base {
            Some(b) => self
                .library
                .design_contents(&b.id)
                .into_iter()
                .filter(|(p, _)| p != "manifest.json")
                .collect(),
            None => Vec::new(),
        };
        if base.is_none() {
            // A neutral starting point the agent rewrites.
            if let Some(t) = self
                .library
                .design_file(DEFAULT_DESIGN_SYSTEM, "tokens.css")
            {
                extra.push(("tokens.css".into(), t.into_bytes()));
            }
            extra.push((
                "DESIGN.md".into(),
                format!("# {name}\n\n(The agent writes this guide.)\n").into_bytes(),
            ));
        }
        if let Some(dir) = input
            .reference_dir
            .as_deref()
            .filter(|d| !d.trim().is_empty())
        {
            extra.extend(reference_styles(Path::new(dir))?);
        }
        let brief = input.brief.trim();
        let request = match (&editing, brief.is_empty()) {
            (Some(ds), true) => format!("Revise the {} design system.", ds.name),
            (Some(ds), false) => format!("Revise the {} design system: {brief}", ds.name),
            (None, true) => format!("Create the {name} design system."),
            (None, false) => format!("Create the {name} design system. {brief}"),
        };
        let label = match &editing {
            Some(ds) => format!("Draft of {}", ds.name),
            None => format!("Draft of {name}"),
        };
        self.create_from(
            db,
            Seed {
                name: Some(format!("{name} (design system)")),
                brief: Some(request),
                kind: ProjectKind::Prototype,
                template_id: DS_TEMPLATE,
                extra,
                design_system_id: None,
                skill_id: Some(DS_AUTHOR_SKILL.to_string()),
                ds_draft: Some(target),
                label,
            },
        )
    }

    fn create_from(&self, db: &Mutex<Store>, seed: Seed<'_>) -> Result<ProjectRow> {
        let brief = seed
            .brief
            .map(|b| b.trim().to_string())
            .filter(|b| !b.is_empty());
        let name = seed
            .name
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .or_else(|| brief.as_deref().and_then(title_from_brief))
            .unwrap_or_else(|| format!("Untitled {}", seed.kind.label().to_lowercase()));
        let name = clip(&name, 120);

        let root = unique_dir(&self.base_dir()?, &slugify(&name));
        std::fs::create_dir(&root)?;
        let result = (|| -> Result<ProjectRow> {
            let title = escape_html(&name);
            for (rel, bytes) in self.library.template_files(seed.template_id) {
                let path = root.join(&rel);
                if FileKind::of(&rel).is_text() {
                    let text = String::from_utf8_lossy(&bytes).replace("{{title}}", &title);
                    write_atomic(&path, text.as_bytes())?;
                } else {
                    write_atomic(&path, &bytes)?;
                }
            }
            for (rel, bytes) in &seed.extra {
                let Some(rel) = safe_rel(rel) else { continue };
                write_atomic(&root.join(rel), bytes)?;
            }
            let mut row = ProjectRow::new(None, &name, seed.kind, &root.to_string_lossy());
            row.design_system_id = seed.design_system_id.clone();
            row.brief = brief.clone();
            row.skill_id = seed.skill_id.clone();
            row.ds_draft = seed.ds_draft.clone();
            write_marker(&root, &row.id)?;
            lock(db).insert_project(&row)?;
            Ok(row)
        })();
        let row = match result {
            Ok(row) => row,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&root);
                return Err(e);
            }
        };
        self.snapshot(db, &row.id, RevisionSource::Create, &seed.label)?;
        tracing::info!(id = %row.id, root = %row.root, "project created");
        Ok(lock(db).project(&row.id)?)
    }

    /// Add an existing folder as a project, or relink a moved/trashed one by the
    /// id in its `.kiln/project.json`.
    pub fn import(&self, db: &Mutex<Store>, path: &Path) -> Result<ProjectRow> {
        let root = path
            .canonicalize()
            .map_err(|_| ProjectError::NotFound(path.display().to_string()))?;
        if !root.is_dir() {
            return Err(ProjectError::Invalid(format!(
                "{} is not a folder",
                root.display()
            )));
        }
        let entry = find_entry(&root)
            .ok_or_else(|| ProjectError::Invalid("the folder has no HTML file".into()))?;
        let root_str = root.to_string_lossy().into_owned();

        if let Some(existing) = lock(db).find_project_by_root(&root_str)? {
            return Ok(existing);
        }
        let marker_id = read_marker(&root);
        if let Some(id) = &marker_id {
            let known = lock(db).find_project(id)?;
            if let Some(p) = known {
                let old = PathBuf::from(&p.root);
                // Same project moved or back from the Trash: relink. If the old
                // folder is still live elsewhere, this is a copy: new id below.
                let same = old.canonicalize().is_ok_and(|o| o == root);
                if same || p.trashed_at.is_some() || !old.exists() {
                    lock(db).relink_project(id, &root_str)?;
                    tracing::info!(%id, root = %root_str, "project relinked");
                    self.snapshot(db, id, RevisionSource::Import, "Relinked folder")?;
                    return Ok(lock(db).project(id)?);
                }
            }
        }
        let reuse = marker_id.filter(|id| lock(db).find_project(id).ok().flatten().is_none());
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Imported project".into());
        let mut row = ProjectRow::new(reuse, &name, ProjectKind::Prototype, &root_str);
        row.entry = entry;
        write_marker(&root, &row.id)?;
        lock(db).insert_project(&row)?;
        self.snapshot(db, &row.id, RevisionSource::Import, "Imported folder")?;
        tracing::info!(id = %row.id, root = %root_str, "project imported");
        Ok(lock(db).project(&row.id)?)
    }

    /// Rename a project. Folders Kiln created (inside the projects folder) are
    /// renamed on disk too.
    pub fn rename(&self, db: &Mutex<Store>, id: &str, name: &str) -> Result<ProjectRow> {
        let name = clip(name.trim(), 120);
        if name.is_empty() {
            return Err(ProjectError::Invalid("the name can't be empty".into()));
        }
        let _guard = self.project_lock(id);
        let _guard = lock(&_guard);
        let p = lock(db).project(id)?;
        let old = PathBuf::from(&p.root);
        let mut root = old.clone();
        let managed = self
            .projects_dir
            .canonicalize()
            .ok()
            .zip(old.parent().and_then(|d| d.canonicalize().ok()))
            .is_some_and(|(a, b)| a == b);
        let current_slug = old.file_name().map(|n| n.to_string_lossy().into_owned());
        let slug = slugify(&name);
        if managed && old.is_dir() && current_slug.as_deref() != Some(slug.as_str()) {
            root = unique_dir(&self.base_dir()?, &slug);
            std::fs::rename(&old, &root)?;
            lock(&self.cache).retain(|k, _| !k.starts_with(&old));
        }
        lock(db).rename_project(id, &name, &root.to_string_lossy())?;
        Ok(lock(db).project(id)?)
    }

    /// Copy a project's folder into a new project with its own history.
    pub fn duplicate(&self, db: &Mutex<Store>, id: &str) -> Result<ProjectRow> {
        let src = lock(db).project(id)?;
        let src_root = PathBuf::from(&src.root);
        let name = clip(&format!("{} copy", src.name), 120);
        let root = unique_dir(&self.base_dir()?, &slugify(&name));
        std::fs::create_dir(&root)?;
        let result = (|| -> Result<ProjectRow> {
            let (files, _) = walk(&src_root, MAX_FILES)?;
            for f in files {
                let dest = root.join(&f.rel);
                if let Some(dir) = dest.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                std::fs::copy(&f.abs, &dest)?;
            }
            let mut row = ProjectRow::new(None, &name, src.kind, &root.to_string_lossy());
            row.design_system_id = src.design_system_id.clone();
            row.skill_id = src.skill_id.clone();
            row.model_id = src.model_id.clone();
            row.entry = src.entry.clone();
            row.brief = src.brief.clone();
            write_marker(&root, &row.id)?;
            lock(db).insert_project(&row)?;
            Ok(row)
        })();
        let row = match result {
            Ok(r) => r,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&root);
                return Err(e);
            }
        };
        self.snapshot(
            db,
            &row.id,
            RevisionSource::Create,
            &format!("Duplicated from “{}”", src.name),
        )?;
        Ok(lock(db).project(&row.id)?)
    }

    /// Move the project folder to the system Trash. Its history stays, so
    /// importing the folder again (after restoring it) brings everything back.
    pub fn trash(&self, db: &Mutex<Store>, id: &str) -> Result<()> {
        let _guard = self.project_lock(id);
        let _guard = lock(&_guard);
        let p = lock(db).project(id)?;
        let root = PathBuf::from(&p.root);
        if root.exists() {
            move_to_trash(&root)?;
        }
        lock(&self.cache).retain(|k, _| !k.starts_with(&root));
        lock(db).set_project_trashed(id, true)?;
        tracing::info!(%id, root = %p.root, "project moved to Trash");
        Ok(())
    }

    // ---------------------------------------------------------------- history

    /// Record the folder's current state as a revision if anything changed since
    /// HEAD. Returns the new revision, or `None` when nothing changed.
    pub fn snapshot(
        &self,
        db: &Mutex<Store>,
        id: &str,
        source: RevisionSource,
        label: &str,
    ) -> Result<Option<RevisionRow>> {
        let guard = self.project_lock(id);
        let _guard = lock(&guard);
        self.snapshot_locked(db, id, source, label, None)
    }

    /// Like `snapshot`, for an agent run: the revision carries the run id.
    pub fn snapshot_run(
        &self,
        db: &Mutex<Store>,
        id: &str,
        label: &str,
        run_id: &str,
    ) -> Result<Option<RevisionRow>> {
        let guard = self.project_lock(id);
        let _guard = lock(&guard);
        self.snapshot_locked(db, id, RevisionSource::Agent, label, Some(run_id))
    }

    fn snapshot_locked(
        &self,
        db: &Mutex<Store>,
        id: &str,
        source: RevisionSource,
        label: &str,
        run_id: Option<&str>,
    ) -> Result<Option<RevisionRow>> {
        let p = lock(db).project(id)?;
        let root = PathBuf::from(&p.root);
        if !root.is_dir() {
            return Err(ProjectError::NotFound(format!("project folder {}", p.root)));
        }
        let files = self.scan(&root)?;
        let head_files = match &p.head_revision_id {
            Some(h) => lock(db).revision_files(h)?,
            None => Vec::new(),
        };
        let (before, after) = (manifest_map(&head_files), manifest_map(&files));
        let mut rev = NewRevision {
            project_id: id.to_string(),
            parent_id: p.head_revision_id.clone(),
            source,
            label: label.to_string(),
            run_id: run_id.map(str::to_string),
            ..Default::default()
        };
        for (path, f) in &after {
            match before.get(path) {
                None => {
                    rev.files_added += 1;
                    rev.paths.push(path.to_string());
                }
                Some(old) if old.hash != f.hash => {
                    rev.files_changed += 1;
                    rev.paths.push(path.to_string());
                }
                _ => {}
            }
        }
        for path in before.keys().filter(|p| !after.contains_key(*p)) {
            rev.files_removed += 1;
            rev.paths.push(path.to_string());
        }
        if rev.paths.is_empty() && p.head_revision_id.is_some() {
            return Ok(None);
        }
        let row = lock(db).insert_revision(rev, &files)?;
        tracing::debug!(%id, seq = row.seq, label = %row.label, files = row.paths.len(), "revision recorded");
        Ok(Some(row))
    }

    /// Hash every tracked file, storing new contents in the blob store.
    fn scan(&self, root: &Path) -> Result<Vec<FileEntry>> {
        let (walked, truncated) = walk(root, MAX_FILES)?;
        if truncated {
            tracing::warn!(root = %root.display(), "more than {MAX_FILES} files; the rest are not versioned");
        }
        let mut out = Vec::with_capacity(walked.len());
        for w in walked {
            let size = w.meta.len();
            if size > MAX_TRACKED_BYTES {
                tracing::warn!(path = %w.rel, size, "file too large to version");
                continue;
            }
            let mtime = w.meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            let cached = lock(&self.cache)
                .get(&w.abs)
                .filter(|(s, m, h)| *s == size && *m == mtime && self.blobs.has(h))
                .map(|(_, _, h)| h.clone());
            let hash = match cached {
                Some(h) => h,
                None => {
                    let bytes = std::fs::read(&w.abs)?;
                    let h = self.blobs.put(&bytes)?;
                    lock(&self.cache).insert(w.abs.clone(), (size, mtime, h.clone()));
                    h
                }
            };
            out.push(FileEntry {
                path: w.rel,
                hash,
                size,
            });
        }
        Ok(out)
    }

    pub fn history(&self, db: &Mutex<Store>, id: &str) -> Result<HistoryState> {
        let store = lock(db);
        let p = store.project(id)?;
        let revisions = store.count_revisions(id)?;
        let Some(head_id) = p.head_revision_id else {
            return Ok(HistoryState {
                head: None,
                can_undo: false,
                can_redo: false,
                undo_label: None,
                redo_label: None,
                revisions,
            });
        };
        let head = store.revision(&head_id)?;
        let redo = store.revision_children(&head_id)?.into_iter().next();
        Ok(HistoryState {
            can_undo: head.parent_id.is_some(),
            undo_label: head.parent_id.as_ref().map(|_| head.label.clone()),
            can_redo: redo.is_some(),
            redo_label: redo.map(|r| r.label),
            head: Some(head),
            revisions,
        })
    }

    /// Go back to HEAD's parent. Unrecorded changes on disk are recorded first,
    /// so undo never loses work.
    pub fn undo(&self, db: &Mutex<Store>, id: &str) -> Result<HistoryMove> {
        self.step(db, id, true)
    }

    /// Go forward to the newest revision made on top of HEAD.
    pub fn redo(&self, db: &Mutex<Store>, id: &str) -> Result<HistoryMove> {
        self.step(db, id, false)
    }

    fn step(&self, db: &Mutex<Store>, id: &str, back: bool) -> Result<HistoryMove> {
        let guard = self.project_lock(id);
        let _guard = lock(&guard);
        self.snapshot_locked(db, id, RevisionSource::External, "Unsaved changes", None)?;
        let p = lock(db).project(id)?;
        let Some(head_id) = p.head_revision_id.clone() else {
            return Ok(HistoryMove {
                history: self.history(db, id)?,
                changed: vec![],
                written: vec![],
            });
        };
        let target = {
            let store = lock(db);
            if back {
                store.revision(&head_id)?.parent_id
            } else {
                store
                    .revision_children(&head_id)?
                    .into_iter()
                    .next()
                    .map(|r| r.id)
            }
        };
        let Some(target) = target else {
            return Ok(HistoryMove {
                history: self.history(db, id)?,
                changed: vec![],
                written: vec![],
            });
        };
        let (from, to) = {
            let store = lock(db);
            (
                store.revision_files(&head_id)?,
                store.revision_files(&target)?,
            )
        };
        let (changed, written) = self.materialize(Path::new(&p.root), &from, &to)?;
        lock(db).set_project_head(id, &target, true)?;
        tracing::info!(%id, back, files = changed.len(), "history step");
        Ok(HistoryMove {
            history: self.history(db, id)?,
            changed,
            written,
        })
    }

    /// Bring back the files of an older revision as a new revision on top of
    /// HEAD (so it can itself be undone). With `only`, just those paths are
    /// restored and everything else stays as it is. Unrecorded changes are
    /// recorded first.
    pub fn restore(
        &self,
        db: &Mutex<Store>,
        id: &str,
        revision_id: &str,
        only: Option<&[String]>,
        label: &str,
    ) -> Result<HistoryMove> {
        let guard = self.project_lock(id);
        let _guard = lock(&guard);
        self.snapshot_locked(db, id, RevisionSource::External, "Unsaved changes", None)?;
        let p = lock(db).project(id)?;
        let target = lock(db).revision(revision_id)?;
        if target.project_id != id {
            return Err(ProjectError::Invalid(
                "revision belongs to another project".into(),
            ));
        }
        let (from, to) = {
            let store = lock(db);
            let from = match &p.head_revision_id {
                Some(h) => store.revision_files(h)?,
                None => Vec::new(),
            };
            let target = store.revision_files(revision_id)?;
            let to = match only {
                None => target,
                Some(paths) => {
                    let mut map: BTreeMap<String, FileEntry> =
                        from.iter().map(|f| (f.path.clone(), f.clone())).collect();
                    let old = manifest_map(&target);
                    for p in paths {
                        match old.get(p.as_str()) {
                            Some(f) => map.insert(p.clone(), (*f).clone()),
                            None => map.remove(p),
                        };
                    }
                    map.into_values().collect()
                }
            };
            (from, to)
        };
        let (changed, written) = self.materialize(Path::new(&p.root), &from, &to)?;
        if !changed.is_empty() {
            let (before, after) = (manifest_map(&from), manifest_map(&to));
            let mut rev = NewRevision {
                project_id: id.to_string(),
                parent_id: p.head_revision_id.clone(),
                source: RevisionSource::Restore,
                label: label.to_string(),
                ..Default::default()
            };
            for path in &changed {
                match (
                    before.contains_key(path.as_str()),
                    after.contains_key(path.as_str()),
                ) {
                    (false, true) => rev.files_added += 1,
                    (true, false) => rev.files_removed += 1,
                    _ => rev.files_changed += 1,
                }
                rev.paths.push(path.clone());
            }
            lock(db).insert_revision(rev, &to)?;
        }
        tracing::info!(%id, revision_id, files = changed.len(), "restored revision");
        Ok(HistoryMove {
            history: self.history(db, id)?,
            changed,
            written,
        })
    }

    /// A revision of this project, or an error naming what's wrong.
    fn own_revision(&self, db: &Mutex<Store>, id: &str, revision_id: &str) -> Result<RevisionRow> {
        let rev = lock(db).revision(revision_id)?;
        if rev.project_id != id {
            return Err(ProjectError::Invalid(
                "revision belongs to another project".into(),
            ));
        }
        Ok(rev)
    }

    /// One file as it was at a revision.
    pub fn revision_file(
        &self,
        db: &Mutex<Store>,
        id: &str,
        revision_id: &str,
        rel: &str,
    ) -> Result<Vec<u8>> {
        self.own_revision(db, id, revision_id)?;
        let files = lock(db).revision_files(revision_id)?;
        let f = files
            .iter()
            .find(|f| f.path == rel)
            .ok_or_else(|| ProjectError::NotFound(rel.to_string()))?;
        Ok(self.blobs.get(&f.hash)?)
    }

    /// Every file of a revision: path → contents.
    pub fn revision_contents(
        &self,
        db: &Mutex<Store>,
        id: &str,
        revision_id: &str,
    ) -> Result<BTreeMap<String, Vec<u8>>> {
        self.own_revision(db, id, revision_id)?;
        let files = lock(db).revision_files(revision_id)?;
        let mut out = BTreeMap::new();
        for f in files {
            out.insert(f.path, self.blobs.get(&f.hash)?);
        }
        Ok(out)
    }

    /// Line diffs from `from` (or an empty project) to `to`. Unchanged files
    /// are skipped without being read.
    pub fn diff_revisions(
        &self,
        db: &Mutex<Store>,
        id: &str,
        from: Option<&str>,
        to: &str,
    ) -> Result<Vec<crate::FileDiff>> {
        self.own_revision(db, id, to)?;
        let a = match from {
            Some(f) => {
                self.own_revision(db, id, f)?;
                lock(db).revision_files(f)?
            }
            None => vec![],
        };
        let b = lock(db).revision_files(to)?;
        let (ma, mb) = (manifest_map(&a), manifest_map(&b));
        let mut before = BTreeMap::new();
        let mut after = BTreeMap::new();
        for (path, f) in &ma {
            if mb.get(path).is_none_or(|g| g.hash != f.hash) {
                before.insert(path.to_string(), self.blobs.get(&f.hash)?);
            }
        }
        for (path, f) in &mb {
            if ma.get(path).is_none_or(|g| g.hash != f.hash) {
                after.insert(path.to_string(), self.blobs.get(&f.hash)?);
            }
        }
        Ok(crate::diff_files(&before, &after))
    }

    /// Name a revision as a checkpoint (HV-3). Without `revision_id` it names
    /// the current version, recording unsaved changes first. An empty name
    /// clears the checkpoint.
    pub fn checkpoint(
        &self,
        db: &Mutex<Store>,
        id: &str,
        revision_id: Option<&str>,
        name: &str,
        note: Option<&str>,
    ) -> Result<RevisionRow> {
        let name = name.trim();
        if name.chars().count() > 120 {
            return Err(ProjectError::Invalid("the name is too long".into()));
        }
        let note = note.map(str::trim).filter(|n| !n.is_empty());
        if note.is_some_and(|n| n.chars().count() > 2_000) {
            return Err(ProjectError::Invalid("the note is too long".into()));
        }
        let target = match revision_id {
            Some(r) => r.to_string(),
            None => {
                let guard = self.project_lock(id);
                let _guard = lock(&guard);
                self.snapshot_locked(db, id, RevisionSource::External, "Unsaved changes", None)?;
                lock(db).project(id)?.head_revision_id.ok_or_else(|| {
                    ProjectError::Invalid("the project has no revisions yet".into())
                })?
            }
        };
        self.own_revision(db, id, &target)?;
        let store = lock(db);
        if name.is_empty() {
            store.set_checkpoint(&target, None, None)?;
        } else {
            store.set_checkpoint(&target, Some(name), note)?;
        }
        tracing::info!(%id, revision = %target, "checkpoint");
        Ok(store.revision(&target)?)
    }

    /// Restore a revision (History). With `checkpoint_first`, the current
    /// version is named as a checkpoint before it is replaced, unless it
    /// already is one.
    pub fn restore_revision(
        &self,
        db: &Mutex<Store>,
        id: &str,
        revision_id: &str,
        checkpoint_first: bool,
    ) -> Result<HistoryMove> {
        let target = self.own_revision(db, id, revision_id)?;
        if checkpoint_first {
            let head = {
                let guard = self.project_lock(id);
                let _guard = lock(&guard);
                self.snapshot_locked(db, id, RevisionSource::External, "Unsaved changes", None)?;
                lock(db).project(id)?.head_revision_id
            };
            if let Some(h) = head {
                let row = lock(db).revision(&h)?;
                if row.checkpoint.is_none() && h != revision_id {
                    lock(db).set_checkpoint(
                        &h,
                        Some(&format!("Before restoring r{}", target.seq)),
                        None,
                    )?;
                }
            }
        }
        self.restore(
            db,
            id,
            revision_id,
            None,
            &format!("Restored revision {}", target.seq),
        )
    }

    /// Make the folder match `to`, given that it currently matches `from`.
    /// Untracked files are left alone.
    fn materialize(
        &self,
        root: &Path,
        from: &[FileEntry],
        to: &[FileEntry],
    ) -> Result<(Vec<String>, Vec<Written>)> {
        let (from_map, to_map) = (manifest_map(from), manifest_map(to));
        let mut changed = Vec::new();
        let mut written = Vec::new();
        for (path, f) in &to_map {
            if from_map.get(path).is_some_and(|old| old.hash == f.hash) {
                continue;
            }
            let rel =
                safe_rel(path).ok_or_else(|| ProjectError::Invalid(format!("bad path {path}")))?;
            let abs = root.join(&rel);
            let bytes = self.blobs.get(&f.hash)?;
            write_atomic(&abs, &bytes)?;
            changed.push(rel);
            written.push(Written {
                path: abs,
                hash: Some(f.hash.clone()),
            });
        }
        for path in from_map.keys().filter(|p| !to_map.contains_key(*p)) {
            let Some(rel) = safe_rel(path) else { continue };
            let abs = root.join(&rel);
            match std::fs::remove_file(&abs) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
            if let Some(dir) = abs.parent() {
                prune_empty_dirs(root, dir);
            }
            changed.push(rel);
            written.push(Written {
                path: abs,
                hash: None,
            });
        }
        Ok((changed, written))
    }

    // ---------------------------------------------------------------- files

    /// Tracked files, HTML first, then CSS, JS and the rest.
    pub fn list_files(&self, root: &Path) -> Result<Vec<ProjectFile>> {
        let (walked, _) = walk(root, MAX_FILES)?;
        let mut files: Vec<ProjectFile> = walked
            .into_iter()
            .map(|w| ProjectFile {
                kind: FileKind::of(&w.rel),
                size: w.meta.len(),
                path: w.rel,
            })
            .collect();
        let rank = |f: &ProjectFile| match f.kind {
            FileKind::Html => 0,
            FileKind::Css => 1,
            FileKind::Js => 2,
            k if k.is_text() => 3,
            _ => 4,
        };
        files.sort_by(|a, b| {
            (rank(a), a.path.contains('/'), &a.path).cmp(&(rank(b), b.path.contains('/'), &b.path))
        });
        Ok(files)
    }

    pub fn read_text(&self, root: &Path, rel: &str) -> Result<FileText> {
        let rel = safe_rel(rel).ok_or_else(|| ProjectError::Invalid(format!("bad path {rel}")))?;
        let bytes = std::fs::read(root.join(&rel)).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => ProjectError::NotFound(rel.clone()),
            _ => e.into(),
        })?;
        if bytes.len() > MAX_TEXT_BYTES {
            return Err(ProjectError::Invalid(format!("{rel} is too large to edit")));
        }
        let hash = hash_bytes(&bytes);
        let text = String::from_utf8(bytes)
            .map_err(|_| ProjectError::Invalid(format!("{rel} is not a text file")))?;
        Ok(FileText {
            path: rel,
            text,
            hash,
        })
    }

    /// Write a text file. With `base_hash`, refuses if the file changed on disk
    /// since it was read (another app or the agent wrote it).
    pub fn write_text(
        &self,
        root: &Path,
        rel: &str,
        text: &str,
        base_hash: Option<&str>,
    ) -> Result<Written> {
        let rel = safe_rel(rel).ok_or_else(|| ProjectError::Invalid(format!("bad path {rel}")))?;
        if text.len() > MAX_TEXT_BYTES {
            return Err(ProjectError::Invalid(format!("{rel} is too large")));
        }
        let abs = root.join(&rel);
        if let Some(base) = base_hash {
            let current = std::fs::read(&abs).ok().map(|b| hash_bytes(&b));
            if current.as_deref() != Some(base) {
                return Err(ProjectError::Conflict(format!("{rel} changed on disk")));
            }
        }
        write_atomic(&abs, text.as_bytes())?;
        Ok(Written {
            path: abs,
            hash: Some(hash_bytes(text.as_bytes())),
        })
    }
}

// -------------------------------------------------------------------- helpers

/// Move a folder to the system Trash. On macOS this uses NSFileManager rather
/// than the crate's default (asking Finder over AppleScript), which needs an
/// Automation permission prompt and fails without it.
fn move_to_trash(path: &Path) -> Result<()> {
    #[allow(unused_mut)]
    let mut ctx = trash::TrashContext::default();
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        ctx.set_delete_method(DeleteMethod::NsFileManager);
    }
    ctx.delete(path)
        .map_err(|e| ProjectError::Io(std::io::Error::other(e.to_string())))
}

fn write_marker(root: &Path, id: &str) -> Result<()> {
    let json = serde_json::to_vec_pretty(&Marker {
        id: id.to_string(),
        kiln: 1,
    })?;
    write_atomic(&root.join(MARKER), &json)?;
    Ok(())
}

fn read_marker(root: &Path) -> Option<String> {
    let bytes = std::fs::read(root.join(MARKER)).ok()?;
    let m: Marker = serde_json::from_slice(&bytes).ok()?;
    (m.id.len() <= 64 && m.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        .then_some(m.id)
}

/// `index.html` if present, else the first top-level HTML file.
fn find_entry(root: &Path) -> Option<String> {
    if root.join("index.html").is_file() {
        return Some("index.html".into());
    }
    let mut html: Vec<String> = std::fs::read_dir(root)
        .ok()?
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| FileKind::of(n) == FileKind::Html && !n.starts_with('.'))
        .collect();
    html.sort();
    html.into_iter().next()
}

/// `My Landing Page!` → `my-landing-page`.
/// What a new project folder starts with.
struct Seed<'a> {
    name: Option<String>,
    brief: Option<String>,
    kind: ProjectKind,
    template_id: &'a str,
    /// Written after the template (design-system files, references).
    extra: Vec<(String, Vec<u8>)>,
    design_system_id: Option<String>,
    skill_id: Option<String>,
    ds_draft: Option<String>,
    label: String,
}

/// Most stylesheets copied from a reference folder.
const MAX_REFERENCE_FILES: usize = 20;
/// Most bytes copied from a reference folder.
const MAX_REFERENCE_BYTES: u64 = 1024 * 1024;

/// Stylesheets from a codebase, as `reference/<path>` files for the agent.
fn reference_styles(dir: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    if !dir.is_dir() {
        return Err(ProjectError::NotFound(dir.display().to_string()));
    }
    let (walked, _) = walk(dir, MAX_FILES)?;
    let mut out = Vec::new();
    let mut total = 0;
    for w in walked {
        let ext = w.rel.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
        if !matches!(ext.as_deref(), Some("css" | "scss" | "less")) || w.rel.contains(".min.") {
            continue;
        }
        let size = w.meta.len();
        if out.len() >= MAX_REFERENCE_FILES || total + size > MAX_REFERENCE_BYTES {
            break;
        }
        total += size;
        out.push((format!("reference/{}", w.rel), std::fs::read(&w.abs)?));
    }
    if out.is_empty() {
        return Err(ProjectError::Invalid(
            "No stylesheets found in that folder.".into(),
        ));
    }
    Ok(out)
}

pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() >= 48 {
            break;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "project".into()
    } else {
        out
    }
}

/// `parent/slug`, or `slug-2`, `slug-3`… if taken.
fn unique_dir(parent: &Path, slug: &str) -> PathBuf {
    let first = parent.join(slug);
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| parent.join(format!("{slug}-{n}")))
        .find(|p| !p.exists())
        .expect("unbounded")
}

/// A short project name from a brief: its first clause, at most six words.
pub fn title_from_brief(brief: &str) -> Option<String> {
    let first = brief
        .split(['.', '!', '?', '\n', ':', ';', '—'])
        .map(str::trim)
        .find(|s| !s.is_empty())?;
    let first = first.split(',').next().unwrap_or(first);
    let mut words: Vec<&str> = first.split_whitespace().collect();
    let is_article = |w: &str| matches!(w.to_ascii_lowercase().as_str(), "a" | "an" | "the");
    if words.len() > 1 && is_article(words[0]) {
        words.remove(0);
    }
    // "landing page for a coffee roaster" → "coffee roaster": the type is
    // already on the project, the subject makes the better name.
    const GENERIC: &[&str] = &[
        "landing",
        "page",
        "website",
        "site",
        "web",
        "dashboard",
        "slide",
        "slides",
        "deck",
        "mobile",
        "app",
        "prototype",
        "presentation",
        "simple",
        "new",
        "one-page",
    ];
    if let Some(i) = words.iter().position(|w| w.eq_ignore_ascii_case("for"))
        && i > 0
        && words[..i]
            .iter()
            .all(|w| GENERIC.contains(&w.to_ascii_lowercase().as_str()))
    {
        let mut rest: Vec<&str> = words[i + 1..].to_vec();
        if rest.len() > 1 && is_article(rest[0]) {
            rest.remove(0);
        }
        if !rest.is_empty() {
            words = rest;
        }
    }
    words.truncate(6);
    let mut title = words.join(" ");
    if let Some(c) = title.chars().next() {
        title = c.to_uppercase().chain(title.chars().skip(1)).collect();
    }
    let title = clip(&title, 60);
    (!title.is_empty()).then_some(title)
}

fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars()
            .take(max)
            .collect::<String>()
            .trim_end()
            .to_string()
    }
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Env {
        _dir: tempfile::TempDir,
        ws: Workspace,
        db: Mutex<Store>,
        projects: PathBuf,
    }

    fn env() -> Env {
        let dir = tempfile::tempdir().unwrap();
        let projects = dir.path().join("Kiln Projects");
        let ws = Workspace::new(
            dir.path().join("blobs"),
            &projects,
            dir.path().join("library"),
        )
        .unwrap();
        Env {
            ws,
            db: Mutex::new(Store::open_in_memory().unwrap()),
            projects,
            _dir: dir,
        }
    }

    fn read(root: &str, rel: &str) -> String {
        std::fs::read_to_string(Path::new(root).join(rel)).unwrap()
    }

    #[test]
    fn titles_from_briefs() {
        assert_eq!(
            title_from_brief("A pricing page for a bike-repair subscription. Three tiers, FAQ.")
                .as_deref(),
            Some("Pricing page for a bike-repair subscription")
        );
        assert_eq!(
            title_from_brief("support team dashboard: open tickets, trends").as_deref(),
            Some("Support team dashboard")
        );
        assert_eq!(
            title_from_brief(
                "A landing page for a small coffee roaster, with a subscription offer."
            )
            .as_deref(),
            Some("Small coffee roaster")
        );
        assert_eq!(
            title_from_brief("Mobile app for plant care").as_deref(),
            Some("Plant care")
        );
        assert_eq!(title_from_brief("   "), None);
        assert_eq!(
            slugify("Fieldnote — Landing page!"),
            "fieldnote-landing-page"
        );
        assert_eq!(slugify("???"), "project");
    }

    #[test]
    fn create_from_a_library_template_and_skill() {
        let e = env();
        let p =
            e.ws.create(
                &e.db,
                NewProject {
                    name: Some("Plans".into()),
                    kind: ProjectKind::Prototype,
                    template_id: Some("pricing".into()),
                    skill_id: Some("pricing-page".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        // The template decides the kind; TEMPLATE.md stays in the library.
        assert_eq!(p.kind, ProjectKind::Landing);
        assert_eq!(p.skill_id.as_deref(), Some("pricing-page"));
        assert!(
            read(&p.root, "index.html").contains("<title>Plans</title>")
                || read(&p.root, "index.html").contains("Plans")
        );
        assert!(!Path::new(&p.root).join("TEMPLATE.md").exists());
        assert!(Path::new(&p.root).join("tokens.css").exists());
        // Hidden skills and unknown templates are ignored.
        let q =
            e.ws.create(
                &e.db,
                NewProject {
                    name: Some("Other".into()),
                    kind: ProjectKind::Deck,
                    template_id: Some("design-system".into()),
                    skill_id: Some(DS_AUTHOR_SKILL.into()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!((q.kind, q.skill_id), (ProjectKind::Deck, None));
    }

    #[test]
    fn design_drafts_start_from_a_specimen_and_save_to_the_library() {
        let e = env();
        let p =
            e.ws.create_design_draft(
                &e.db,
                DesignDraft {
                    name: "Harbor Health".into(),
                    brief: "Calm teal.".into(),
                    base_id: Some("paper".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(p.ds_draft.as_deref(), Some("harbor-health"));
        assert_eq!(p.skill_id.as_deref(), Some(DS_AUTHOR_SKILL));
        assert_eq!(p.design_system_id, None);
        assert_eq!(
            p.brief.as_deref(),
            Some("Create the Harbor Health design system. Calm teal.")
        );
        // The base system's guide and tokens, and the specimen page.
        assert!(read(&p.root, "DESIGN.md").starts_with("# Paper"));
        assert!(read(&p.root, "tokens.css").contains("--color-accent:"));
        assert!(read(&p.root, "index.html").contains("tokens.css"));
        assert!(!Path::new(&p.root).join("manifest.json").exists());
        // Save: a new user system named by the guide's heading.
        std::fs::write(
            Path::new(&p.root).join("DESIGN.md"),
            "# Harbor Health\n\nCalm.\n",
        )
        .unwrap();
        let ds =
            e.ws.library()
                .save_design_system("harbor-health", Path::new(&p.root), "x")
                .unwrap();
        assert_eq!((ds.name.as_str(), ds.builtin), ("Harbor Health", false));
        // Revising it keeps its id; revising a bundled one makes a copy.
        let edit =
            e.ws.create_design_draft(
                &e.db,
                DesignDraft {
                    name: "Harbor Health".into(),
                    edit_id: Some("harbor-health".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(edit.ds_draft.as_deref(), Some("harbor-health"));
        assert_eq!(
            edit.brief.as_deref(),
            Some("Revise the Harbor Health design system.")
        );
        let copy =
            e.ws.create_design_draft(
                &e.db,
                DesignDraft {
                    name: "Mono copy".into(),
                    edit_id: Some("mono".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(copy.ds_draft.as_deref(), Some("mono-copy"));
        // A reference folder without stylesheets is refused.
        let empty = tempfile::tempdir().unwrap();
        assert!(
            e.ws.create_design_draft(
                &e.db,
                DesignDraft {
                    name: "X".into(),
                    reference_dir: Some(empty.path().to_string_lossy().into()),
                    ..Default::default()
                }
            )
            .is_err()
        );
    }

    #[test]
    fn create_writes_template_tokens_marker_and_first_revision() {
        let e = env();
        let p =
            e.ws.create(
                &e.db,
                NewProject {
                    kind: ProjectKind::Landing,
                    design_system_id: Some("mono".into()),
                    brief: Some("A launch page for <Fieldnote>, a notes app.".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(p.name, "Launch page for <Fieldnote>");
        assert_eq!(p.design_system_id.as_deref(), Some("mono"));
        assert!(p.root.ends_with("Kiln Projects/launch-page-for-fieldnote"));
        let html = read(&p.root, "index.html");
        assert!(html.contains("<title>Launch page for &lt;Fieldnote&gt;</title>"));
        assert!(!html.contains("{{title}}"));
        assert!(read(&p.root, "tokens.css").contains("--color-accent: #22d3ee"));
        assert!(read(&p.root, ".kiln/project.json").contains(&p.id));

        let h = e.ws.history(&e.db, &p.id).unwrap();
        let head = h.head.unwrap();
        assert_eq!(head.seq, 1);
        assert_eq!(head.source, RevisionSource::Create);
        assert_eq!(head.files_added, 3);
        assert!(!h.can_undo && !h.can_redo);
        // Nothing changed: no new revision.
        assert!(
            e.ws.snapshot(&e.db, &p.id, RevisionSource::Code, "x")
                .unwrap()
                .is_none()
        );

        // A second project with the same name gets its own folder.
        let p2 =
            e.ws.create(
                &e.db,
                NewProject {
                    name: Some(p.name.clone()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(p2.root.ends_with("launch-page-for-fieldnote-2"));
        assert_eq!(p2.design_system_id.as_deref(), Some(DEFAULT_DESIGN_SYSTEM));
    }

    #[test]
    fn checkpoints_diffs_and_restoring_a_revision() {
        let e = env();
        let p = e.ws.create(&e.db, NewProject::default()).unwrap();
        let root = PathBuf::from(&p.root);
        let r1 = e.ws.history(&e.db, &p.id).unwrap().head.unwrap();
        let original = read(&p.root, "styles.css");

        e.ws.write_text(&root, "styles.css", "body { color: red }\n", None)
            .unwrap();
        let r2 =
            e.ws.snapshot(&e.db, &p.id, RevisionSource::Code, "Edited styles.css")
                .unwrap()
                .unwrap();

        // Files at a revision, and the diff between two.
        assert_eq!(
            e.ws.revision_file(&e.db, &p.id, &r1.id, "styles.css")
                .unwrap(),
            original.as_bytes()
        );
        assert!(
            e.ws.revision_file(&e.db, &p.id, &r1.id, "nope.css")
                .is_err()
        );
        let d =
            e.ws.diff_revisions(&e.db, &p.id, Some(&r1.id), &r2.id)
                .unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].path, "styles.css");
        assert_eq!(d[0].added, 1);
        assert!(
            e.ws.revision_contents(&e.db, &p.id, &r2.id)
                .unwrap()
                .contains_key("index.html")
        );

        // Naming the current version records unsaved changes first.
        e.ws.write_text(&root, "index.html", "<h1>draft</h1>", None)
            .unwrap();
        let cp =
            e.ws.checkpoint(&e.db, &p.id, None, " Client review ", Some("Sent Monday"))
                .unwrap();
        assert_ne!(cp.id, r2.id);
        assert_eq!(cp.checkpoint.as_deref(), Some("Client review"));
        assert_eq!(cp.note.as_deref(), Some("Sent Monday"));

        // Restoring r1 adds a revision on top and keeps the current version named.
        let m = e.ws.restore_revision(&e.db, &p.id, &r1.id, true).unwrap();
        assert_eq!(read(&p.root, "styles.css"), original);
        let head = m.history.head.unwrap();
        assert_eq!(head.source, RevisionSource::Restore);
        assert_eq!(head.parent_id.as_deref(), Some(cp.id.as_str()));
        assert_eq!(head.label, format!("Restored revision {}", r1.seq));
        // It was already a checkpoint, so its name stays.
        let cp_now = lock(&e.db).revision(&cp.id).unwrap();
        assert_eq!(cp_now.checkpoint.as_deref(), Some("Client review"));

        // Restoring again names the current version first.
        e.ws.restore_revision(&e.db, &p.id, &r2.id, true).unwrap();
        let named = lock(&e.db).revision(&head.id).unwrap();
        assert_eq!(
            named.checkpoint,
            Some(format!("Before restoring r{}", r2.seq))
        );

        // An empty name clears a checkpoint; other projects' revisions are refused.
        let cleared =
            e.ws.checkpoint(&e.db, &p.id, Some(&cp.id), "", None)
                .unwrap();
        assert!(cleared.checkpoint.is_none() && cleared.note.is_none());
        let q = e.ws.create(&e.db, NewProject::default()).unwrap();
        assert!(e.ws.restore_revision(&e.db, &q.id, &r1.id, false).is_err());
        assert!(e.ws.diff_revisions(&e.db, &q.id, None, &r1.id).is_err());
    }

    #[test]
    fn undo_redo_and_branching() {
        let e = env();
        let p = e.ws.create(&e.db, NewProject::default()).unwrap();
        let root = PathBuf::from(&p.root);
        let original = read(&p.root, "styles.css");

        // Edit 1: change styles.css and add a file.
        e.ws.write_text(&root, "styles.css", "body { color: red }", None)
            .unwrap();
        e.ws.write_text(&root, "assets/notes.txt", "hello", None)
            .unwrap();
        let r2 =
            e.ws.snapshot(&e.db, &p.id, RevisionSource::Code, "Edited styles.css")
                .unwrap()
                .unwrap();
        assert_eq!((r2.files_changed, r2.files_added), (1, 1));

        // Undo restores the old CSS and removes the added file and its folder.
        let m = e.ws.undo(&e.db, &p.id).unwrap();
        assert_eq!(read(&p.root, "styles.css"), original);
        assert!(!root.join("assets").exists());
        assert!(m.changed.contains(&"styles.css".to_string()));
        assert!(m.written.iter().any(|w| w.hash.is_none()));
        assert!(m.history.can_redo);
        assert_eq!(m.history.redo_label.as_deref(), Some("Edited styles.css"));
        assert!(!m.history.can_undo);

        // Redo brings it back.
        let m = e.ws.redo(&e.db, &p.id).unwrap();
        assert_eq!(read(&p.root, "styles.css"), "body { color: red }");
        assert_eq!(read(&p.root, "assets/notes.txt"), "hello");
        assert_eq!(m.history.head.as_ref().unwrap().id, r2.id);
        assert!(!m.history.can_redo);

        // Undo, then a new edit: a branch. Redo now has nothing to redo.
        e.ws.undo(&e.db, &p.id).unwrap();
        e.ws.write_text(&root, "index.html", "<h1>v3</h1>", None)
            .unwrap();
        let r3 =
            e.ws.snapshot(&e.db, &p.id, RevisionSource::Manual, "Edited text")
                .unwrap()
                .unwrap();
        assert_eq!(r3.parent_id, r2.parent_id);
        assert!(!e.ws.history(&e.db, &p.id).unwrap().can_redo);

        // Unrecorded edits are recorded before an undo, so redo can bring them back.
        e.ws.write_text(&root, "index.html", "<h1>unsaved</h1>", None)
            .unwrap();
        let m = e.ws.undo(&e.db, &p.id).unwrap();
        assert_eq!(read(&p.root, "index.html"), "<h1>v3</h1>");
        assert_eq!(m.history.redo_label.as_deref(), Some("Unsaved changes"));
        e.ws.redo(&e.db, &p.id).unwrap();
        assert_eq!(read(&p.root, "index.html"), "<h1>unsaved</h1>");
    }

    #[test]
    fn run_snapshot_and_restore() {
        let e = env();
        let p = e.ws.create(&e.db, NewProject::default()).unwrap();
        let root = PathBuf::from(&p.root);
        let base = e.ws.history(&e.db, &p.id).unwrap().head.unwrap();
        let original = read(&p.root, "index.html");

        e.ws.write_text(&root, "index.html", "<h1>agent</h1>", None)
            .unwrap();
        e.ws.write_text(&root, "about.html", "<h1>about</h1>", None)
            .unwrap();
        let run =
            e.ws.snapshot_run(&e.db, &p.id, "Built the page", "run1")
                .unwrap()
                .unwrap();
        assert_eq!(run.run_id.as_deref(), Some("run1"));
        assert_eq!(run.source, RevisionSource::Agent);

        // A later manual edit, then restore the pre-run state: a new revision.
        e.ws.write_text(&root, "styles.css", "body{}", None)
            .unwrap();
        e.ws.snapshot(&e.db, &p.id, RevisionSource::Code, "Edited styles.css")
            .unwrap();
        // Only the run's files: the later styles.css edit stays.
        let m =
            e.ws.restore(&e.db, &p.id, &base.id, Some(&run.paths), "Undid run")
                .unwrap();
        assert_eq!(read(&p.root, "index.html"), original);
        assert_eq!(read(&p.root, "styles.css"), "body{}");
        assert!(!root.join("about.html").exists());
        let head = m.history.head.unwrap();
        assert_eq!(head.source, RevisionSource::Restore);
        assert_eq!(head.label, "Undid run");
        assert_eq!(head.files_removed, 1);
        // The restore itself can be undone.
        e.ws.undo(&e.db, &p.id).unwrap();
        assert_eq!(read(&p.root, "about.html"), "<h1>about</h1>");
    }

    #[test]
    fn write_text_rejects_stale_base_and_bad_paths() {
        let e = env();
        let p = e.ws.create(&e.db, NewProject::default()).unwrap();
        let root = PathBuf::from(&p.root);
        let f = e.ws.read_text(&root, "styles.css").unwrap();
        let w =
            e.ws.write_text(&root, "styles.css", "a {}", Some(&f.hash))
                .unwrap();
        assert_eq!(w.hash.as_deref(), Some(hash_bytes(b"a {}").as_str()));
        assert!(matches!(
            e.ws.write_text(&root, "styles.css", "b {}", Some(&f.hash)),
            Err(ProjectError::Conflict(_))
        ));
        for bad in ["../x.css", ".kiln/project.json", "/tmp/x"] {
            assert!(matches!(
                e.ws.write_text(&root, bad, "x", None),
                Err(ProjectError::Invalid(_))
            ));
            assert!(e.ws.read_text(&root, bad).is_err());
        }
        let files = e.ws.list_files(&root).unwrap();
        let names: Vec<_> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(names, ["index.html", "styles.css", "tokens.css"]);
    }

    #[test]
    fn rename_duplicate_trash_and_relink() {
        let e = env();
        let p =
            e.ws.create(
                &e.db,
                NewProject {
                    name: Some("Alpha".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        let p = e.ws.rename(&e.db, &p.id, "Beta site").unwrap();
        assert!(p.root.ends_with("Kiln Projects/beta-site"));
        assert!(Path::new(&p.root).join("index.html").is_file());
        assert!(!e.projects.join("alpha").exists());

        let d = e.ws.duplicate(&e.db, &p.id).unwrap();
        assert_eq!(d.name, "Beta site copy");
        assert_ne!(d.id, p.id);
        assert!(read(&d.root, ".kiln/project.json").contains(&d.id));
        assert_eq!(read(&d.root, "styles.css"), read(&p.root, "styles.css"));
        let dh = e.ws.history(&e.db, &d.id).unwrap();
        assert_eq!(dh.revisions, 1);
        assert_eq!(dh.head.unwrap().label, "Duplicated from “Beta site”");

        // Importing the project's own folder returns the same project.
        assert_eq!(e.ws.import(&e.db, Path::new(&p.root)).unwrap().id, p.id);

        // Simulate the Trash (the real one isn't touched in tests): move the
        // folder away and mark it trashed, then import it from its new place.
        let moved = e.projects.parent().unwrap().join("restored-beta");
        std::fs::rename(&p.root, &moved).unwrap();
        lock(&e.db).set_project_trashed(&p.id, true).unwrap();
        assert_eq!(lock(&e.db).list_projects().unwrap().len(), 1);
        let back = e.ws.import(&e.db, &moved).unwrap();
        assert_eq!(back.id, p.id);
        assert!(back.trashed_at.is_none());
        assert_eq!(lock(&e.db).list_projects().unwrap().len(), 2);

        // A plain folder gets a new project and a marker.
        let plain = e.projects.parent().unwrap().join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        std::fs::write(plain.join("about.html"), "<p>hi</p>").unwrap();
        let imp = e.ws.import(&e.db, &plain).unwrap();
        assert_eq!(imp.entry, "about.html");
        assert_eq!(imp.name, "plain");
        assert!(plain.join(".kiln/project.json").is_file());
        let empty = e.projects.parent().unwrap().join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        assert!(matches!(
            e.ws.import(&e.db, &empty),
            Err(ProjectError::Invalid(_))
        ));
    }
}
