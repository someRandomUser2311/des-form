//! Serves project files to the preview iframe: path safety, element-id injection,
//! the bridge script and a strict content security policy.
//!
//! Everything here is plain functions over a project root so that the Tauri
//! protocol handler and the HTTP dev server share one implementation.

mod comments;
mod csp;
mod diff;
mod edit;
mod inject;
mod manual;
mod mime;
mod paths;

use std::path::Path;

use serde::{Deserialize, Serialize};

pub use comments::{Located, anchor_elements, element_parents, locate_anchors};
pub use csp::content_security_policy;
pub use diff::{ElementDiff, ElementMark, MarkKind, changed_elements};
pub use edit::{
    ElementHtml, ElementInfo, FileMap, TextEditOutcome, edit_text, element_html, element_map,
    element_source,
};
pub use inject::{element_attr_value, inject_html, parse_element_attr};
pub use manual::{
    EditResult, ElementEdit, KeptEdit, StyleRule, StyleTarget, StyleTargets, edit_element,
    linked_stylesheets, short_name, style_targets,
};
pub use mime::content_type;
pub use paths::{PreviewRoute, normalize_rel, parse_route, resolve_file};

/// The bridge script injected into every previewed HTML page.
pub const BRIDGE_JS: &str = include_str!("../assets/bridge.js");
/// URL path the bridge is served from.
pub const BRIDGE_PATH: &str = "/__kiln/bridge.js";

/// Which remote assets the preview may load (Settings → Privacy & network).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum AssetMode {
    /// Only the project's own files.
    #[default]
    FullyLocal,
    /// Also `https:` images, fonts and stylesheets. Remote scripts stay blocked.
    AllowHttpsAssets,
}

#[derive(Debug, Clone)]
pub struct ServeOptions {
    /// Origin the preview is served from, e.g. `kiln-preview://localhost`.
    pub origin: String,
    pub asset_mode: AssetMode,
    /// Timeline mode (Animate): `motion.css` and `motion.js` are served empty,
    /// so only the bridge animates the page and the timeline can scrub it.
    pub timeline: bool,
}

/// Generated motion files left out in timeline mode.
pub const MOTION_CODE_FILES: [&str; 2] = ["motion.css", "motion.js"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

#[derive(Debug, thiserror::Error)]
pub enum PreviewError {
    #[error("not found")]
    NotFound,
    #[error("forbidden path")]
    Forbidden,
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Edit(#[from] kiln_sourcemap::PatchError),
}

impl PreviewError {
    pub fn status(&self) -> u16 {
        match self {
            PreviewError::NotFound => 404,
            PreviewError::Forbidden => 403,
            PreviewError::Io(_) => 500,
            PreviewError::Edit(_) => 409,
        }
    }
}

/// Serve the bridge script.
pub fn serve_bridge() -> Response {
    Response {
        status: 200,
        headers: vec![
            ("Content-Type", "text/javascript; charset=utf-8".into()),
            ("Cache-Control", "no-store".into()),
            ("Access-Control-Allow-Origin", "*".into()),
            ("X-Content-Type-Options", "nosniff".into()),
        ],
        body: BRIDGE_JS.as_bytes().to_vec(),
    }
}

/// Serve one file of a project. HTML gets element ids, the bridge and a CSP.
pub fn serve_file(root: &Path, rel: &str, opts: &ServeOptions) -> Result<Response, PreviewError> {
    let (path, rel) = resolve_file(root, rel)?;
    let bytes = if opts.timeline && MOTION_CODE_FILES.contains(&rel.as_str()) {
        Vec::new()
    } else {
        std::fs::read(&path)?
    };
    Ok(serve_bytes(&rel, bytes, opts))
}

/// Serve a file's contents (a project file, or one from a revision), with the
/// same headers, injection and CSP as `serve_file`. `rel` must be normalised.
pub fn serve_bytes(rel: &str, bytes: Vec<u8>, opts: &ServeOptions) -> Response {
    let rel = rel.to_string();
    let content_type = mime::content_type(&rel);
    let mut headers = vec![
        ("Content-Type", content_type.to_string()),
        ("Cache-Control", "no-store".to_string()),
        ("Access-Control-Allow-Origin", "*".to_string()),
        ("X-Content-Type-Options", "nosniff".to_string()),
        ("Referrer-Policy", "no-referrer".to_string()),
    ];
    let body = if mime::is_html(&rel) {
        headers.push((
            "Content-Security-Policy",
            content_security_policy(&opts.origin, opts.asset_mode),
        ));
        let src = String::from_utf8_lossy(&bytes);
        inject_html(&src, &rel).into_bytes()
    } else {
        bytes
    };
    Response {
        status: 200,
        headers,
        body,
    }
}

/// Turn an error into a small plain-text response.
pub fn error_response(err: &PreviewError) -> Response {
    Response {
        status: err.status(),
        headers: vec![
            ("Content-Type", "text/plain; charset=utf-8".into()),
            ("Cache-Control", "no-store".into()),
            ("Access-Control-Allow-Origin", "*".into()),
        ],
        body: err.to_string().into_bytes(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeline_mode_leaves_out_the_generated_motion_code() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("motion.css"), ".a{opacity:0}").unwrap();
        std::fs::write(dir.path().join("motion.js"), "kmReduce()").unwrap();
        std::fs::write(dir.path().join("styles.css"), ".b{}").unwrap();
        let mut opts = ServeOptions {
            origin: "http://x".into(),
            asset_mode: AssetMode::FullyLocal,
            timeline: false,
        };
        let body = |rel: &str, o: &ServeOptions| serve_file(dir.path(), rel, o).unwrap().body;
        assert_eq!(body("motion.css", &opts), b".a{opacity:0}");
        opts.timeline = true;
        assert!(body("motion.css", &opts).is_empty());
        assert!(body("motion.js", &opts).is_empty());
        assert_eq!(body("styles.css", &opts), b".b{}");
        let res = serve_file(dir.path(), "motion.js", &opts).unwrap();
        assert!(
            res.headers
                .iter()
                .any(|(k, v)| *k == "Content-Type" && v.contains("javascript"))
        );
    }
}
