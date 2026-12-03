//! The project folder as the agent sees it.

use std::path::{Path, PathBuf};

use kiln_projects::{FileKind, is_ignored_name, safe_rel, write_atomic};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileInfo {
    pub path: String,
    pub size: u64,
}

/// File access for the agent. Paths are project-relative and already checked
/// by the tools (no `..`, no hidden names, no absolute paths).
pub trait ProjectFs: Send + Sync {
    fn list(&self) -> std::io::Result<Vec<FileInfo>>;
    /// `Ok(None)` when the file doesn't exist.
    fn read(&self, path: &str) -> std::io::Result<Option<String>>;
    fn write(&self, path: &str, text: &str) -> std::io::Result<()>;
}

/// A plain folder. The app wraps writes to record them as its own (so the
/// watcher ignores them) and to take the project's write lock.
type Writer = Box<dyn Fn(&Path, &str) -> std::io::Result<()> + Send + Sync>;

pub struct FolderFs {
    root: PathBuf,
    on_write: Writer,
}

const MAX_LIST: usize = 500;

impl FolderFs {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            on_write: Box::new(|abs, text| write_atomic(abs, text.as_bytes())),
        }
    }

    /// Use `write` (absolute path, text) instead of a plain atomic write.
    pub fn with_writer(
        root: impl Into<PathBuf>,
        write: impl Fn(&Path, &str) -> std::io::Result<()> + Send + Sync + 'static,
    ) -> Self {
        Self {
            root: root.into(),
            on_write: Box::new(write),
        }
    }

    fn abs(&self, rel: &str) -> std::io::Result<PathBuf> {
        safe_rel(rel).map(|r| self.root.join(r)).ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, format!("bad path {rel}"))
        })
    }
}

impl ProjectFs for FolderFs {
    fn list(&self) -> std::io::Result<Vec<FileInfo>> {
        let mut out = Vec::new();
        let mut stack = vec![self.root.clone()];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir)? {
                let e = e?;
                let name = e.file_name().to_string_lossy().to_string();
                if is_ignored_name(&name) {
                    continue;
                }
                let meta = e.metadata()?;
                if meta.is_dir() {
                    stack.push(e.path());
                } else if meta.is_file() {
                    let rel = e
                        .path()
                        .strip_prefix(&self.root)
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                        .unwrap_or(name);
                    out.push(FileInfo {
                        path: rel,
                        size: meta.len(),
                    });
                    if out.len() >= MAX_LIST {
                        break;
                    }
                }
            }
        }
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }

    fn read(&self, path: &str) -> std::io::Result<Option<String>> {
        match std::fs::read(self.abs(path)?) {
            Ok(b) => Ok(Some(String::from_utf8_lossy(&b).into_owned())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn write(&self, path: &str, text: &str) -> std::io::Result<()> {
        let abs = self.abs(path)?;
        if let Some(dir) = abs.parent() {
            std::fs::create_dir_all(dir)?;
        }
        (self.on_write)(&abs, text)
    }
}

/// Text files the agent may write.
pub fn writable(path: &str) -> bool {
    FileKind::of(path).is_text()
}
