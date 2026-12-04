//! Dev-only HTTP server for the preview, so the canvas can run in a normal browser
//! (and Playwright) without the Tauri shell. Binds to 127.0.0.1 only.
//!
//! ```text
//! cargo run -p preview-devserver -- [--port 4310] [--https-assets] <folder>...
//! ```
//!
//! Serves the same responses as the app's `kiln-preview` scheme, plus a small JSON
//! API mirroring the preview commands under `/api/*` (allowed from the Vite dev
//! server origin only).

use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use axum::Json;
use axum::Router;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use kiln_preview::{AssetMode, PreviewRoute, ServeOptions};
use serde::Deserialize;
use serde_json::json;

const ALLOWED_ORIGINS: &[&str] = &["http://localhost:1420", "http://127.0.0.1:1420"];

/// A revision's files: path → bytes.
type RevisionFiles = BTreeMap<String, Vec<u8>>;

struct AppState {
    origin: String,
    asset_mode: RwLock<AssetMode>,
    projects: RwLock<HashMap<String, PathBuf>>,
    /// Revision files pushed by e2e tests (History): (project, revision) → path → contents.
    revisions: RwLock<HashMap<(String, String), RevisionFiles>>,
    /// Library folders for e2e tests, one per namespace (so parallel tests don't see each other's skills).
    libraries: RwLock<HashMap<String, PathBuf>>,
}

type Shared = Arc<AppState>;

#[tokio::main]
async fn main() {
    let mut port = 4310u16;
    let mut mode = AssetMode::FullyLocal;
    let mut folders = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--port" => {
                port = args
                    .next()
                    .and_then(|p| p.parse().ok())
                    .expect("--port <number>")
            }
            "--https-assets" => mode = AssetMode::AllowHttpsAssets,
            _ => folders.push(a),
        }
    }
    let state = Arc::new(AppState {
        origin: format!("http://127.0.0.1:{port}"),
        asset_mode: RwLock::new(mode),
        projects: RwLock::new(HashMap::new()),
        revisions: RwLock::new(HashMap::new()),
        libraries: RwLock::new(HashMap::new()),
    });
    for f in folders {
        let (id, root) = register(&state, &f).expect("folder not found");
        println!(
            "project {id} → {}  ({}/p/{id}/)",
            root.display(),
            state.origin
        );
    }

    let app = Router::new()
        .route("/api/open", post(api_open).options(preflight))
        .route("/api/projects", get(api_projects).options(preflight))
        .route("/api/elements", get(api_elements).options(preflight))
        .route("/api/element", get(api_element).options(preflight))
        .route("/api/edit-text", post(api_edit_text).options(preflight))
        .route("/api/file", get(api_file).options(preflight))
        .route(
            "/api/edit-element",
            post(api_edit_element).options(preflight),
        )
        .route(
            "/api/style-targets",
            get(api_style_targets).options(preflight),
        )
        .route("/api/anchor", post(api_anchor).options(preflight))
        .route("/api/locate", post(api_locate).options(preflight))
        .route("/api/motion", post(api_motion).options(preflight))
        .route(
            "/api/motion-state",
            get(api_motion_state).options(preflight),
        )
        .route(
            "/api/motion-write",
            post(api_motion_write).options(preflight),
        )
        .route("/api/export-html", post(api_export_html).options(preflight))
        .route("/api/asset-mode", post(api_asset_mode).options(preflight))
        .route("/api/revision", post(api_revision).options(preflight))
        .route(
            "/api/history-diff",
            post(api_history_diff).options(preflight),
        )
        .route(
            "/api/history-marks",
            post(api_history_marks).options(preflight),
        )
        .route("/api/library", post(api_library).options(preflight))
        .fallback(get(serve))
        .with_state(state);
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    println!("preview-devserver listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await.expect("bind");
    axum::serve(listener, app).await.expect("server");
}

fn register(state: &AppState, path: &str) -> Option<(String, PathBuf)> {
    let root = PathBuf::from(path)
        .canonicalize()
        .ok()
        .filter(|p| p.is_dir())?;
    let id = kiln_sourcemap::doc_hash(&root.to_string_lossy());
    state
        .projects
        .write()
        .unwrap()
        .insert(id.clone(), root.clone());
    Some((id, root))
}

fn root(state: &AppState, id: &str) -> Option<PathBuf> {
    state.projects.read().unwrap().get(id).cloned()
}

