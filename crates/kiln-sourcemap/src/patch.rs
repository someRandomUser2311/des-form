//! Byte-range patches. Every edit replaces exactly one range of the source.

use std::ops::Range;

use serde::Serialize;

use crate::entities::{decode_entities, escape_text};
use crate::tree::{Closure, Document, Element, ElementId};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Patch {
    /// Hash of the document this patch was computed against.
    pub base_hash: String,
    pub range: Range<usize>,
    pub replacement: String,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PatchError {
    #[error("element {0} not found")]
    NoSuchElement(ElementId),
    #[error("element {0} contains markup or comments, so its text can't be edited directly")]
    NotTextOnly(ElementId),
    #[error("the file changed since it was loaded")]
    Stale,
    #[error(
        "element {0} has no certain extent in the source (an implied end tag or mis-nested markup), so it can't be moved, copied or deleted safely"
    )]
    NotStructural(ElementId),
    #[error("element {0} has no sibling element to swap with there")]
    NoSibling(ElementId),
    #[error("invalid {0}")]
    Invalid(String),
}

/// True when an element's content is plain text (no child elements or comments),
/// closed by an explicit end tag, so a text edit maps to a single range.
pub fn text_editable(doc: &Document, el: &Element) -> bool {
    let Some(content) = &el.content else {
        return false;
    };
    el.confident
        && el.closure == Closure::Explicit
        && el.children.is_empty()
        && doc.is_selectable(el)
        && !matches!(
            el.tag.as_str(),
            "textarea" | "title" | "xmp" | "iframe" | "noembed" | "noframes"
        )
        && !doc.source()[content.clone()].contains("<!--")
}

/// Replace an element's text, keeping the source's leading and trailing whitespace.
/// Returns `Ok(None)` when the text is unchanged (so entity spellings survive).
pub fn set_text(doc: &Document, id: ElementId, text: &str) -> Result<Option<Patch>, PatchError> {
    let el = doc.get(id).ok_or(PatchError::NoSuchElement(id))?;
    if !text_editable(doc, el) {
        return Err(PatchError::NotTextOnly(id));
    }
    let content = el.content.clone().expect("text_editable implies content");
    let inner = &doc.source()[content.clone()];
    let core_start = content.start + (inner.len() - inner.trim_start().len());
    let core_end = (content.end - (inner.len() - inner.trim_end().len())).max(core_start);
    let old_core = &doc.source()[core_start..core_end];

    let new_core = text.trim();
    if collapse_ws(&decode_entities(old_core)) == collapse_ws(new_core) {
        return Ok(None);
    }
    Ok(Some(Patch {
        base_hash: doc.hash(),
        range: core_start..core_end,
        replacement: escape_text(new_core),
    }))
}

/// Apply a patch to the source it was made against.
pub fn apply_patch(src: &str, patch: &Patch) -> Result<String, PatchError> {
    if crate::doc_hash(src) != patch.base_hash {
        return Err(PatchError::Stale);
    }
    let mut out = String::with_capacity(src.len() + patch.replacement.len());
    out.push_str(&src[..patch.range.start]);
    out.push_str(&patch.replacement);
    out.push_str(&src[patch.range.end..]);
    Ok(out)
}

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const PAGE: &str = "<main>\n  <h1 class=\"title\">\n    Hello &amp; welcome\n  </h1>\n  <p>Intro <b>bold</b></p>\n  <p><!-- note -->x</p>\n</main>\n";

    fn find(doc: &Document, tag: &str) -> ElementId {
        doc.elements().iter().find(|e| e.tag == tag).unwrap().id
    }

    #[test]
    fn replaces_only_the_text_core() {
        let doc = Document::parse(PAGE);
        let patch = set_text(&doc, find(&doc, "h1"), "Hi <there>")
            .unwrap()
            .unwrap();
        let out = apply_patch(PAGE, &patch).unwrap();
        assert_eq!(
            out,
            "<main>\n  <h1 class=\"title\">\n    Hi &lt;there&gt;\n  </h1>\n  <p>Intro <b>bold</b></p>\n  <p><!-- note -->x</p>\n</main>\n"
        );
    }

    #[test]
    fn unchanged_text_is_a_no_op() {
        let doc = Document::parse(PAGE);
        // The DOM reports decoded text with the source's whitespace.
        assert_eq!(
            set_text(&doc, find(&doc, "h1"), "\n    Hello & welcome\n  "),
            Ok(None)
        );
    }

    #[test]
    fn refuses_mixed_content_and_comments() {
        let doc = Document::parse(PAGE);
        let ps: Vec<_> = doc
            .elements()
            .iter()
            .filter(|e| e.tag == "p")
            .map(|e| e.id)
            .collect();
        assert_eq!(
            set_text(&doc, ps[0], "x"),
            Err(PatchError::NotTextOnly(ps[0]))
        );
        assert_eq!(
            set_text(&doc, ps[1], "x"),
            Err(PatchError::NotTextOnly(ps[1]))
        );
        assert!(set_text(&doc, find(&doc, "b"), "strong").unwrap().is_some());
    }

    #[test]
    fn stale_patch_is_rejected() {
        let doc = Document::parse(PAGE);
        let patch = set_text(&doc, find(&doc, "b"), "strong").unwrap().unwrap();
        let edited = PAGE.replace("Intro", "Lead");
        assert_eq!(apply_patch(&edited, &patch), Err(PatchError::Stale));
    }

    proptest! {
        /// Any text edit leaves every byte outside the element's text untouched,
        /// keeps the element structure, and reads back as the text that was set.
        #[test]
        fn text_edit_is_local(text in "[ -~\u{a0}é—<>&\n]{0,40}") {
            let doc = Document::parse(PAGE);
            let h1 = find(&doc, "h1");
            let content = doc.get(h1).unwrap().content.clone().unwrap();
            if let Some(patch) = set_text(&doc, h1, &text).unwrap() {
                let out = apply_patch(PAGE, &patch).unwrap();
                prop_assert_eq!(&out[..content.start], &PAGE[..content.start]);
                let tail = PAGE.len() - content.end;
                prop_assert_eq!(&out[out.len() - tail..], &PAGE[content.end..]);

                let after = Document::parse(out.clone());
                prop_assert_eq!(after.elements().len(), doc.elements().len());
                let el = after.get(h1).unwrap();
                let got = decode_entities(&out[el.content.clone().unwrap()]);
                prop_assert_eq!(got.trim(), text.trim());
            }
        }
    }
}
