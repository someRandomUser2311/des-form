//! Manual edits from the Studio (requirements ME-2…ME-5): attributes, styles
//! (inline or in the element's class rule), delete, duplicate and move. Each
//! one changes a single range of one file.

use std::path::Path;

use kiln_sourcemap::css::{class_rules, parse_rules, set_rule_declaration};
use kiln_sourcemap::{
    Document, Element, PatchError, apply_patch, delete_element, doc_hash, duplicate_element,
    element_at, escape_attr, move_element, set_attr, set_inline_style,
};
use serde::{Deserialize, Serialize};

use crate::edit::write_atomic;
use crate::{PreviewError, element_attr_value, parse_element_attr, resolve_file};

/// Attributes the Studio edits directly (image and link replacement).
const EDITABLE_ATTRS: &[&str] = &["href", "src", "alt", "title", "target", "rel"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum StyleTarget {
    /// The element's `style` attribute.
    Inline,
    /// A rule in a stylesheet the page links, matched by its exact selector.
    Rule { file: String, selector: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ElementEdit {
    /// Set or (with no value) remove an attribute: `href`, `src`, `alt`, ...
    SetAttr {
        name: String,
        value: Option<String>,
    },
    /// Set or remove one CSS property.
    SetStyle {
        prop: String,
        value: Option<String>,
        target: StyleTarget,
    },
    Delete,
    Duplicate,
    /// Swap with the previous (`up`) or next sibling element.
    Move {
        up: bool,
    },
}

/// Text a manual edit left in a file. The agent is asked before it removes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct KeptEdit {
    pub file: String,
    pub snippet: String,
    /// e.g. `color of h1.title`
    pub what: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct EditResult {
    pub changed: bool,
    /// Files written, relative to the project.
    pub files: Vec<String>,
    /// Hash of the page after the edit.
    pub hash: String,
    /// The element to select afterwards (the copy, the moved element...).
    pub select: Option<String>,
    /// Revision label, e.g. `Changed padding of article.card`.
    pub label: String,
    pub kept: Option<KeptEdit>,
}

/// The class rule a style change can go to instead of the `style` attribute.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct StyleRule {
    pub file: String,
    pub selector: String,
    pub line: u32,
    /// Elements on this page with the class (the rule changes all of them).
    pub count: u32,
    /// The rule's declarations, so the panel can show what it sets.
    pub declarations: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct StyleTargets {
    pub rule: Option<StyleRule>,
    /// The element's own `style` attribute, as (property, value) pairs.
    pub inline: Vec<(String, String)>,
    /// Its editable attributes (`href`, `src`, `alt`, ...), decoded.
    pub attrs: Vec<(String, String)>,
    /// Delete, duplicate and move are possible (its extent in the source is certain).
    pub structural: bool,
}

/// `h1.title`, `a#home`, `section`
pub fn short_name(el: &Element) -> String {
    match (
        el.attr("id").and_then(|a| a.value.as_deref()),
        el.classes().first(),
    ) {
        (Some(id), _) if !id.is_empty() => format!("{}#{id}", el.tag),
        (_, Some(c)) => format!("{}.{c}", el.tag),
        _ => el.tag.clone(),
    }
}

/// Stylesheets the page links with a relative URL, as project paths.
pub fn linked_stylesheets(doc: &Document, page: &str) -> Vec<String> {
    let dir: Vec<&str> = page.split('/').collect();
    let dir = &dir[..dir.len().saturating_sub(1)];
    doc.elements()
        .iter()
        .filter(|e| e.tag == "link")
        .filter(|e| {
            e.attr("rel")
                .and_then(|a| a.value.as_deref())
                .is_some_and(|r| {
                    r.split_ascii_whitespace()
                        .any(|t| t.eq_ignore_ascii_case("stylesheet"))
                })
        })
        .filter_map(|e| e.attr("href")?.value.clone())
        .filter_map(|href| {
            let href = href.split(['?', '#']).next()?.trim().to_string();
            if href.is_empty() || href.contains("//") || href.contains(':') || href.starts_with('/')
            {
                return None;
            }
            let mut parts: Vec<&str> = dir.to_vec();
            for seg in href.split('/') {
                match seg {
                    "" | "." => {}
                    ".." => {
                        parts.pop()?;
                    }
                    s => parts.push(s),
                }
            }
            Some(parts.join("/"))
        })
        .collect()
}

fn load(
    root: &Path,
    rel: &str,
    element_id: &str,
) -> Result<(String, String, Document, u32), PreviewError> {
    let id = parse_element_attr(element_id).ok_or(PreviewError::NotFound)?;
    let (path, rel) = resolve_file(root, rel)?;
    let src = std::fs::read_to_string(&path)?;
    let doc = Document::parse(src.as_str());
    doc.get(id).ok_or(PreviewError::NotFound)?;
    Ok((rel, src, doc, id))
}

/// Where a style change for this element can be written.
pub fn style_targets(
    root: &Path,
    rel: &str,
    element_id: &str,
) -> Result<StyleTargets, PreviewError> {
    let (rel, _, doc, id) = load(root, rel, element_id)?;
    let el = doc.get(id).ok_or(PreviewError::NotFound)?;
    let inline = el
        .attr("style")
        .and_then(|a| a.value.as_deref())
        .map(|v| kiln_sourcemap::parse_declarations(&kiln_sourcemap::decode_entities(v)))
        .unwrap_or_default();
    let sheets = linked_stylesheets(&doc, &rel);
    let mut rule = None;
    'classes: for class in el.classes() {
        // The last matching rule in cascade order wins.
        for sheet in sheets.iter().rev() {
            let Ok((path, sheet_rel)) = resolve_file(root, sheet) else {
                continue;
            };
            let Ok(css) = std::fs::read_to_string(&path) else {
                continue;
            };
            let rules = parse_rules(&css);
            if let Some((_, r)) = class_rules(&rules, class).last() {
                let count = doc
                    .elements()
                    .iter()
                    .filter(|e| e.classes().contains(&class))
                    .count() as u32;
                rule = Some(StyleRule {
                    file: sheet_rel,
                    selector: r.selector.clone(),
                    line: r.line,
                    count,
                    declarations: r
                        .declarations
                        .iter()
                        .map(|d| (d.prop.clone(), d.value.clone()))
                        .collect(),
                });
                break 'classes;
            }
        }
    }
    let attrs = el
        .attrs
        .iter()
        .filter(|a| EDITABLE_ATTRS.contains(&a.name.as_str()))
        .map(|a| {
            (
                a.name.clone(),
                kiln_sourcemap::decode_entities(a.value.as_deref().unwrap_or("")),
            )
        })
        .collect();
    let structural = kiln_sourcemap::structural(&doc, el);
    Ok(StyleTargets {
        rule,
        inline,
        attrs,
        structural,
    })
}

/// Apply one manual edit, if the page still matches `base_hash`.
pub fn edit_element(
    root: &Path,
    rel: &str,
    element_id: &str,
    edit: &ElementEdit,
    base_hash: &str,
) -> Result<EditResult, PreviewError> {
    let (rel, src, doc, id) = load(root, rel, element_id)?;
    if doc_hash(&src) != base_hash {
        return Err(PreviewError::Edit(PatchError::Stale));
    }
    let el = doc.get(id).ok_or(PreviewError::NotFound)?;
    let name = short_name(el);
    let page_path = resolve_file(root, &rel)?.0;
    let unchanged = |label: String| EditResult {
        changed: false,
        files: vec![],
        hash: base_hash.to_string(),
        select: Some(element_id.to_string()),
        label,
        kept: None,
    };

    // Edits to the page itself: (patch, label, element start afterwards, kept snippet).
    let (patch, label, select_at, kept) = match edit {
        ElementEdit::SetAttr { name: attr, value } => {
            let attr = attr.to_ascii_lowercase();
            if !EDITABLE_ATTRS.contains(&attr.as_str()) {
                return Err(PreviewError::Edit(PatchError::Invalid(format!(
                    "attribute {attr}"
                ))));
            }
            let label = match attr.as_str() {
                "href" => format!("Changed the link of {name}"),
                "src" => format!("Replaced the image in {name}"),
                _ => format!("Changed {attr} of {name}"),
            };
            let Some(p) = set_attr(&doc, id, &attr, value.as_deref())? else {
                return Ok(unchanged(label));
            };
            let kept = value.as_ref().map(|v| KeptEdit {
                file: rel.clone(),
                snippet: format!("{attr}=\"{}\"", escape_attr(v)),
                what: format!("{attr} of {name}"),
            });
            (p, label, Some(el.start_tag.start), kept)
        }
        ElementEdit::SetStyle {
            prop,
            value,
            target: StyleTarget::Inline,
        } => {
            let label = format!("Changed {prop} of {name}");
            let Some(p) = set_inline_style(&doc, id, prop, value.as_deref())? else {
                return Ok(unchanged(label));
            };
            let kept = value.as_ref().map(|v| KeptEdit {
                file: rel.clone(),
                snippet: escape_attr(&format!("{prop}: {}", v.trim())),
                what: format!("{prop} of {name}"),
            });
            (p, label, Some(el.start_tag.start), kept)
        }
        ElementEdit::SetStyle {
            prop,
            value,
            target: StyleTarget::Rule { file, selector },
        } => {
            let sheets = linked_stylesheets(&doc, &rel);
            if !sheets.contains(file) {
                return Err(PreviewError::Edit(PatchError::Invalid(format!(
                    "stylesheet {file} (not linked from {rel})"
                ))));
            }
            let (path, file) = resolve_file(root, file)?;
            let css = std::fs::read_to_string(&path)?;
            let rules = parse_rules(&css);
            let index = rules
                .iter()
                .rposition(|r| !r.conditional && &r.selector == selector)
                .ok_or_else(|| {
                    PreviewError::Edit(PatchError::Invalid(format!("rule {selector} in {file}")))
                })?;
            let label = format!("Changed {prop} of {selector} in {file}");
            let Some(p) = set_rule_declaration(&css, index, prop, value.as_deref())? else {
                return Ok(unchanged(label));
            };
            let out = apply_patch(&css, &p)?;
            write_atomic(&path, out.as_bytes())?;
            return Ok(EditResult {
                changed: true,
                files: vec![file.clone()],
                hash: base_hash.to_string(),
                select: Some(element_id.to_string()),
                label,
                kept: value.as_ref().map(|v| KeptEdit {
                    file,
                    snippet: format!("{prop}: {}", v.trim()),
                    what: format!("{prop} of {selector}"),
                }),
            });
        }
        ElementEdit::Delete => (
            delete_element(&doc, id)?,
            format!("Deleted {name}"),
            None,
            None,
        ),
        ElementEdit::Duplicate => {
            let (p, at) = duplicate_element(&doc, id)?;
            (p, format!("Duplicated {name}"), Some(at), None)
        }
        ElementEdit::Move { up } => {
            let (p, at) = move_element(&doc, id, *up)?;
            (
                p,
                format!("Moved {name} {}", if *up { "up" } else { "down" }),
                Some(at),
                None,
            )
        }
    };
    let out = apply_patch(&src, &patch)?;
    write_atomic(&page_path, out.as_bytes())?;
    let after = Document::parse(out.as_str());
    let select = select_at
        .and_then(|at| element_at(&after, at))
        .map(element_attr_value);
    Ok(EditResult {
        changed: true,
        files: vec![rel],
        hash: doc_hash(&out),
        select,
        label,
        kept,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element_map;

    const PAGE: &str = "<!doctype html>\n<html><head>\n  <link rel=\"stylesheet\" href=\"tokens.css\">\n  <link rel=\"stylesheet\" href=\"css/site.css?v=2\">\n</head>\n<body>\n  <ul>\n    <li class=\"item\">One</li>\n    <li class=\"item\">Two</li>\n  </ul>\n  <a class=\"go\" href=\"a.html\">Go</a>\n</body></html>\n";
    const CSS: &str = ".item {\n  padding: 4px;\n}\n.go { color: red; }\n";

    fn site() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.html"), PAGE).unwrap();
        std::fs::write(dir.path().join("tokens.css"), ":root { --space-2: 8px; }\n").unwrap();
        std::fs::create_dir(dir.path().join("css")).unwrap();
        std::fs::write(dir.path().join("css/site.css"), CSS).unwrap();
        dir
    }

    fn id_of(dir: &Path, tag: &str, nth: usize) -> String {
        let map = element_map(dir, "index.html").unwrap();
        map.elements
            .iter()
            .filter(|e| e.tag == tag)
            .nth(nth)
            .unwrap()
            .id
            .clone()
    }

    fn read(dir: &Path, f: &str) -> String {
        std::fs::read_to_string(dir.join(f)).unwrap()
    }

    #[test]
    fn finds_the_class_rule_and_how_many_share_it() {
        let dir = site();
        let li = id_of(dir.path(), "li", 0);
        let t = style_targets(dir.path(), "index.html", &li).unwrap();
        let rule = t.rule.unwrap();
        assert_eq!(
            (
                rule.file.as_str(),
                rule.selector.as_str(),
                rule.line,
                rule.count
            ),
            ("css/site.css", ".item", 1, 2)
        );
        let a = id_of(dir.path(), "a", 0);
        assert_eq!(
            style_targets(dir.path(), "index.html", &a)
                .unwrap()
                .rule
                .unwrap()
                .count,
            1
        );
    }

    #[test]
    fn style_edits_go_inline_or_to_the_rule() {
        let dir = site();
        let li = id_of(dir.path(), "li", 1);
        let hash = doc_hash(PAGE);
        let r = edit_element(
            dir.path(),
            "index.html",
            &li,
            &ElementEdit::SetStyle {
                prop: "padding".into(),
                value: Some("var(--space-2)".into()),
                target: StyleTarget::Rule {
                    file: "css/site.css".into(),
                    selector: ".item".into(),
                },
            },
            &hash,
        )
        .unwrap();
        assert_eq!(r.files, ["css/site.css"]);
        assert_eq!(
            read(dir.path(), "css/site.css"),
            CSS.replace("4px", "var(--space-2)")
        );
        assert_eq!(read(dir.path(), "index.html"), PAGE);
        assert_eq!(r.label, "Changed padding of .item in css/site.css");

        let r = edit_element(
            dir.path(),
            "index.html",
            &li,
            &ElementEdit::SetStyle {
                prop: "color".into(),
                value: Some("#b4532a".into()),
                target: StyleTarget::Inline,
            },
            &hash,
        )
        .unwrap();
        assert_eq!(
            read(dir.path(), "index.html"),
            PAGE.replace(
                "<li class=\"item\">Two",
                "<li class=\"item\" style=\"color: #b4532a\">Two"
            )
        );
        assert_eq!(r.select.as_deref(), Some(li.as_str()));
        assert_eq!(r.kept.unwrap().snippet, "color: #b4532a");

        // The page changed: an edit made against the old one is refused.
        let stale = edit_element(dir.path(), "index.html", &li, &ElementEdit::Delete, &hash);
        assert!(matches!(stale, Err(PreviewError::Edit(PatchError::Stale))));
    }

    #[test]
    fn links_structure_and_selection_afterwards() {
        let dir = site();
        let a = id_of(dir.path(), "a", 0);
        let r = edit_element(
            dir.path(),
            "index.html",
            &a,
            &ElementEdit::SetAttr {
                name: "href".into(),
                value: Some("b.html".into()),
            },
            &doc_hash(PAGE),
        )
        .unwrap();
        assert_eq!(r.label, "Changed the link of a.go");
        let page = read(dir.path(), "index.html");
        assert_eq!(page, PAGE.replace("a.html", "b.html"));
        assert!(
            edit_element(
                dir.path(),
                "index.html",
                &a,
                &ElementEdit::SetAttr {
                    name: "onclick".into(),
                    value: Some("x()".into())
                },
                &doc_hash(&page)
            )
            .is_err()
        );

        let li = id_of(dir.path(), "li", 0);
        let r = edit_element(
            dir.path(),
            "index.html",
            &li,
            &ElementEdit::Duplicate,
            &doc_hash(&page),
        )
        .unwrap();
        let copy = r.select.unwrap();
        assert_eq!(copy, id_of(dir.path(), "li", 1));
        let page = read(dir.path(), "index.html");
        assert_eq!(page.matches("<li class=\"item\">One</li>").count(), 2);

        let r = edit_element(
            dir.path(),
            "index.html",
            &copy,
            &ElementEdit::Move { up: false },
            &doc_hash(&page),
        )
        .unwrap();
        assert_eq!(r.select.unwrap(), id_of(dir.path(), "li", 2));
        let page = read(dir.path(), "index.html");
        assert!(page.contains("<li class=\"item\">One</li>\n    <li class=\"item\">Two</li>\n    <li class=\"item\">One</li>"));

        let r = edit_element(
            dir.path(),
            "index.html",
            &id_of(dir.path(), "li", 2),
            &ElementEdit::Delete,
            &doc_hash(&page),
        )
        .unwrap();
        assert_eq!((r.label.as_str(), r.select), ("Deleted li.item", None));
        assert_eq!(
            read(dir.path(), "index.html"),
            PAGE.replace("a.html", "b.html")
        );
    }
}
