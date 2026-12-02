//! Single-file HTML export: stylesheets become `<style>`, scripts, images, fonts
//! and media become `data:` URLs, and ES module imports are rewritten to data
//! URLs recursively, so the page opens from anywhere with no other files.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use base64::Engine;
use kiln_sourcemap::{Document, decode_entities};
use regex::Regex;

use crate::ExportError;
use crate::css::{self, CssRef};

/// What the single-file export produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inlined {
    pub html: String,
    /// Number of project files embedded.
    pub files: u32,
    /// Things that won't work from a single file (other pages, runtime fetches, missing files).
    pub warnings: Vec<String>,
}

const MAX_DEPTH: usize = 8;

static MODULE_SPECIFIER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(\bfrom\s*|\bimport\s*\(?\s*)(["'])((?:\.{1,2})?/[^"'\n]*)["']"#).unwrap()
});
static FETCH_LOCAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bfetch\(\s*["'`]([^"'`:]+)["'`]"#).unwrap());

struct Ctx<'a> {
    root: PathBuf,
    entry_dir: &'a str,
    files: HashSet<String>,
    warnings: Vec<String>,
    warned: HashSet<String>,
    modules: HashMap<String, String>,
    module_stack: Vec<String>,
}

/// Inline `entry` (relative to `root`) into one HTML document.
pub fn inline_html(root: &Path, entry: &str) -> Result<Inlined, ExportError> {
    let root = root.canonicalize()?;
    let entry_rel = normalize("", entry).ok_or_else(|| ExportError::NotFound(entry.into()))?;
    let src = std::fs::read_to_string(root.join(&entry_rel))
        .map_err(|_| ExportError::NotFound(entry_rel.clone()))?;
    let entry_dir = parent_dir(&entry_rel);
    let mut cx = Ctx {
        root,
        entry_dir: &entry_dir,
        files: HashSet::new(),
        warnings: Vec::new(),
        warned: HashSet::new(),
        modules: HashMap::new(),
        module_stack: Vec::new(),
    };
    let html = cx.html(&src);
    Ok(Inlined {
        html,
        files: cx.files.len() as u32,
        warnings: cx.warnings,
    })
}

fn parent_dir(rel: &str) -> String {
    rel.rsplit_once('/')
        .map(|(d, _)| d.to_string())
        .unwrap_or_default()
}

/// Has a URL scheme (`https:`, `data:`, `mailto:`), is protocol-relative or a bare fragment.
fn is_external(url: &str) -> bool {
    let url = url.trim();
    if url.is_empty() || url.starts_with('#') || url.starts_with("//") {
        return true;
    }
    match url.find(':') {
        Some(i) => {
            let scheme = &url[..i];
            !scheme.is_empty()
                && scheme
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
                && !url[..i].contains('/')
        }
        None => false,
    }
}

/// Resolve `url` against `base_dir` (both project-relative) to a clean relative
/// path, or None if it leaves the project.
fn normalize(base_dir: &str, url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next()?.trim();
    if path.is_empty() {
        return None;
    }
    let path = percent_encoding::percent_decode_str(path)
        .decode_utf8()
        .ok()?;
    let joined = if let Some(abs) = path.strip_prefix('/') {
        PathBuf::from(abs)
    } else {
        Path::new(base_dir).join(path.as_ref())
    };
    let mut parts: Vec<String> = Vec::new();
    for c in joined.components() {
        match c {
            Component::Normal(p) => parts.push(p.to_str()?.to_string()),
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn apply_edits(src: &str, mut edits: Vec<(Range<usize>, String)>) -> String {
    edits.sort_by_key(|(r, _)| r.start);
    let mut out = String::with_capacity(src.len());
    let mut at = 0;
    for (r, text) in edits {
        if r.start < at {
            continue; // overlapping edit: keep the first
        }
        out.push_str(&src[at..r.start]);
        out.push_str(&text);
        at = r.end;
    }
    out.push_str(&src[at..]);
    out
}

impl Ctx<'_> {
    fn warn(&mut self, key: &str, msg: String) {
        if self.warned.insert(key.to_string()) {
            self.warnings.push(msg);
        }
    }

    /// Read a project file, or warn and return None.
    fn read(&mut self, rel: &str) -> Option<Vec<u8>> {
        let path = self.root.join(rel);
        let ok = path
            .canonicalize()
            .ok()
            .filter(|p| p.starts_with(&self.root) && p.is_file());
        match ok.and_then(|p| std::fs::read(p).ok()) {
            Some(bytes) => {
                self.files.insert(rel.to_string());
                Some(bytes)
            }
            None => {
                self.warn(rel, format!("{rel} is missing, so it was left as a link"));
                None
            }
        }
    }

    fn data_url(&self, rel: &str, bytes: &[u8]) -> String {
        let mime = kiln_preview::content_type(rel)
            .split(';')
            .next()
            .unwrap_or("application/octet-stream");
        format!(
            "data:{mime};base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        )
    }

    /// A local URL as a data URL, or None to leave it alone.
    fn embed(&mut self, base_dir: &str, url: &str) -> Option<String> {
        if is_external(url) {
            return None;
        }
        let rel = normalize(base_dir, url)?;
        let bytes = self.read(&rel)?;
        // CSS referenced as a file (rare outside <link>) keeps its own references working.
        if rel.ends_with(".css") {
            let text = self.css(&String::from_utf8_lossy(&bytes), &parent_dir(&rel), 0);
            return Some(self.data_url(&rel, text.as_bytes()));
        }
        Some(self.data_url(&rel, &bytes))
    }

    // ------------------------------------------------------------------ CSS

    fn css(&mut self, src: &str, base_dir: &str, depth: usize) -> String {
        let mut edits = Vec::new();
        for r in css::scan(src) {
            match r {
                CssRef::Url { range, url } => {
                    if let Some(data) = self.embed_asset(base_dir, &url) {
                        edits.push((range, format!("url({data})")));
                    }
                }
                CssRef::Import { range, url, media } => {
                    if is_external(&url) || depth >= MAX_DEPTH {
                        continue;
                    }
                    let Some(rel) = normalize(base_dir, &url) else {
                        continue;
                    };
                    let Some(bytes) = self.read(&rel) else {
                        continue;
                    };
                    let inner = self.css(
                        &String::from_utf8_lossy(&bytes),
                        &parent_dir(&rel),
                        depth + 1,
                    );
                    let text = if media.is_empty() {
                        inner
                    } else {
                        format!("@media {media} {{\n{inner}\n}}")
                    };
                    edits.push((range, text));
                }
            }
        }
        apply_edits(src, edits)
    }

    /// Like `embed` but never recurses into CSS (for `url()` inside CSS).
    fn embed_asset(&mut self, base_dir: &str, url: &str) -> Option<String> {
        if is_external(url) {
            return None;
        }
        let rel = normalize(base_dir, url)?;
        let bytes = self.read(&rel)?;
        Some(self.data_url(&rel, &bytes))
    }

    // ------------------------------------------------------------------ JS

    fn check_fetch(&mut self, js: &str, rel: &str) {
        if let Some(m) = FETCH_LOCAL.captures(js) {
            let target = m[1].to_string();
            if !is_external(&target) {
                self.warn(
                    &format!("fetch:{target}"),
                    format!(
                        "{rel} fetches {target} at runtime; that won't load from a single file"
                    ),
                );
            }
        }
    }

    /// An ES module (and everything it imports) as a data URL.
    fn module_url(&mut self, rel: &str) -> Option<String> {
        if let Some(done) = self.modules.get(rel) {
            return Some(done.clone());
        }
        if self.module_stack.iter().any(|m| m == rel) || self.module_stack.len() >= MAX_DEPTH {
            self.warn(
                &format!("cycle:{rel}"),
                format!("{rel} is part of an import cycle, so it was left as a link"),
            );
            return None;
        }
        let bytes = self.read(rel)?;
        let src = String::from_utf8_lossy(&bytes).into_owned();
        self.module_stack.push(rel.to_string());
        let js = self.rewrite_imports(&src, &parent_dir(rel), rel);
        self.module_stack.pop();
        let url = self.data_url(rel, js.as_bytes());
        self.modules.insert(rel.to_string(), url.clone());
        Some(url)
    }

    fn rewrite_imports(&mut self, src: &str, base_dir: &str, rel: &str) -> String {
        self.check_fetch(src, rel);
        let mut edits = Vec::new();
        let specs: Vec<(Range<usize>, String)> = MODULE_SPECIFIER
            .captures_iter(src)
            .map(|c| {
                let m = c.get(3).unwrap();
                (m.start()..m.end(), m.as_str().to_string())
            })
            .collect();
        for (range, spec) in specs {
            let Some(dep) = normalize(base_dir, &spec) else {
                continue;
            };
            if let Some(url) = self.module_url(&dep) {
                edits.push((range, url));
            }
        }
        apply_edits(src, edits)
    }

    // ------------------------------------------------------------------ HTML

    fn html(&mut self, src: &str) -> String {
        let doc = Document::parse(src);
        let base = self.entry_dir.to_string();
        let mut edits: Vec<(Range<usize>, String)> = Vec::new();
        for el in doc.elements() {
            let attr = |name: &str| {
                el.attr(name)
                    .and_then(|a| a.value.as_deref())
                    .map(decode_entities)
            };
            let attr_range = |name: &str| el.attr(name).and_then(|a| a.value_range.clone());
            let tag = el.tag.as_str();

            // Inline style="… url(x) …".
            if let (Some(style), Some(range)) = (attr("style"), attr_range("style"))
                && style.to_ascii_lowercase().contains("url(")
            {
                let css = self.css(&style, &base, MAX_DEPTH);
                if css != style {
                    edits.push((range, css.replace('"', "&quot;")));
                }
            }

            match tag {
                "link" => {
                    let rel = attr("rel").unwrap_or_default().to_ascii_lowercase();
                    let rels: Vec<&str> = rel.split_whitespace().collect();
                    let Some(href) = attr("href") else { continue };
                    if is_external(&href) {
                        continue;
                    }
                    if rels.contains(&"stylesheet") {
                        let Some(css_rel) = normalize(&base, &href) else {
                            continue;
                        };
                        let Some(bytes) = self.read(&css_rel) else {
                            continue;
                        };
                        let css =
                            self.css(&String::from_utf8_lossy(&bytes), &parent_dir(&css_rel), 0);
                        let media = attr("media")
                            .map(|m| format!(" media=\"{}\"", m.replace('"', "&quot;")))
                            .unwrap_or_default();
                        let css = escape_end_tag(&css, "style");
                        edits.push((el.outer(), format!("<style{media}>\n{css}\n</style>")));
                    } else if rels
                        .iter()
                        .any(|r| matches!(*r, "preload" | "modulepreload" | "prefetch"))
                    {
                        edits.push((el.outer(), String::new()));
                    } else if rels.iter().any(|r| r.contains("icon"))
                        && let (Some(data), Some(range)) =
                            (self.embed(&base, &href), attr_range("href"))
                    {
                        edits.push((range, data));
                    }
                }
                "script" => {
                    let Some(src_url) = attr("src") else {
                        if let Some(c) = &el.content {
                            let js = &src[c.clone()];
                            if attr("type").as_deref() == Some("module") {
                                let rewritten = self.rewrite_imports(js, &base, "an inline script");
                                if rewritten != js {
                                    edits.push((c.clone(), escape_end_tag(&rewritten, "script")));
                                }
                            } else {
                                self.check_fetch(js, "an inline script");
                            }
                        }
                        continue;
                    };
                    if is_external(&src_url) {
                        continue;
                    }
                    let Some(rel) = normalize(&base, &src_url) else {
                        continue;
                    };
                    let Some(range) = attr_range("src") else {
                        continue;
                    };
                    let url = if attr("type").as_deref() == Some("module") {
                        self.module_url(&rel)
                    } else {
                        self.read(&rel).map(|b| {
                            self.check_fetch(&String::from_utf8_lossy(&b), &rel);
                            self.data_url(&rel, &b)
                        })
                    };
                    if let Some(url) = url {
                        edits.push((range, url));
                    }
                }
                "style" => {
                    if let Some(c) = &el.content {
                        let css = self.css(&src[c.clone()], &base, 0);
                        edits.push((c.clone(), escape_end_tag(&css, "style")));
                    }
                }
                "a" | "iframe" | "form" => {
                    let target = if tag == "form" {
                        attr("action")
                    } else {
                        attr(if tag == "a" { "href" } else { "src" })
                    };
                    if let Some(t) = target
                        && !is_external(&t)
                        && let Some(rel) = normalize(&base, &t)
                        && rel.ends_with(".html")
                        && self.root.join(&rel).is_file()
                    {
                        self.warn(
                            &format!("page:{rel}"),
                            format!(
                                "Links to {rel} won't work: a single-file export holds one page"
                            ),
                        );
                    }
                }
                _ => {
                    for name in ["src", "poster", "href", "xlink:href", "data"] {
                        let applies = match name {
                            "src" => matches!(
                                tag,
                                "img" | "source" | "video" | "audio" | "track" | "input" | "embed"
                            ),
                            "poster" => tag == "video",
                            "href" | "xlink:href" => tag == "image",
                            "data" => tag == "object",
                            _ => false,
                        };
                        if !applies {
                            continue;
                        }
                        if let (Some(v), Some(range)) = (attr(name), attr_range(name))
                            && let Some(data) = self.embed_asset(&base, &v)
                        {
                            edits.push((range, data));
                        }
                    }
                    if matches!(tag, "img" | "source")
                        && let (Some(set), Some(range)) = (attr("srcset"), attr_range("srcset"))
                    {
                        let rewritten = self.srcset(&set, &base);
                        if rewritten != set {
                            edits.push((range, rewritten));
                        }
                    }
                }
            }
        }
        apply_edits(src, edits)
    }

    fn srcset(&mut self, set: &str, base: &str) -> String {
        set.split(',')
            .map(|candidate| {
                let c = candidate.trim();
                let (url, desc) = c.split_once(char::is_whitespace).unwrap_or((c, ""));
                match self.embed_asset(base, url) {
                    Some(data) if desc.is_empty() => data,
                    Some(data) => format!("{data} {}", desc.trim()),
                    None => c.to_string(),
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// `</style` (or `</script`) inside inlined text would end the element early.
fn escape_end_tag(text: &str, tag: &str) -> String {
    let needle = format!("</{tag}");
    let lower = text.to_ascii_lowercase();
    if !lower.contains(&needle) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (i, _) in lower.match_indices(&needle) {
        out.push_str(&text[at..i]);
        out.push_str("<\\/");
        at = i + 2;
    }
    out.push_str(&text[at..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(files: &[(&str, &[u8])]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (rel, body) in files {
            let p = dir.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }
        dir
    }

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfake";

    #[test]
    fn resolves_urls() {
        assert_eq!(normalize("", "styles.css").as_deref(), Some("styles.css"));
        assert_eq!(
            normalize("css", "../img/a%20b.png?v=2#x").as_deref(),
            Some("img/a b.png")
        );
        assert_eq!(normalize("a/b", "/root.css").as_deref(), Some("root.css"));
        assert_eq!(normalize("", "../outside.css"), None);
        for ext in [
            "https://x.com/a.png",
            "data:image/png;base64,AA",
            "mailto:a@b",
            "#top",
            "//cdn.x/y.js",
        ] {
            assert!(is_external(ext), "{ext}");
        }
        assert!(!is_external("img/a.png"));
    }

    #[test]
    fn inlines_styles_scripts_images_fonts_and_modules() {
        let dir = project(&[
            (
                "index.html",
                br#"<!doctype html><html><head>
<link rel="stylesheet" href="tokens.css">
<link rel="stylesheet" href="css/site.css" media="screen">
<link rel="icon" href="img/icon.png">
<link rel="modulepreload" href="js/util.js">
<link rel="stylesheet" href="https://fonts.example.com/x.css">
<style>.hero { background: url('img/hero.png') }</style>
</head><body>
<img src="img/logo.png" srcset="img/logo.png 1x, img/logo.png 2x" alt="">
<div style="background-image: url(img/hero.png)"></div>
<a href="about.html">About</a>
<img src="https://example.com/remote.png">
<img src="img/missing.png">
<script src="js/classic.js" defer></script>
<script type="module" src="js/main.js"></script>
<script type="module">import { n } from './js/util.js'; console.log(n)</script>
</body></html>"#,
            ),
            ("about.html", b"<p>about</p>"),
            ("tokens.css", b"@import 'css/base.css';\n:root{--a:1}"),
            ("css/base.css", b"body{margin:0}"),
            (
                "css/site.css",
                b"@font-face{src:url(../fonts/x.woff2)}h1{color:red}",
            ),
            ("fonts/x.woff2", b"wOF2"),
            ("img/icon.png", PNG),
            ("img/logo.png", PNG),
            ("img/hero.png", PNG),
            ("js/classic.js", b"fetch('data.json').then(r => r.json())"),
            (
                "js/main.js",
                b"import { n } from './util.js';\nexport { n };",
            ),
            ("js/util.js", b"import './leaf.js';\nexport const n = 1;"),
            ("js/leaf.js", b"console.log('</script>')"),
        ]);
        let out = inline_html(dir.path(), "index.html").unwrap();
        let h = &out.html;
        assert!(!h.contains("href=\"tokens.css\""));
        assert!(h.contains("body{margin:0}"), "@import inlined");
        assert!(h.contains("<style media=\"screen\">"));
        assert!(h.contains("@font-face{src:url(data:font/woff2;base64,"));
        assert!(h.contains("rel=\"icon\" href=\"data:image/png;base64,"));
        assert!(!h.contains("modulepreload"));
        assert!(
            h.contains("https://fonts.example.com/x.css"),
            "remote stylesheet kept"
        );
        assert!(h.contains("background: url(data:image/png;base64,"));
        assert!(h.contains("style=\"background-image: url(data:image/png;base64,"));
        assert!(h.contains("srcset=\"data:image/png;base64,iVBORw0KGgpmYWtl 1x, data:image/png;base64,iVBORw0KGgpmYWtl 2x\""));
        assert!(h.contains("src=\"https://example.com/remote.png\""));
        assert!(h.contains("src=\"img/missing.png\""));
        assert!(h.contains("<script src=\"data:text/javascript;base64,") && h.contains(" defer>"));
        assert!(h.contains("<script type=\"module\" src=\"data:text/javascript;base64,"));
        assert!(h.contains("import { n } from 'data:text/javascript;base64,"));
        assert!(!h.contains("./js/util.js"));
        // The module graph is fully rewritten: util.js imports leaf.js as a data URL.
        let util = std::fs::read_to_string(dir.path().join("js/util.js")).unwrap();
        assert!(util.contains("./leaf.js"), "source files are untouched");

        assert_eq!(out.files, 11);
        let w = out.warnings.join("\n");
        assert!(w.contains("img/missing.png is missing"), "{w}");
        assert!(w.contains("Links to about.html"), "{w}");
        assert!(w.contains("fetches data.json"), "{w}");
    }

    #[test]
    fn import_cycles_and_escapes_are_safe() {
        let dir = project(&[
            ("index.html", br#"<script type="module" src="a.js"></script><link rel="stylesheet" href="../../etc/x.css">"#),
            ("a.js", b"import './b.js';"),
            ("b.js", b"import './a.js';"),
        ]);
        let out = inline_html(dir.path(), "index.html").unwrap();
        assert!(out.warnings.iter().any(|w| w.contains("import cycle")));
        assert!(out.html.contains("href=\"../../etc/x.css\""));
        assert_eq!(escape_end_tag("a</STYLE>b", "style"), "a<\\/STYLE>b");
    }
}
