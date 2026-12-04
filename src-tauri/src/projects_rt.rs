//! Live projects: folder watchers, own-write suppression and debounced snapshots.
//!
//! - Every open project's folder is watched. Changes made by other apps reach the
//!   UI as [`ProjectChanged`] (the preview and code view refresh) and are recorded
//!   as an "Edited outside Kiln" revision once the folder is quiet.
//! - Kiln's own writes (code view, inline edits, undo/redo) are noted with their
//!   content hash, so the watcher does not report them back as external edits.
//! - Code-view saves are coalesced: one revision per burst of typing.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use kiln_projects::{HistoryState, Written, hash_bytes, is_ignored_name};
use kiln_store::RevisionSource;
use notify_debouncer_mini::notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_mini::{DebounceEventResult, DebouncedEventBatch, Debouncer, new_debouncer};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use crate::state::AppState;

/// Files in an open project changed outside Kiln.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct ProjectChanged {
    pub project_id: String,
    /// Relative paths; empty means "anything may have changed".
    pub paths: Vec<String>,
}

/// A project's undo/redo state changed in the background (a revision was recorded).
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct ProjectHistoryChanged {
    pub project_id: String,
    pub history: HistoryState,
}

/// How long Kiln remembers its own writes.
const OWN_WRITE_TTL: Duration = Duration::from_secs(10);
/// Quiet time before a burst of code-view saves becomes one revision.
pub const CODE_SNAPSHOT_DELAY: Duration = Duration::from_millis(1200);
/// Quiet time before outside edits become one revision.
const EXTERNAL_SNAPSHOT_DELAY: Duration = Duration::from_millis(1000);

struct Pending {
    due: Instant,
    source: RevisionSource,
    labels: Vec<String>,
}

#[derive(Default)]
struct Inner {
    watchers: HashMap<String, (PathBuf, Debouncer<RecommendedWatcher>)>,
    own: HashMap<PathBuf, (Option<String>, Instant)>,
    pending: HashMap<String, Pending>,
}

pub struct ProjectsRuntime {
    app: AppHandle,
    inner: Mutex<Inner>,
}

fn label_for(labels: &[String]) -> String {
    match labels {
        [] => "Edited files".into(),
        [one] => one.clone(),
        many if many.len() <= 3
            && many
                .iter()
                .all(|l| l.starts_with("Edited ") && l != "Edited outside Kiln") =>
        {
            let files: Vec<&str> = many.iter().map(|l| &l["Edited ".len()..]).collect();
            format!("Edited {}", files.join(", "))
        }
        many => format!("{} and {} more", many[0], many.len() - 1),
    }
}

impl ProjectsRuntime {
    pub fn new(app: AppHandle) -> Arc<Self> {
        let rt = Arc::new(Self {
            app,
            inner: Mutex::new(Inner::default()),
        });
        let weak = Arc::downgrade(&rt);
        std::thread::Builder::new()
            .name("kiln-snapshots".into())
            .spawn(move || {
                while let Some(rt) = weak.upgrade() {
                    rt.run_due();
                    drop(rt);
                    std::thread::sleep(Duration::from_millis(100));
                }
            })
            .expect("spawn snapshot thread");
        rt
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn state(&self) -> tauri::State<'_, AppState> {
        self.app.state::<AppState>()
    }

    // -------------------------------------------------------------- motion

    /// Run `f` on the project folder with writes taken under the project lock
    /// and noted as Kiln's own (so the watcher doesn't report them).
    fn with_motion_fs<T>(
        &self,
        id: &str,
        root: &Path,
        f: impl FnOnce(&kiln_agent::FolderFs) -> T,
    ) -> T {
        let lock = self.state().workspace.project_lock(id);
        let written: Arc<Mutex<Vec<Written>>> = Arc::default();
        let sink = written.clone();
        let fs = kiln_agent::FolderFs::with_writer(root.to_path_buf(), move |abs, text| {
            let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
            kiln_projects::write_atomic(abs, text.as_bytes())?;
            sink.lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(Written {
                    path: abs.to_path_buf(),
                    hash: Some(hash_bytes(text.as_bytes())),
                });
            Ok(())
        });
        let out = f(&fs);
        self.note_written(&written.lock().unwrap_or_else(|p| p.into_inner()));
        out
    }

