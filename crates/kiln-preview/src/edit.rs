//! Element maps for the preview overlay, and text edits written back to disk.

use std::path::Path;

use kiln_sourcemap::{Document, apply_patch, doc_hash, set_text, text_editable};
use serde::Serialize;

use crate::{PreviewError, element_attr_value, parse_element_attr, resolve_file};

/// Upper bound for one inline text edit.
const MAX_TEXT_LEN: usize = 20_000;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ElementInfo {
    /// The `data-od-id` value, e.g. `e12`.
    pub id: String,
    pub tag: String,
    /// The element's own `id` attribute, if any.
    pub html_id: Option<String>,
    pub classes: Vec<String>,
    pub line: u32,
    pub col: u32,
    /// Line of the element's last byte (its end tag, or the start tag when it has none).
    pub end_line: u32,
    pub parent: Option<String>,
    pub text_editable: bool,
    pub confident: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct FileMap {
    pub file: String,
    pub hash: String,
    pub elements: Vec<ElementInfo>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct TextEditOutcome {
    /// Hash of the file after the edit (unchanged when nothing changed).
    pub hash: String,
    pub changed: bool,
    /// Byte range of the source that was replaced, in the old file.
    pub replaced: Option<(u32, u32)>,
}

/// Selectable elements of an HTML file, with their source positions.
pub fn element_map(root: &Path, rel: &str) -> Result<FileMap, PreviewError> {
    let (path, rel) = resolve_file(root, rel)?;
    let src = std::fs::read_to_string(&path)?;
    let doc = Document::parse(src);
    let elements = doc
        .elements()
        .iter()
        .filter(|el| doc.is_selectable(el))
        .map(|el| ElementInfo {
            id: element_attr_value(el.id),
            tag: el.tag.clone(),
            html_id: el.attr("id").and_then(|a| a.value.clone()),
            classes: el.classes().into_iter().map(str::to_string).collect(),
            line: el.line,
            col: el.col,
            end_line: doc
                .line_col(el.outer().end.saturating_sub(1).max(el.outer().start))
                .0,
            parent: el
                .parent
                .filter(|&p| doc.get(p).is_some_and(|p| doc.is_selectable(p)))
                .map(element_attr_value),
            text_editable: text_editable(&doc, el),
            confident: el.confident,
        })
        .collect();
    Ok(FileMap {
        file: rel,
        hash: doc.hash(),
        elements,
    })
}

/// One element's source as written in the file.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ElementHtml {
    pub id: String,
    pub line: u32,
    pub end_line: u32,
    /// Outer HTML, cut at the requested size.
    pub html: String,
    pub truncated: bool,
}

/// An element's outer HTML from the file (cut at `max` bytes), with its lines.
pub fn element_html(
    root: &Path,
    rel: &str,
    element_id: &str,
    max: usize,
) -> Result<ElementHtml, PreviewError> {
    let id = parse_element_attr(element_id).ok_or(PreviewError::NotFound)?;
    let (path, _) = resolve_file(root, rel)?;
    let src = std::fs::read_to_string(&path)?;
    let doc = Document::parse(src.as_str());
    let el = doc.get(id).ok_or(PreviewError::NotFound)?;
    let range = el.outer();
    let mut end = range.end.min(range.start + max);
    while !src.is_char_boundary(end) {
        end -= 1;
    }
    Ok(ElementHtml {
        id: element_id.to_string(),
        line: el.line,
        end_line: doc.line_col(range.end.saturating_sub(1).max(range.start)).0,
        html: src[range.start..end].to_string(),
        truncated: end < range.end,
    })
}

/// An element's source, for the agent: its line and outer HTML (cut at `max` bytes).
pub fn element_source(
    root: &Path,
    rel: &str,
    element_id: &str,
    max: usize,
) -> Result<(u32, String), PreviewError> {
    let e = element_html(root, rel, element_id, max)?;
    let mut html = e.html;
    if e.truncated {
        html.push_str("\n…");
    }
    Ok((e.line, html))
}

/// Replace one element's text in an HTML file, if the file still matches `base_hash`.
pub fn edit_text(
    root: &Path,
    rel: &str,
    element_id: &str,
    text: &str,
    base_hash: &str,
) -> Result<TextEditOutcome, PreviewError> {
    if text.len() > MAX_TEXT_LEN {
        return Err(PreviewError::Edit(kiln_sourcemap::PatchError::NotTextOnly(
            0,
        )));
    }
    let id = parse_element_attr(element_id).ok_or(PreviewError::NotFound)?;
    let (path, _) = resolve_file(root, rel)?;
    let src = std::fs::read_to_string(&path)?;
    if doc_hash(&src) != base_hash {
        return Err(PreviewError::Edit(kiln_sourcemap::PatchError::Stale));
    }
    let doc = Document::parse(src.as_str());
    let Some(patch) = set_text(&doc, id, text)? else {
        return Ok(TextEditOutcome {
            hash: base_hash.to_string(),
            changed: false,
            replaced: None,
        });
    };
    let out = apply_patch(&src, &patch)?;
    write_atomic(&path, out.as_bytes())?;
    Ok(TextEditOutcome {
        hash: doc_hash(&out),
        changed: true,
        replaced: Some((patch.range.start as u32, patch.range.end as u32)),
    })
}

/// Write via a temp file in the same folder and rename, so readers never see half a file.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = path.with_file_name(format!(".{name}.kiln-tmp"));
    std::fs::write(&tmp, bytes)?;
    if let Ok(meta) = std::fs::metadata(path) {
        let _ = std::fs::set_permissions(&tmp, meta.permissions());
    }
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn element_source_is_the_outer_html() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("index.html"),
            "<!doctype html><html><body>\n<h1 class=\"t\">Hi <b>there</b></h1>\n</body></html>",
        )
        .unwrap();
        let map = element_map(dir.path(), "index.html").unwrap();
        let h1 = map.elements.iter().find(|e| e.tag == "h1").unwrap();
        let (line, html) = element_source(dir.path(), "index.html", &h1.id, 4000).unwrap();
        assert_eq!(
            (line, html.as_str()),
            (2, "<h1 class=\"t\">Hi <b>there</b></h1>")
        );
        let (_, cut) = element_source(dir.path(), "index.html", &h1.id, 8).unwrap();
        assert_eq!(cut, "<h1 clas\n…");
        assert_eq!((h1.line, h1.end_line), (2, 2));
    }

    #[test]
    fn end_lines_span_the_element() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("index.html"),
            "<!doctype html><html><body>\n<section>\n  <h2>A</h2>\n  <img src=\"x.png\">\n</section>\n</body></html>",
        )
        .unwrap();
        let map = element_map(dir.path(), "index.html").unwrap();
        let get = |t: &str| map.elements.iter().find(|e| e.tag == t).unwrap();
        assert_eq!((get("section").line, get("section").end_line), (2, 5));
        assert_eq!((get("img").line, get("img").end_line), (4, 4));
        let e = element_html(dir.path(), "index.html", &get("section").id, 10_000).unwrap();
        assert_eq!((e.line, e.end_line, e.truncated), (2, 5, false));
        assert!(e.html.starts_with("<section>") && e.html.ends_with("</section>"));
    }

    const PAGE: &str = "<!doctype html>\n<html>\n<head><title>T</title></head>\n<body>\n  <h1 class=\"title\">Hello</h1>\n  <p>Intro <b>x</b></p>\n</body>\n</html>\n";

    #[test]
    fn edits_only_the_text_range() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.html"), PAGE).unwrap();
        let map = element_map(dir.path(), "index.html").unwrap();
        let h1 = map.elements.iter().find(|e| e.tag == "h1").unwrap();
        assert_eq!((h1.line, h1.col, h1.text_editable), (5, 3, true));
        assert_eq!(h1.classes, ["title"]);
        assert!(
            map.elements.iter().all(|e| e.tag != "title"),
            "head elements are not selectable"
        );

        let out = edit_text(dir.path(), "index.html", &h1.id, "Hello, world", &map.hash).unwrap();
        assert!(out.changed);
        let after = std::fs::read_to_string(dir.path().join("index.html")).unwrap();
        assert_eq!(after, PAGE.replace(">Hello<", ">Hello, world<"));
        assert!(!dir.path().join(".index.html.kiln-tmp").exists());

        // The old hash is now stale.
        let err = edit_text(dir.path(), "index.html", &h1.id, "again", &map.hash).unwrap_err();
        assert_eq!(err.status(), 409);
    }

    #[test]
    fn mixed_content_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.html"), PAGE).unwrap();
        let map = element_map(dir.path(), "index.html").unwrap();
        let p = map.elements.iter().find(|e| e.tag == "p").unwrap();
        assert!(!p.text_editable);
        assert!(edit_text(dir.path(), "index.html", &p.id, "x", &map.hash).is_err());
        assert_eq!(
            std::fs::read_to_string(dir.path().join("index.html")).unwrap(),
            PAGE
        );
    }
}
