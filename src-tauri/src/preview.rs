//! The `kiln-preview` URI scheme: serves project files to the sandboxed preview iframe.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::RwLock;

use kiln_preview::{
    AssetMode, PreviewRoute, ServeOptions, error_response, parse_route, serve_bridge, serve_file,
};
use tauri::http::{Request, Response};

pub const SCHEME: &str = "kiln-preview";

/// Origin the preview is served from on this platform.
pub fn origin() -> String {
    if cfg!(any(target_os = "windows", target_os = "android")) {
        format!("http://{SCHEME}.localhost")
    } else {
        format!("{SCHEME}://localhost")
    }
}

/// Project folders the preview serves, keyed by project id: registered when the
/// Studio opens a project (or by the debug open-folder command), with a fallback
/// lookup in the projects database.
#[derive(Default)]
pub struct PreviewState {
    projects: RwLock<HashMap<String, PathBuf>>,
    asset_mode: RwLock<AssetMode>,
}

impl PreviewState {
    pub fn register(&self, id: String, root: PathBuf) {
        self.projects
            .write()
            .expect("preview state poisoned")
            .insert(id, root);
    }

    pub fn root(&self, id: &str) -> Option<PathBuf> {
        self.projects
            .read()
            .expect("preview state poisoned")
            .get(id)
            .cloned()
    }

    pub fn asset_mode(&self) -> AssetMode {
        *self.asset_mode.read().expect("preview state poisoned")
    }

    pub fn set_asset_mode(&self, mode: AssetMode) {
        *self.asset_mode.write().expect("preview state poisoned") = mode;
    }
}

/// Handle one request to the scheme. Runs off the main thread. `lookup` finds
/// project folders not registered yet; `revision_file(project, revision, rel)`
/// reads a file as it was at a revision (History).
pub fn handle(
    state: &PreviewState,
    request: &Request<Vec<u8>>,
    lookup: impl Fn(&str) -> Option<PathBuf>,
    revision_file: impl Fn(&str, &str, &str) -> Option<Vec<u8>>,
) -> Response<Vec<u8>> {
    let path = request.uri().path();
    let result = match parse_route(path) {
        Some(PreviewRoute::Bridge) => Ok(serve_bridge()),
        Some(PreviewRoute::ProjectFile {
            project_id,
            rel,
            timeline,
        }) => {
            match state.root(&project_id).or_else(|| {
                let root = lookup(&project_id)?;
                state.register(project_id.clone(), root.clone());
                Some(root)
            }) {
                Some(root) => serve_file(
                    &root,
                    &rel,
                    &ServeOptions {
                        origin: origin(),
                        asset_mode: state.asset_mode(),
                        timeline,
                    },
                ),
                None => Err(kiln_preview::PreviewError::NotFound),
            }
        }
        Some(PreviewRoute::Revision {
            project_id,
            revision_id,
            rel,
        }) => kiln_preview::normalize_rel(&rel).and_then(|rel| {
            let bytes = revision_file(&project_id, &revision_id, &rel)
                .ok_or(kiln_preview::PreviewError::NotFound)?;
            Ok(kiln_preview::serve_bytes(
                &rel,
                bytes,
                &ServeOptions {
                    origin: origin(),
                    asset_mode: state.asset_mode(),
                    timeline: false,
                },
            ))
        }),
        None => Err(kiln_preview::PreviewError::NotFound),
    };
    let res = result.unwrap_or_else(|err| {
        tracing::debug!(%path, %err, "preview request failed");
        error_response(&err)
    });
    let mut builder = Response::builder().status(res.status);
    for (name, value) in res.headers {
        builder = builder.header(name, value);
    }
    builder
        .body(res.body)
        .unwrap_or_else(|_| Response::new(Vec::new()))
}