    /// Write an edited spec from the Animate timeline: motion.json, the
    /// regenerated motion.css/motion.js and links from the pages.
    pub fn apply_motion(
        &self,
        id: &str,
        root: &Path,
        spec: &kiln_motion::MotionSpec,
        regenerate: &[String],
    ) -> std::io::Result<kiln_agent::motion::Applied> {
        self.with_motion_fs(id, root, |fs| {
            kiln_agent::motion::apply(fs, spec, regenerate)
        })
    }

    /// motion.json changed (saved in the code view or edited outside Kiln):
    /// regenerate motion.css and motion.js and link them from the pages.
    /// Returns the files that changed and a note for the user (errors in the
    /// spec, or what was regenerated).
    pub fn recompile_motion(&self, id: &str, root: &Path) -> (Vec<String>, Option<String>) {
        let result = self.with_motion_fs(id, root, |fs| kiln_agent::motion::recompile(fs));
        match result {
            Ok(Ok(applied)) => {
                let paths: Vec<String> = applied.changed.into_iter().map(|c| c.path).collect();
                let note = if !applied.custom.is_empty() {
                    Some(format!(
                        "Kept hand-edited code for {}",
                        applied.custom.join(", ")
                    ))
                } else if paths.is_empty() {
                    None
                } else {
                    Some("Regenerated motion.css and motion.js".to_string())
                };
                (paths, note)
            }
            Ok(Err(errors)) => (
                vec![],
                Some(format!(
                    "motion.json isn't valid, so the animations weren't regenerated: {}",
                    errors.first().cloned().unwrap_or_default()
                )),
            ),
            Err(e) => (
                vec![],
                Some(format!("Couldn't regenerate the animations: {e}")),
            ),
        }
    }

    // ----------------------------------------------------------- watching

    /// Start watching a project folder (replacing any previous watcher for it).
    pub fn watch(self: &Arc<Self>, id: &str, root: &Path) {
        let rt = Arc::downgrade(self);
        let (pid, proot) = (id.to_string(), root.to_path_buf());
        let debouncer = new_debouncer(
            Duration::from_millis(60),
            move |res: DebounceEventResult| {
                let Some(rt) = rt.upgrade() else { return };
                match res {
                    Ok(DebouncedEventBatch::Events(events)) => {
                        let paths: Vec<PathBuf> = events.into_iter().map(|e| e.path).collect();
                        rt.on_fs_events(&pid, &proot, paths);
                    }
                    Ok(_) => rt.on_rescan(&pid),
                    Err(e) => tracing::warn!(error = %e, "folder watcher error"),
                }
            },
        );
        let mut debouncer = match debouncer {
            Ok(d) => d,
            Err(e) => {
                tracing::warn!(error = %e, "can't watch project folder");
                return;
            }
        };
        if let Err(e) = debouncer.watcher().watch(root, RecursiveMode::Recursive) {
            tracing::warn!(error = %e, root = %root.display(), "can't watch project folder");
            return;
        }
        tracing::debug!(%id, root = %root.display(), "watching project");
        self.inner()
            .watchers
            .insert(id.to_string(), (root.to_path_buf(), debouncer));
    }

    pub fn unwatch(&self, id: &str) {
        self.inner().watchers.remove(id);
    }

    pub fn watched_root(&self, id: &str) -> Option<PathBuf> {
        self.inner().watchers.get(id).map(|(r, _)| r.clone())
    }

    /// Remember files Kiln wrote, so their watcher events are ignored.
    pub fn note_written(&self, written: &[Written]) {
        let mut inner = self.inner();
        let now = Instant::now();
        inner
            .own
            .retain(|_, (_, at)| now.duration_since(*at) < OWN_WRITE_TTL);
        for w in written {
            inner.own.insert(w.path.clone(), (w.hash.clone(), now));
        }
    }

    fn is_own_write(&self, path: &Path) -> bool {
        let Some((hash, at)) = self.inner().own.get(path).cloned() else {
            return false;
        };
        if at.elapsed() > OWN_WRITE_TTL {
            return false;
        }
        let current = std::fs::read(path).ok().map(|b| hash_bytes(&b));
        current == hash
    }

