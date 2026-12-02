//! Small filesystem helpers: atomic writes, safe relative paths, folder walking.

use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Write via a hidden temp file in the same folder, then rename over the target,
/// so readers (the preview, the watcher) never see a half-written file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no parent folder"))?;
    std::fs::create_dir_all(dir)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(
        ".{name}.kiln-tmp-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Hidden files and folders (`.kiln`, `.git`, `.DS_Store`, temp files) and
/// `node_modules` are never part of a project's tracked files.
pub fn is_ignored_name(name: &str) -> bool {
    name.starts_with('.') || name == "node_modules"
}

/// Validate a project-relative path from the UI or the agent and normalise it to
/// `a/b/c.css`. Rejects absolute paths, `..`, hidden components and empty names.
pub fn safe_rel(rel: &str) -> Option<String> {
    if rel.is_empty() || rel.len() > 512 || rel.contains('\0') || rel.contains('\\') {
        return None;
    }
    let mut parts = Vec::new();
    for c in Path::new(rel).components() {
        match c {
            Component::Normal(p) => {
                let p = p.to_str()?;
                if is_ignored_name(p) {
                    return None;
                }
                parts.push(p);
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// A file found under a project root.
pub struct Walked {
    pub abs: PathBuf,
    /// Relative, `/`-separated.
    pub rel: String,
    pub meta: std::fs::Metadata,
}

/// Every tracked file under `root` (no symlinks, no ignored names), sorted by path.
/// Stops after `limit` files.
pub fn walk(root: &Path, limit: usize) -> io::Result<(Vec<Walked>, bool)> {
    let mut out = Vec::new();
    let mut truncated = false;
    let mut stack = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = stack.pop() {
        let mut entries: Vec<_> = std::fs::read_dir(&dir)?.filter_map(|e| e.ok()).collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let Some(name) = e.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if is_ignored_name(&name) {
                continue;
            }
            let meta = std::fs::symlink_metadata(e.path())?;
            let rel = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            if meta.is_dir() {
                stack.push((e.path(), rel));
            } else if meta.is_file() {
                if out.len() >= limit {
                    truncated = true;
                    continue;
                }
                out.push(Walked {
                    abs: e.path(),
                    rel,
                    meta,
                });
            }
        }
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok((out, truncated))
}

/// Remove empty folders from `dir` up to (not including) `root`.
pub fn prune_empty_dirs(root: &Path, mut dir: &Path) {
    while dir != root && dir.starts_with(root) {
        if std::fs::remove_dir(dir).is_err() {
            break;
        }
        match dir.parent() {
            Some(p) => dir = p,
            None => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_rel_rejects_escapes_and_hidden() {
        assert_eq!(safe_rel("styles.css").as_deref(), Some("styles.css"));
        assert_eq!(
            safe_rel("./assets/img/a.png").as_deref(),
            Some("assets/img/a.png")
        );
        for bad in [
            "",
            "/etc/passwd",
            "../x",
            "a/../../x",
            ".kiln/project.json",
            "a/.git/config",
            "a\\b",
            "node_modules/x.js",
        ] {
            assert_eq!(safe_rel(bad), None, "{bad}");
        }
    }

    #[test]
    fn walk_skips_hidden_and_sorts() {
        let dir = tempfile::tempdir().unwrap();
        let r = dir.path();
        std::fs::create_dir_all(r.join("assets/img")).unwrap();
        std::fs::create_dir_all(r.join(".kiln")).unwrap();
        for f in [
            "index.html",
            "assets/img/a.png",
            ".kiln/project.json",
            ".DS_Store",
            "b.css",
        ] {
            std::fs::write(r.join(f), "x").unwrap();
        }
        let (files, truncated) = walk(r, 100).unwrap();
        let rels: Vec<_> = files.iter().map(|w| w.rel.as_str()).collect();
        assert_eq!(rels, ["assets/img/a.png", "b.css", "index.html"]);
        assert!(!truncated);
        let (files, truncated) = walk(r, 2).unwrap();
        assert_eq!(files.len(), 2);
        assert!(truncated);
    }

    #[test]
    fn atomic_write_leaves_no_temp_files() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sub/x.css");
        write_atomic(&p, b"a").unwrap();
        write_atomic(&p, b"b").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"b");
        assert_eq!(
            std::fs::read_dir(dir.path().join("sub")).unwrap().count(),
            1
        );
    }
}
