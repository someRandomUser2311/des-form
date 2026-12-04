//! Where commented elements are: anchors taken when a comment is left, and
//! found again after the page's source changed (requirements CM-6).

use std::path::Path;

use kiln_sourcemap::{Anchor, Document, ElementId, anchor_of, find_anchor, parent_chain};
use serde::Serialize;

use crate::{PreviewError, element_attr_value, parse_element_attr, resolve_file, short_name};

/// An element as it is in the file now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Located {
    /// `e12`
    pub id: String,
    /// `h1.title`
    pub label: String,
    pub line: u32,
    pub end_line: u32,
}

fn located(doc: &Document, id: ElementId) -> Option<Located> {
    let el = doc.get(id)?;
    let outer = el.outer();
    Some(Located {
        id: element_attr_value(id),
        label: short_name(el),
        line: el.line,
        end_line: doc.line_col(outer.end.saturating_sub(1).max(outer.start)).0,
    })
}

fn parse(root: &Path, rel: &str) -> Result<Document, PreviewError> {
    let (path, _) = resolve_file(root, rel)?;
    Ok(Document::parse(std::fs::read_to_string(path)?))
}

/// Anchors for elements of a page, to find them again later.
pub fn anchor_elements(
    root: &Path,
    rel: &str,
    element_ids: &[String],
) -> Result<Vec<(Anchor, Located)>, PreviewError> {
    let doc = parse(root, rel)?;
    element_ids
        .iter()
        .map(|eid| {
            let id = parse_element_attr(eid).ok_or(PreviewError::NotFound)?;
            let el = doc.get(id).ok_or(PreviewError::NotFound)?;
            if !doc.is_selectable(el) {
                return Err(PreviewError::NotFound);
            }
            Ok((
                anchor_of(&doc, id).ok_or(PreviewError::NotFound)?,
                located(&doc, id).ok_or(PreviewError::NotFound)?,
            ))
        })
        .collect()
}

/// Where each anchored element is now (None: it's gone), with a fresh anchor.
/// A page that no longer exists finds nothing.
pub fn locate_anchors(
    root: &Path,
    rel: &str,
    anchors: &[Anchor],
) -> Result<Vec<Option<(Anchor, Located)>>, PreviewError> {
    let doc = match parse(root, rel) {
        Ok(d) => d,
        Err(PreviewError::NotFound) => return Ok(vec![None; anchors.len()]),
        Err(e) => return Err(e),
    };
    Ok(anchors
        .iter()
        .map(|a| {
            let id = find_anchor(&doc, a)?;
            Some((anchor_of(&doc, id)?, located(&doc, id)?))
        })
        .collect())
}

/// `body > main > section.cards`: the element's ancestors, for the agent.
pub fn element_parents(root: &Path, rel: &str, element_id: &str) -> Result<String, PreviewError> {
    let doc = parse(root, rel)?;
    let id = parse_element_attr(element_id).ok_or(PreviewError::NotFound)?;
    doc.get(id).ok_or(PreviewError::NotFound)?;
    Ok(parent_chain(&doc, id)
        .into_iter()
        .filter(|s| s != "html")
        .collect::<Vec<_>>()
        .join(" > "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchors_survive_an_insert_and_notice_a_delete() {
        let dir = tempfile::tempdir().unwrap();
        let page = "<body>\n<h1 class=\"t\">Hi</h1>\n<ul><li>One</li><li>Two</li></ul>\n</body>\n";
        std::fs::write(dir.path().join("index.html"), page).unwrap();
        let got = anchor_elements(dir.path(), "index.html", &["e1".into(), "e4".into()]).unwrap();
        assert_eq!(got[0].1.label, "h1.t");
        assert_eq!(got[1].1.id, "e4");
        let anchors: Vec<Anchor> = got.into_iter().map(|(a, _)| a).collect();
        assert_eq!(
            element_parents(dir.path(), "index.html", "e4").unwrap(),
            "body > ul"
        );

        std::fs::write(
            dir.path().join("index.html"),
            page.replace("<h1", "<p>New</p>\n<h1")
                .replace("<li>One</li>", ""),
        )
        .unwrap();
        let now = locate_anchors(dir.path(), "index.html", &anchors).unwrap();
        let h1 = now[0].as_ref().unwrap();
        assert_eq!((h1.1.id.as_str(), h1.1.line), ("e2", 3));
        assert!(now[1].as_ref().is_some_and(|(_, l)| l.id == "e4"));
        // The page itself is gone.
        assert_eq!(
            locate_anchors(dir.path(), "gone.html", &anchors).unwrap(),
            vec![None, None]
        );
    }
}
