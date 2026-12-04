//! Preview URLs and safe path resolution.

use std::path::{Path, PathBuf};

use percent_encoding::percent_decode_str;

use crate::{BRIDGE_PATH, PreviewError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewRoute {
    /// `/__kiln/bridge.js`
    Bridge,
    /// `/p/<projectId>/<path>`; `rel` is percent-decoded and may be empty.
    /// `/p/<projectId>/~t/<path>` is the same page in timeline mode (Animate):
    /// the generated motion code is left out so the bridge drives the motion.
    ProjectFile {
        project_id: String,
        rel: String,
        timeline: bool,
    },
}

/// The path segment that switches a preview URL to timeline mode.
pub const TIMELINE_SEGMENT: &str = "~t";

/// Parse the path part of a preview URL (query and fragment already stripped).
pub fn parse_route(path: &str) -> Option<PreviewRoute> {
    if path == BRIDGE_PATH {
        return Some(PreviewRoute::Bridge);
    }
    let rest = path.strip_prefix("/p/")?;
    let (project_id, rel) = rest.split_once('/').unwrap_or((rest, ""));
    if project_id.is_empty()
        || !project_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    let (rel, timeline) = match rel.strip_prefix(TIMELINE_SEGMENT) {
        Some(r) if r.is_empty() || r.starts_with('/') => (r.trim_start_matches('/'), true),
        _ => (rel, false),
    };
    let rel = percent_decode_str(rel).decode_utf8().ok()?.into_owned();
    Some(PreviewRoute::ProjectFile {
        project_id: project_id.to_string(),
        rel,
        timeline,
    })
}

/// Resolve a project-relative path to a file inside `root`.
///
/// Rejects `..`, hidden segments (`.git`, `.env`, `.kiln`, ...), backslashes and
/// anything that escapes the root through a symlink. A directory resolves to its
/// `index.html`. Returns the absolute path and the normalised relative path.
pub fn resolve_file(root: &Path, rel: &str) -> Result<(PathBuf, String), PreviewError> {
    let mut parts = Vec::new();
    for seg in rel.split('/') {
        match seg {
            "" | "." => continue,
            s if s.starts_with('.') || s.contains('\\') || s.contains('\0') || s.contains(':') => {
                return Err(PreviewError::Forbidden);
            }
            s => parts.push(s),
        }
    }
    let root = root.canonicalize().map_err(|_| PreviewError::NotFound)?;
    let mut path = root.clone();
    for p in &parts {
        path.push(p);
    }
    let mut path = path.canonicalize().map_err(|_| PreviewError::NotFound)?;
    if !path.starts_with(&root) {
        return Err(PreviewError::Forbidden);
    }
    if path.is_dir() {
        path = path.join("index.html");
        if !path.is_file() {
            return Err(PreviewError::NotFound);
        }
        parts.push("index.html");
    }
    Ok((path, parts.join("/")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_routes() {
        assert_eq!(parse_route("/__kiln/bridge.js"), Some(PreviewRoute::Bridge));
        assert_eq!(
            parse_route("/p/abc123/assets/My%20Logo.svg"),
            Some(PreviewRoute::ProjectFile {
                project_id: "abc123".into(),
                rel: "assets/My Logo.svg".into(),
                timeline: false
            })
        );
        assert_eq!(
            parse_route("/p/abc123"),
            Some(PreviewRoute::ProjectFile {
                project_id: "abc123".into(),
                rel: String::new(),
                timeline: false
            })
        );
        assert_eq!(
            parse_route("/p/abc123/~t/sub/index.html"),
            Some(PreviewRoute::ProjectFile {
                project_id: "abc123".into(),
                rel: "sub/index.html".into(),
                timeline: true
            })
        );
        assert_eq!(
            parse_route("/p/abc123/~top.html"),
            Some(PreviewRoute::ProjectFile {
                project_id: "abc123".into(),
                rel: "~top.html".into(),
                timeline: false
            })
        );
        assert_eq!(parse_route("/p/../etc"), None);
        assert_eq!(parse_route("/other"), None);
    }

    #[test]
    fn resolves_safely() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("site");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::create_dir_all(root.join(".kiln")).unwrap();
        std::fs::write(root.join("index.html"), "x").unwrap();
        std::fs::write(root.join("sub/a.css"), "x").unwrap();
        std::fs::write(root.join(".kiln/project.json"), "{}").unwrap();
        std::fs::write(dir.path().join("secret.txt"), "x").unwrap();

        assert_eq!(resolve_file(&root, "").unwrap().1, "index.html");
        assert_eq!(resolve_file(&root, "sub/./a.css").unwrap().1, "sub/a.css");
        assert!(matches!(
            resolve_file(&root, "../secret.txt"),
            Err(PreviewError::Forbidden)
        ));
        assert!(matches!(
            resolve_file(&root, ".kiln/project.json"),
            Err(PreviewError::Forbidden)
        ));
        assert!(matches!(
            resolve_file(&root, "sub/../../secret.txt"),
            Err(PreviewError::Forbidden)
        ));
        assert!(matches!(
            resolve_file(&root, "nope.html"),
            Err(PreviewError::NotFound)
        ));

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.path().join("secret.txt"), root.join("link.txt"))
                .unwrap();
            assert!(matches!(
                resolve_file(&root, "link.txt"),
                Err(PreviewError::Forbidden)
            ));
        }
    }
}
