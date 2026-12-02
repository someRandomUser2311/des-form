//! Adds `data-od-id` attributes and the bridge script to an HTML page,
//! without changing anything else about the source.

use kiln_sourcemap::{Document, ElementId};

use crate::BRIDGE_PATH;

/// Attribute value for an element id (`e12`).
pub fn element_attr_value(id: ElementId) -> String {
    format!("e{id}")
}

/// Inverse of [`element_attr_value`].
pub fn parse_element_attr(value: &str) -> Option<ElementId> {
    value.strip_prefix('e')?.parse().ok()
}

/// Inject element ids and the bridge into `src`. The id goes right after the tag
/// name, so it wins over any `data-od-id` already in the source (browsers keep the
/// first duplicate attribute).
pub fn inject_html(src: &str, _rel: &str) -> String {
    let doc = Document::parse(src);
    let mut inserts: Vec<(usize, String)> = Vec::new();
    for el in doc.elements() {
        if doc.is_selectable(el) {
            let at = el.start_tag.start + 1 + el.tag.len();
            inserts.push((at, format!(" data-od-id=\"{}\"", element_attr_value(el.id))));
        }
    }
    let script = format!("<script src=\"{BRIDGE_PATH}\" data-kiln-bridge></script>");
    inserts.push((bridge_insert_at(&doc), script));
    inserts.sort_by_key(|(at, _)| *at);

    let extra: usize = inserts.iter().map(|(_, s)| s.len()).sum();
    let mut out = String::with_capacity(src.len() + extra);
    let mut last = 0;
    for (at, s) in inserts {
        out.push_str(&src[last..at]);
        out.push_str(&s);
        last = at;
    }
    out.push_str(&src[last..]);
    out
}

/// First thing in `<head>`, else right after `<html>`, else after the doctype,
/// so the bridge loads before any page script and never forces quirks mode.
fn bridge_insert_at(doc: &Document) -> usize {
    let find = |tag: &str| {
        doc.elements()
            .iter()
            .find(|e| e.tag == tag)
            .map(|e| e.start_tag.end)
    };
    if let Some(at) = find("head").or_else(|| find("html")) {
        return at;
    }
    let src = doc.source();
    let lead = src.len()
        - src
            .trim_start_matches(['\u{feff}', ' ', '\t', '\n', '\r'])
            .len();
    let rest = &src[lead..];
    if rest.len() >= 9
        && rest.is_char_boundary(9)
        && rest[..9].eq_ignore_ascii_case("<!doctype")
        && let Some(gt) = rest.find('>')
    {
        return lead + gt + 1;
    }
    lead
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn injects_ids_and_bridge() {
        let src = "<!DOCTYPE html>\n<html><head><title>t</title></head>\n<body class=\"b\">\n<h1 class=\"title\">Hi</h1><br/><img src=a.png/>\n</body></html>";
        insta::assert_snapshot!(inject_html(src, "index.html"));
    }

    #[test]
    fn fragment_without_head_keeps_doctype_first() {
        let out = inject_html("<!doctype html><p>x</p>", "a.html");
        assert!(
            out.starts_with("<!doctype html><script src=\"/__kiln/bridge.js\""),
            "{out}"
        );
        assert!(out.ends_with("<p data-od-id=\"e0\">x</p>"));
    }

    #[test]
    fn our_id_comes_before_an_existing_one() {
        let out = inject_html("<div data-od-id=\"fake\">x</div>", "a.html");
        assert!(
            out.contains("<div data-od-id=\"e0\" data-od-id=\"fake\">"),
            "{out}"
        );
    }

    #[test]
    fn attr_values_round_trip() {
        assert_eq!(parse_element_attr(&element_attr_value(42)), Some(42));
        assert_eq!(parse_element_attr("x1"), None);
    }
}