    /// The watcher lost track (e.g. too many events): refresh everything and
    /// record whatever changed.
    fn on_rescan(&self, id: &str) {
        tracing::info!(%id, "folder watcher asked for a rescan");
        let _ = ProjectChanged {
            project_id: id.to_string(),
            paths: vec![],
        }
        .emit(&self.app);
        self.schedule(
            id,
            RevisionSource::External,
            "Edited outside Kiln",
            EXTERNAL_SNAPSHOT_DELAY,
        );
    }

    fn on_fs_events(&self, id: &str, root: &Path, paths: Vec<PathBuf>) {
        let mut changed: Vec<String> = Vec::new();
        for path in paths {
            let Ok(rel) = path.strip_prefix(root) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if rel_str.is_empty()
                || rel
                    .components()
                    .any(|c| is_ignored_name(&c.as_os_str().to_string_lossy()))
                || path.is_dir()
                || self.is_own_write(&path)
            {
                continue;
            }
            if !changed.contains(&rel_str) {
                changed.push(rel_str);
            }
        }
        if changed.is_empty() {
            return;
        }
        if changed.iter().any(|p| p == kiln_motion::SPEC_FILE) {
            let (also, note) = self.recompile_motion(id, root);
            if let Some(n) = note {
                tracing::info!(%id, "{n}");
            }
            for p in also {
                if !changed.contains(&p) {
                    changed.push(p);
                }
            }
        }
        tracing::info!(%id, paths = ?changed, "files changed outside Kiln");
        let _ = ProjectChanged {
            project_id: id.to_string(),
            paths: changed,
        }
        .emit(&self.app);
        self.schedule(
            id,
            RevisionSource::External,
            "Edited outside Kiln",
            EXTERNAL_SNAPSHOT_DELAY,
        );
    }

    // ----------------------------------------------------------- snapshots

    /// Record a revision after `delay` of quiet; later calls push it back and add labels.
    pub fn schedule(&self, id: &str, source: RevisionSource, label: &str, delay: Duration) {
        let mut inner = self.inner();
        let p = inner.pending.entry(id.to_string()).or_insert(Pending {
            due: Instant::now(),
            source,
            labels: Vec::new(),
        });
        p.due = Instant::now() + delay;
        p.source = source;
        if !p.labels.iter().any(|l| l == label) {
            p.labels.push(label.to_string());
        }
    }

    /// Record any pending revision now (before undo, export, closing…).
    pub fn flush(&self, id: &str) {
        let pending = self.inner().pending.remove(id);
        if let Some(p) = pending {
            self.snapshot_now(id, p.source, &label_for(&p.labels));
        }
    }

    /// Record a revision if anything changed, and tell the UI.
    pub fn snapshot_now(
        &self,
        id: &str,
        source: RevisionSource,
        label: &str,
    ) -> Option<HistoryState> {
        let state = self.state();
        match state.workspace.snapshot(state.db(), id, source, label) {
            Ok(Some(_)) => {
                let history = state.workspace.history(state.db(), id).ok()?;
                let _ = ProjectHistoryChanged {
                    project_id: id.to_string(),
                    history: history.clone(),
                }
                .emit(&self.app);
                Some(history)
            }
            Ok(None) => None,
            Err(e) => {
                tracing::warn!(%id, error = %e, "snapshot failed");
                None
            }
        }
    }

    fn run_due(&self) {
        let now = Instant::now();
        let due: Vec<(String, Pending)> = {
            let mut inner = self.inner();
            let ids: Vec<String> = inner
                .pending
                .iter()
                .filter(|(_, p)| p.due <= now)
                .map(|(id, _)| id.clone())
                .collect();
            ids.into_iter()
                .filter_map(|id| inner.pending.remove(&id).map(|p| (id, p)))
                .collect()
        };
        for (id, p) in due {
            self.snapshot_now(&id, p.source, &label_for(&p.labels));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::label_for;

    #[test]
    fn labels_combine() {
        let l = |v: &[&str]| label_for(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(l(&["Edited styles.css"]), "Edited styles.css");
        assert_eq!(
            l(&["Edited styles.css", "Edited index.html"]),
            "Edited styles.css, index.html"
        );
        assert_eq!(
            l(&["Edited styles.css", "Edited outside Kiln"]),
            "Edited styles.css and 1 more"
        );
        assert_eq!(l(&["A", "B", "C"]), "A and 2 more");
    }
}