async fn serve(State(state): State<Shared>, uri: Uri) -> Response {
    let res = match kiln_preview::parse_route(uri.path()) {
        Some(PreviewRoute::Bridge) => Ok(kiln_preview::serve_bridge()),
        Some(PreviewRoute::ProjectFile {
            project_id,
            rel,
            timeline,
        }) => match root(&state, &project_id) {
            Some(root) => {
                let opts = ServeOptions {
                    origin: state.origin.clone(),
                    asset_mode: *state.asset_mode.read().unwrap(),
                    timeline,
                };
                kiln_preview::serve_file(&root, &rel, &opts)
            }
            None => Err(kiln_preview::PreviewError::NotFound),
        },
        Some(PreviewRoute::Revision {
            project_id,
            revision_id,
            rel,
        }) => kiln_preview::normalize_rel(&rel).and_then(|rel| {
            let bytes = state
                .revisions
                .read()
                .unwrap()
                .get(&(project_id, revision_id))
                .and_then(|files| files.get(&rel).cloned())
                .ok_or(kiln_preview::PreviewError::NotFound)?;
            let opts = ServeOptions {
                origin: state.origin.clone(),
                asset_mode: *state.asset_mode.read().unwrap(),
                timeline: false,
            };
            Ok(kiln_preview::serve_bytes(&rel, bytes, &opts))
        }),
        None => Err(kiln_preview::PreviewError::NotFound),
    }
    .unwrap_or_else(|e| kiln_preview::error_response(&e));
    let mut headers = HeaderMap::new();
    for (k, v) in res.headers {
        if let Ok(v) = HeaderValue::from_str(&v) {
            headers.insert(k, v);
        }
    }
    (
        StatusCode::from_u16(res.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
        headers,
        res.body,
    )
        .into_response()
}

/// CORS for the JSON API: only the Vite dev server may call it.
fn cors(req_headers: &HeaderMap, mut res: Response) -> Response {
    if let Some(origin) = req_headers.get("origin").and_then(|o| o.to_str().ok())
        && ALLOWED_ORIGINS.contains(&origin)
    {
        let h = res.headers_mut();
        h.insert(
            "access-control-allow-origin",
            HeaderValue::from_str(origin).unwrap(),
        );
        h.insert(
            "access-control-allow-headers",
            HeaderValue::from_static("content-type"),
        );
        h.insert(
            "access-control-allow-methods",
            HeaderValue::from_static("GET, POST"),
        );
        h.insert("vary", HeaderValue::from_static("origin"));
    }
    res
}

fn api_error(status: StatusCode, message: impl ToString) -> Response {
    (
        status,
        Json(json!({
            "kind": if status == StatusCode::CONFLICT { "conflict" } else { "invalid" },
            "message": message.to_string()
        })),
    )
        .into_response()
}

async fn preflight(headers: HeaderMap) -> Response {
    cors(&headers, StatusCode::NO_CONTENT.into_response())
}

#[derive(Deserialize)]
struct OpenReq {
    path: String,
}

async fn api_open(
    State(state): State<Shared>,
    headers: HeaderMap,
    Json(req): Json<OpenReq>,
) -> Response {
    let res = match register(&state, &req.path) {
        Some((id, root)) => {
            let entry = root
                .join("index.html")
                .is_file()
                .then(|| "index.html".to_string());
            let name = root
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            Json(json!({ "id": id, "name": name, "root": root, "entry": entry, "origin": state.origin })).into_response()
        }
        None => api_error(StatusCode::NOT_FOUND, "folder not found"),
    };
    cors(&headers, res)
}

async fn api_projects(State(state): State<Shared>, headers: HeaderMap) -> Response {
    let list: Vec<_> = state
        .projects
        .read()
        .unwrap()
        .iter()
        .map(|(id, root)| {
            let entry = root
                .join("index.html")
                .is_file()
                .then(|| "index.html".to_string());
            let name = root
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            json!({ "id": id, "name": name, "root": root, "entry": entry })
        })
        .collect();
    cors(&headers, Json(list).into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ElementsReq {
    project_id: String,
    file: String,
}

async fn api_elements(
    State(state): State<Shared>,
    headers: HeaderMap,
    Query(q): Query<ElementsReq>,
) -> Response {
    let res = match root(&state, &q.project_id) {
        Some(root) => match kiln_preview::element_map(&root, &q.file) {
            Ok(map) => Json(map).into_response(),
            Err(e) => api_error(StatusCode::from_u16(e.status()).unwrap(), e),
        },
        None => api_error(StatusCode::NOT_FOUND, "project not found"),
    };
    cors(&headers, res)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ElementReq {
    project_id: String,
    file: String,
    element_id: String,
}

async fn api_element(
    State(state): State<Shared>,
    headers: HeaderMap,
    Query(q): Query<ElementReq>,
) -> Response {
    let res = match root(&state, &q.project_id) {
        Some(root) => match kiln_preview::element_html(&root, &q.file, &q.element_id, 24_000) {
            Ok(e) => Json(e).into_response(),
            Err(e) => api_error(StatusCode::from_u16(e.status()).unwrap(), e),
        },
        None => api_error(StatusCode::NOT_FOUND, "project not found"),
    };
    cors(&headers, res)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EditReq {
    project_id: String,
    file: String,
    element_id: String,
    text: String,
    base_hash: String,
}

async fn api_edit_text(
    State(state): State<Shared>,
    headers: HeaderMap,
    Json(r): Json<EditReq>,
) -> Response {
    let res = match root(&state, &r.project_id) {
        Some(root) => {
            match kiln_preview::edit_text(&root, &r.file, &r.element_id, &r.text, &r.base_hash) {
                Ok(out) => {
                    println!(
                        "text edit {}#{} changed={} replaced={:?}",
                        r.file, r.element_id, out.changed, out.replaced
                    );
                    Json(out).into_response()
                }
                Err(e) => api_error(StatusCode::from_u16(e.status()).unwrap(), e),
            }
        }
        None => api_error(StatusCode::NOT_FOUND, "project not found"),
    };
    cors(&headers, res)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ElementEditReq {
    project_id: String,
    file: String,
    element_id: String,
    edit: kiln_preview::ElementEdit,
    base_hash: String,
}

async fn api_edit_element(
    State(state): State<Shared>,
    headers: HeaderMap,
    Json(r): Json<ElementEditReq>,
) -> Response {
    let res = match root(&state, &r.project_id) {
        Some(root) => {
            match kiln_preview::edit_element(&root, &r.file, &r.element_id, &r.edit, &r.base_hash) {
                Ok(out) => {
                    println!(
                        "element edit {}#{}: {} (changed={})",
                        r.file, r.element_id, out.label, out.changed
                    );
                    Json(out).into_response()
                }
                Err(e) => api_error(StatusCode::from_u16(e.status()).unwrap(), e),
            }
        }
        None => api_error(StatusCode::NOT_FOUND, "project not found"),
    };
    cors(&headers, res)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileReq {
    project_id: String,
    file: String,
}

/// A project file as it is on disk (for the code view in browser tests).
async fn api_file(
    State(state): State<Shared>,
    headers: HeaderMap,
    Query(q): Query<FileReq>,
) -> Response {
    let res = match root(&state, &q.project_id) {
        Some(root) => match kiln_preview::resolve_file(&root, &q.file)
            .and_then(|(p, rel)| Ok((std::fs::read_to_string(p)?, rel)))
        {
            Ok((text, path)) => {
                Json(json!({ "path": path, "hash": kiln_sourcemap::doc_hash(&text), "text": text }))
                    .into_response()
            }
            Err(e) => api_error(StatusCode::from_u16(e.status()).unwrap(), e),
        },
        None => api_error(StatusCode::NOT_FOUND, "project not found"),
    };
    cors(&headers, res)
}

async fn api_style_targets(
    State(state): State<Shared>,
    headers: HeaderMap,
    Query(q): Query<ElementReq>,
) -> Response {
    let res = match root(&state, &q.project_id) {
        Some(root) => match kiln_preview::style_targets(&root, &q.file, &q.element_id) {
            Ok(t) => Json(t).into_response(),
            Err(e) => api_error(StatusCode::from_u16(e.status()).unwrap(), e),
        },
        None => api_error(StatusCode::NOT_FOUND, "project not found"),
    };
    cors(&headers, res)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AnchorReq {
    project_id: String,
    file: String,
    element_ids: Vec<String>,
}

/// Anchors for elements (comments in browser tests; the app keeps them in its database).
async fn api_anchor(
    State(state): State<Shared>,
    headers: HeaderMap,
    Json(r): Json<AnchorReq>,
) -> Response {
    let res = match root(&state, &r.project_id) {
        Some(root) => match kiln_preview::anchor_elements(&root, &r.file, &r.element_ids) {
            Ok(list) => Json(
                list.into_iter()
                    .map(|(anchor, at)| json!({ "anchor": anchor, "at": at }))
                    .collect::<Vec<_>>(),
            )
            .into_response(),
            Err(e) => api_error(StatusCode::from_u16(e.status()).unwrap(), e),
        },
        None => api_error(StatusCode::NOT_FOUND, "project not found"),
    };
    cors(&headers, res)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MotionReq {
    project_id: String,
    spec: serde_json::Value,
}

/// Apply a motion.json spec the way the agent's write_motion does (motion.json,
/// motion.css, motion.js, page links).
async fn api_motion(
    State(state): State<Shared>,
    headers: HeaderMap,
    Json(r): Json<MotionReq>,
) -> Response {
    let res = match root(&state, &r.project_id) {
        Some(root) => {
            let fs = kiln_agent::FolderFs::new(root);
            let out = kiln_agent::motion::write(&fs, json!({ "spec": r.spec }));
            Json(json!({ "ok": out.ok, "result": out.result, "summary": out.summary, "also": out.also }))
                .into_response()
        }
        None => api_error(StatusCode::NOT_FOUND, "project not found"),
    };
    cors(&headers, res)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProjectQuery {
    project_id: String,
}

/// What the app's motion_state command returns.
async fn api_motion_state(
    State(state): State<Shared>,
    headers: HeaderMap,
    Query(q): Query<ProjectQuery>,
) -> Response {
    let res = match root(&state, &q.project_id) {
        Some(root) => {
            Json(kiln_agent::motion::state(&kiln_agent::FolderFs::new(root))).into_response()
        }
        None => api_error(StatusCode::NOT_FOUND, "project not found"),
    };
    cors(&headers, res)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MotionWriteReq {
    project_id: String,
    spec: serde_json::Value,
    #[serde(default)]
    regenerate: Vec<String>,
}

/// What the app's motion_write command does (without the revision).
async fn api_motion_write(
    State(state): State<Shared>,
    headers: HeaderMap,
    Json(r): Json<MotionWriteReq>,
) -> Response {
    let res = match root(&state, &r.project_id) {
        Some(root) => match kiln_motion::from_value(r.spec) {
            Ok(spec) => {
                let fs = kiln_agent::FolderFs::new(root);
                match kiln_agent::motion::apply(&fs, &spec, &r.regenerate) {
                    Ok(applied) => Json(json!({
                        "state": kiln_agent::motion::state(&fs),
                        "changed": applied.changed.into_iter().map(|c| c.path).collect::<Vec<_>>()
                    }))
                    .into_response(),
                    Err(e) => api_error(StatusCode::INTERNAL_SERVER_ERROR, e),
                }
            }
            Err(e) => api_error(StatusCode::BAD_REQUEST, e.join("; ")),
        },
        None => api_error(StatusCode::NOT_FOUND, "project not found"),
    };
    cors(&headers, res)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportReq {
    project_id: String,
    #[serde(default = "index_html")]
    entry: String,
}

fn index_html() -> String {
    "index.html".into()
}

/// The single-file HTML export of a page.
async fn api_export_html(
    State(state): State<Shared>,
    headers: HeaderMap,
    Json(r): Json<ExportReq>,
) -> Response {
    let res = match root(&state, &r.project_id) {
        Some(root) => match kiln_export::inline_html(&root, &r.entry) {
            Ok(i) => Json(json!({ "html": i.html, "files": i.files, "warnings": i.warnings }))
                .into_response(),
            Err(e) => api_error(StatusCode::BAD_REQUEST, e),
        },
        None => api_error(StatusCode::NOT_FOUND, "project not found"),
    };
    cors(&headers, res)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LocateReq {
    project_id: String,
    file: String,
    anchors: Vec<kiln_sourcemap::Anchor>,
}

/// Where anchored elements are now (null: gone).
async fn api_locate(
    State(state): State<Shared>,
    headers: HeaderMap,
    Json(r): Json<LocateReq>,
) -> Response {
    let res = match root(&state, &r.project_id) {
        Some(root) => match kiln_preview::locate_anchors(&root, &r.file, &r.anchors) {
            Ok(list) => Json(
                list.into_iter()
                    .map(|hit| hit.map(|(anchor, at)| json!({ "anchor": anchor, "at": at })))
                    .collect::<Vec<_>>(),
            )
            .into_response(),
            Err(e) => api_error(StatusCode::from_u16(e.status()).unwrap(), e),
        },
        None => api_error(StatusCode::NOT_FOUND, "project not found"),
    };
    cors(&headers, res)
}

#[derive(Deserialize)]
struct ModeReq {
    mode: AssetMode,
}

async fn api_asset_mode(
    State(state): State<Shared>,
    headers: HeaderMap,
    Json(r): Json<ModeReq>,
) -> Response {
    *state.asset_mode.write().unwrap() = r.mode;
    cors(&headers, StatusCode::NO_CONTENT.into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RevisionReq {
    project_id: String,
    revision_id: String,
    files: BTreeMap<String, String>,
}

/// Keep a revision's files so `/p/<id>/~r/<revision>/…` can serve them (the
/// app reads them from its revision store).
async fn api_revision(
    State(state): State<Shared>,
    headers: HeaderMap,
    Json(req): Json<RevisionReq>,
) -> Response {
    let files = req
        .files
        .into_iter()
        .map(|(p, c)| (p, c.into_bytes()))
        .collect();
    state
        .revisions
        .write()
        .unwrap()
        .insert((req.project_id, req.revision_id), files);
    cors(&headers, Json(json!({ "ok": true })).into_response())
}

#[derive(Deserialize)]
struct DiffReq {
    before: BTreeMap<String, String>,
    after: BTreeMap<String, String>,
}

/// What the app's history_diff command computes, for two file maps.
async fn api_history_diff(headers: HeaderMap, Json(req): Json<DiffReq>) -> Response {
    let bytes = |m: BTreeMap<String, String>| -> BTreeMap<String, Vec<u8>> {
        m.into_iter().map(|(p, c)| (p, c.into_bytes())).collect()
    };
    let d = kiln_projects::diff_files(&bytes(req.before), &bytes(req.after));
    cors(&headers, Json(d).into_response())
}

#[derive(Deserialize)]
struct MarksReq {
    before: String,
    after: String,
}

/// What the app's history_marks command computes, for two versions of a page.
async fn api_history_marks(headers: HeaderMap, Json(req): Json<MarksReq>) -> Response {
    cors(
        &headers,
        Json(kiln_preview::changed_elements(&req.before, &req.after)).into_response(),
    )
}

#[derive(Deserialize)]
struct LibraryReq {
    /// Test namespace: each gets its own library folder.
    ns: String,
    cmd: String,
    #[serde(default)]
    args: serde_json::Value,
}

/// The library commands, run on a library folder per namespace (the app's
/// `library_*` and `ds_*` commands call the same `kiln_projects::Library`).
async fn api_library(
    State(state): State<Shared>,
    headers: HeaderMap,
    Json(req): Json<LibraryReq>,
) -> Response {
    let ns: String = req
        .ns
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(64)
        .collect();
    let dir = state
        .libraries
        .write()
        .unwrap()
        .entry(ns.clone())
        .or_insert_with(|| {
            std::env::temp_dir()
                .join(format!("kiln-devserver-library-{}", std::process::id()))
                .join(if ns.is_empty() { "default" } else { &ns })
        })
        .clone();
    let lib = kiln_projects::Library::new(dir);
    let s = |k: &str| {
        req.args
            .get(k)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let path = || PathBuf::from(s("path"));
    let out: Result<serde_json::Value, String> = (|| {
        let e = |e: kiln_projects::ProjectError| e.to_string();
        let v = |x: serde_json::Result<serde_json::Value>| x.map_err(|e| e.to_string());
        Ok(match req.cmd.as_str() {
            "list" => json!({
                "skills": lib.skills().into_iter().filter(|x| !x.hidden).collect::<Vec<_>>(),
                "templates": lib.templates().into_iter().filter(|x| !x.hidden).collect::<Vec<_>>(),
                "craft": lib.craft_guides(),
            }),
            "skill" => json!({
                "skill": lib.skill(&s("id")),
                "doc": lib.skill_doc(&s("id")),
                "files": lib.skill_files(&s("id")),
                "folder": lib.skill_folder(&s("id")).map(|p| p.to_string_lossy().to_string()),
            }),
            "template" => json!({
                "template": lib.template(&s("id")),
                "doc": lib.template_doc(&s("id")),
                "files": lib.template_listing(&s("id")),
            }),
            "templateFiles" => json!(
                lib.template_files(&s("id"))
                    .into_iter()
                    .map(|(p, b)| (p, String::from_utf8_lossy(&b).to_string()))
                    .collect::<BTreeMap<_, _>>()
            ),
            "craftText" => json!(lib.craft_text(&s("id"))),
            "checkSkill" => v(serde_json::to_value(
                lib.check_skill_folder(&path()).map_err(e)?,
            ))?,
            "importSkill" => v(serde_json::to_value(lib.import_skill(&path()).map_err(e)?))?,
            "writeSkill" => {
                let input: kiln_projects::NewSkill =
                    serde_json::from_value(req.args.get("input").cloned().unwrap_or_default())
                        .map_err(|e| e.to_string())?;
                v(serde_json::to_value(lib.write_skill(&input).map_err(e)?))?
            }
            "dsList" => json!(lib.design_systems()),
            "dsDetail" => {
                let id = s("id");
                let tokens = lib.design_file(&id, "tokens.css").unwrap_or_default();
                json!({
                    "system": lib.design_system(&id),
                    "guide": lib.design_file(&id, "DESIGN.md").unwrap_or_default(),
                    "parsed": kiln_projects::parse_tokens(&tokens),
                    "tokens": tokens,
                    "files": lib.design_files(&id),
                    "folder": lib.design_folder(&id).map(|p| p.to_string_lossy().to_string()),
                })
            }
            "dsFile" => json!(lib.design_file(&s("id"), &s("name"))),
            "dsContents" => json!(
                lib.design_contents(&s("id"))
                    .into_iter()
                    .map(|(p, b)| (p, String::from_utf8_lossy(&b).to_string()))
                    .collect::<BTreeMap<_, _>>()
            ),
            "dsCheck" => v(serde_json::to_value(
                lib.check_design_folder(&path()).map_err(e)?,
            ))?,
            "dsImport" => v(serde_json::to_value(
                lib.import_design_system(&path(), &s("name")).map_err(e)?,
            ))?,
            "dsNewId" => json!(lib.new_design_id(&s("name"))),
            "dsSave" => {
                // The draft's files arrive as a map; write them to a scratch folder first.
                let files: BTreeMap<String, String> =
                    serde_json::from_value(req.args.get("files").cloned().unwrap_or_default())
                        .map_err(|e| e.to_string())?;
                let scratch = std::env::temp_dir().join(format!(
                    "kiln-devserver-draft-{}-{}",
                    std::process::id(),
                    kiln_sourcemap::doc_hash(&format!("{ns}{}", s("id")))
                ));
                let _ = std::fs::remove_dir_all(&scratch);
                for (p, c) in &files {
                    let Some(rel) = kiln_projects::safe_rel(p) else {
                        continue;
                    };
                    kiln_projects::write_atomic(&scratch.join(rel), c.as_bytes())
                        .map_err(|e| e.to_string())?;
                }
                let ds = lib
                    .save_design_system(&s("id"), &scratch, &s("name"))
                    .map_err(e)?;
                let _ = std::fs::remove_dir_all(&scratch);
                v(serde_json::to_value(ds))?
            }
            // A fake-backend project's files, written to a folder and served at /p/<id>/.
            "materialize" => {
                let files: BTreeMap<String, String> =
                    serde_json::from_value(req.args.get("files").cloned().unwrap_or_default())
                        .map_err(|e| e.to_string())?;
                let id: String = s("id")
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                    .collect();
                if id.is_empty() {
                    return Err("missing id".into());
                }
                let dir = std::env::temp_dir()
                    .join(format!("kiln-devserver-projects-{}", std::process::id()))
                    .join(format!("{ns}-{id}"));
                let _ = std::fs::remove_dir_all(&dir);
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                for (p, c) in &files {
                    let Some(rel) = kiln_projects::safe_rel(p) else {
                        continue;
                    };
                    kiln_projects::write_atomic(&dir.join(rel), c.as_bytes())
                        .map_err(|e| e.to_string())?;
                }
                state.projects.write().unwrap().insert(id.clone(), dir);
                json!({ "id": id })
            }
            other => return Err(format!("unknown library command {other}")),
        })
    })();
    let res = match out {
        Ok(v) => Json(v).into_response(),
        Err(msg) => (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))).into_response(),
    };
    cors(&headers, res)
}
