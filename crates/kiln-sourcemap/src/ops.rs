//! Structural and attribute edits on one element. Like text edits, each one
//! replaces a single byte range: an attribute, the element itself, or the
//! element and the sibling it swaps with.

use std::ops::Range;

use crate::entities::decode_entities;
use crate::patch::{Patch, PatchError};
use crate::tree::{Closure, Document, Element, ElementId};

/// True when the element's whole extent is certain, so it can be deleted,
/// duplicated or moved without guessing where it ends.
pub fn structural(doc: &Document, el: &Element) -> bool {
    el.confident
        && matches!(
            el.closure,
            Closure::Explicit | Closure::Void | Closure::SelfClosing
        )
        && doc.is_selectable(el)
        && !matches!(el.tag.as_str(), "html" | "head" | "body")
}

fn element(doc: &Document, id: ElementId) -> Result<&Element, PatchError> {
    doc.get(id).ok_or(PatchError::NoSuchElement(id))
}

fn structural_element(doc: &Document, id: ElementId) -> Result<&Element, PatchError> {
    let el = element(doc, id)?;
    if !structural(doc, el) {
        return Err(PatchError::NotStructural(id));
    }
    Ok(el)
}

fn patch(doc: &Document, range: Range<usize>, replacement: String) -> Patch {
    Patch {
        base_hash: doc.hash(),
        range,
        replacement,
    }
}

/// Escape a value for a double-quoted attribute.
pub fn escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
}

/// The attribute's whole span, name to the closing quote.
fn attr_span(src: &str, a: &crate::tree::Attr) -> Range<usize> {
    let end = match &a.value_range {
        Some(v) => {
            let quoted = v.start > 0 && matches!(src.as_bytes()[v.start - 1], b'"' | b'\'');
            if quoted { v.end + 1 } else { v.end }
        }
        None => a.name_range.end,
    };
    a.name_range.start..end
}

fn valid_attr_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == ':')
}

/// Set (or with `None` remove) one attribute. Returns `Ok(None)` when nothing changes.
pub fn set_attr(
    doc: &Document,
    id: ElementId,
    name: &str,
    value: Option<&str>,
) -> Result<Option<Patch>, PatchError> {
    let el = element(doc, id)?;
    if !el.confident || !doc.is_selectable(el) {
        return Err(PatchError::NotStructural(id));
    }
    let name = name.to_ascii_lowercase();
    if !valid_attr_name(&name) {
        return Err(PatchError::Invalid(format!("attribute name {name:?}")));
    }
    let src = doc.source();
    let existing = el.attrs.iter().find(|a| a.name == name);
    match (existing, value) {
        (None, None) => Ok(None),
        (Some(a), Some(v)) => {
            if a.value.as_deref().map(decode_entities).as_deref() == Some(v) {
                return Ok(None);
            }
            Ok(Some(patch(
                doc,
                attr_span(src, a),
                format!("{name}=\"{}\"", escape_attr(v)),
            )))
        }
        (None, Some(v)) => Ok(Some(patch(
            doc,
            el.attr_insert_at..el.attr_insert_at,
            format!(" {name}=\"{}\"", escape_attr(v)),
        ))),
        (Some(a), None) => {
            let span = attr_span(src, a);
            // Take the whitespace before it too.
            let start = src[..span.start].trim_end().len();
            Ok(Some(patch(doc, start..span.end, String::new())))
        }
    }
}

/// Split a `style` attribute into (property, value) pairs, ignoring `;` inside
/// parentheses and quotes.
pub fn parse_declarations(style: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut start = 0;
    let mut push = |part: &str| {
        if let Some((p, v)) = part.split_once(':') {
            let (p, v) = (p.trim(), v.trim());
            if !p.is_empty() {
                out.push((p.to_ascii_lowercase(), v.to_string()));
            }
        }
    };
    for (i, c) in style.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => depth -= 1,
            (None, ';') if depth <= 0 => {
                push(&style[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    push(&style[start..]);
    out
}

/// Property names and values the style editors accept: no way to break out of
/// a declaration, a rule or an attribute.
pub fn check_declaration(prop: &str, value: Option<&str>) -> Result<(), PatchError> {
    let ok_prop = !prop.is_empty()
        && prop.len() <= 64
        && prop
            .trim_start_matches("--")
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && prop
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c == '-');
    if !ok_prop {
        return Err(PatchError::Invalid(format!("CSS property {prop:?}")));
    }
    if let Some(v) = value
        && (v.trim().is_empty()
            || v.len() > 400
            || v.contains(['{', '}', ';', '<', '>', '\n', '\r']))
    {
        return Err(PatchError::Invalid(format!("CSS value {v:?}")));
    }
    Ok(())
}

/// Set (or remove) one property in the element's `style` attribute. Only that
/// attribute changes; it is written back as `a: b; c: d`.
pub fn set_inline_style(
    doc: &Document,
    id: ElementId,
    prop: &str,
    value: Option<&str>,
) -> Result<Option<Patch>, PatchError> {
    check_declaration(prop, value)?;
    let el = element(doc, id)?;
    let current = el
        .attr("style")
        .and_then(|a| a.value.as_deref())
        .map(decode_entities)
        .unwrap_or_default();
    let mut decls = parse_declarations(&current);
    let value = value.map(str::trim);
    let at = decls.iter().rposition(|(p, _)| p == prop);
    match (at, value) {
        (Some(i), Some(v)) if decls[i].1 == v => return Ok(None),
        (Some(i), Some(v)) => {
            decls[i].1 = v.to_string();
            // An earlier duplicate would be dead code; drop it.
            decls.retain_with_index(|j, (p, _)| j == i || p != prop);
        }
        (None, Some(v)) => decls.push((prop.to_string(), v.to_string())),
        (Some(_), None) => decls.retain(|(p, _)| p != prop),
        (None, None) => return Ok(None),
    }
    let style = decls
        .iter()
        .map(|(p, v)| format!("{p}: {v}"))
        .collect::<Vec<_>>()
        .join("; ");
    set_attr(
        doc,
        id,
        "style",
        (!style.is_empty()).then_some(style.as_str()),
    )
}

trait RetainWithIndex<T> {
    fn retain_with_index(&mut self, f: impl FnMut(usize, &T) -> bool);
}

impl<T> RetainWithIndex<T> for Vec<T> {
    fn retain_with_index(&mut self, mut f: impl FnMut(usize, &T) -> bool) {
        let mut i = 0;
        self.retain(|x| {
            let keep = f(i, x);
            i += 1;
            keep
        });
    }
}

/// The element's extent widened to whole lines when it sits alone on them:
/// (range, indent before it).
fn line_block<'a>(src: &'a str, outer: &Range<usize>) -> (Option<Range<usize>>, &'a str) {
    let line_start = src[..outer.start].rfind('\n').map_or(0, |i| i + 1);
    let before = &src[line_start..outer.start];
    let rest = &src[outer.end..];
    let line_end = rest.find('\n').map_or(src.len(), |i| outer.end + i);
    let after = &src[outer.end..line_end];
    if before.trim().is_empty() && after.trim().is_empty() {
        let end = if line_end < src.len() {
            line_end + 1
        } else {
            line_end
        };
        (Some(line_start..end), before)
    } else {
        (None, before)
    }
}

/// Remove the element. When it has lines of its own, those lines go too.
pub fn delete_element(doc: &Document, id: ElementId) -> Result<Patch, PatchError> {
    let el = structural_element(doc, id)?;
    let outer = el.outer();
    let range = line_block(doc.source(), &outer).0.unwrap_or(outer);
    Ok(patch(doc, range, String::new()))
}

/// Insert a copy right after the element (on a new line with the same indent
/// when it has lines of its own). The copy's own `id` attribute is left out, so
/// the page keeps unique ids. Returns the patch and where the copy starts.
pub fn duplicate_element(doc: &Document, id: ElementId) -> Result<(Patch, usize), PatchError> {
    let el = structural_element(doc, id)?;
    let src = doc.source();
    let outer = el.outer();
    let mut copy = src[outer.clone()].to_string();
    if let Some(a) = el.attr("id") {
        let span = attr_span(src, a);
        let start = src[..span.start].trim_end().len();
        copy.replace_range(start - outer.start..span.end - outer.start, "");
    }
    let (block, indent) = line_block(src, &outer);
    let (prefix, at) = if block.is_some() {
        (format!("\n{indent}"), outer.end)
    } else {
        (String::new(), outer.end)
    };
    let copy_start = at + prefix.len();
    Ok((patch(doc, at..at, format!("{prefix}{copy}")), copy_start))
}

/// The previous or next sibling element.
fn sibling(doc: &Document, el: &Element, up: bool) -> Option<ElementId> {
    let list = match el.parent {
        Some(p) => &doc.get(p)?.children,
        None => doc.roots(),
    };
    let i = list.iter().position(|&c| c == el.id)?;
    if up {
        i.checked_sub(1).map(|j| list[j])
    } else {
        list.get(i + 1).copied()
    }
}

/// Swap the element with its previous (`up`) or next sibling element; the text
/// between them stays where it is. Returns the patch and where the moved
/// element starts afterwards.
pub fn move_element(doc: &Document, id: ElementId, up: bool) -> Result<(Patch, usize), PatchError> {
    let el = structural_element(doc, id)?;
    let other_id = sibling(doc, el, up).ok_or(PatchError::NoSibling(id))?;
    let other = structural_element(doc, other_id).map_err(|_| PatchError::NoSibling(id))?;
    let src = doc.source();
    let (first, second) = if up { (other, el) } else { (el, other) };
    let (a, b) = (first.outer(), second.outer());
    let between = &src[a.end..b.start];
    let replacement = format!("{}{between}{}", &src[b.clone()], &src[a.clone()]);
    let moved_start = if up {
        a.start
    } else {
        a.start + (b.end - b.start) + between.len()
    };
    Ok((patch(doc, a.start..b.end, replacement), moved_start))
}

/// The element that starts at a byte offset (after a structural edit).
pub fn element_at(doc: &Document, start: usize) -> Option<ElementId> {
    doc.elements()
        .iter()
        .find(|e| e.start_tag.start == start)
        .map(|e| e.id)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::apply_patch;

    const PAGE: &str = "<main>\n  <ul class=\"list\">\n    <li id=\"one\">One</li>\n    <li>Two</li>\n    <li>Three <b>!</b></li>\n  </ul>\n  <p>Hi <a href=\"a.html\" class=x>link</a> <img src=a.png></p>\n  <p>Open\n</main>\n";

    fn find(doc: &Document, tag: &str, nth: usize) -> ElementId {
        doc.elements()
            .iter()
            .filter(|e| e.tag == tag)
            .nth(nth)
            .unwrap()
            .id
    }

    fn run(p: Patch) -> String {
        apply_patch(PAGE, &p).unwrap()
    }

    #[test]
    fn attributes_change_in_place() {
        let doc = Document::parse(PAGE);
        let a = find(&doc, "a", 0);
        assert_eq!(
            run(set_attr(&doc, a, "href", Some("b \"c\".html"))
                .unwrap()
                .unwrap()),
            PAGE.replace("href=\"a.html\"", "href=\"b &quot;c&quot;.html\"")
        );
        assert_eq!(set_attr(&doc, a, "href", Some("a.html")).unwrap(), None);
        let img = find(&doc, "img", 0);
        assert_eq!(
            run(set_attr(&doc, img, "src", Some("b.png")).unwrap().unwrap()),
            PAGE.replace("src=a.png", "src=\"b.png\"")
        );
        assert_eq!(
            run(set_attr(&doc, img, "alt", Some("A")).unwrap().unwrap()),
            PAGE.replace("src=a.png>", "src=a.png alt=\"A\">")
        );
        assert_eq!(
            run(set_attr(&doc, a, "class", None).unwrap().unwrap()),
            PAGE.replace(" class=x", "")
        );
        assert!(set_attr(&doc, a, "on click", Some("x")).is_err());
    }

    #[test]
    fn inline_styles_keep_other_declarations() {
        let src = "<div style=\"color: red; background: url('a;b.png')\">x</div>";
        let doc = Document::parse(src);
        let p = set_inline_style(&doc, 0, "padding", Some("8px"))
            .unwrap()
            .unwrap();
        assert_eq!(
            apply_patch(src, &p).unwrap(),
            "<div style=\"color: red; background: url('a;b.png'); padding: 8px\">x</div>"
        );
        let p = set_inline_style(&doc, 0, "color", Some("var(--color-text)"))
            .unwrap()
            .unwrap();
        assert_eq!(
            apply_patch(src, &p).unwrap(),
            "<div style=\"color: var(--color-text); background: url('a;b.png')\">x</div>"
        );
        assert_eq!(
            set_inline_style(&doc, 0, "color", Some("red")).unwrap(),
            None
        );
        let p = set_inline_style(&doc, 0, "background", None)
            .unwrap()
            .unwrap();
        assert_eq!(
            apply_patch(src, &p).unwrap(),
            "<div style=\"color: red\">x</div>"
        );
        assert!(set_inline_style(&doc, 0, "color", Some("red; x: y")).is_err());

        let bare = "<p>x</p>";
        let doc = Document::parse(bare);
        let p = set_inline_style(&doc, 0, "font-size", Some("18px"))
            .unwrap()
            .unwrap();
        assert_eq!(
            apply_patch(bare, &p).unwrap(),
            "<p style=\"font-size: 18px\">x</p>"
        );
    }

    #[test]
    fn delete_takes_whole_lines() {
        let doc = Document::parse(PAGE);
        assert_eq!(
            run(delete_element(&doc, find(&doc, "li", 1)).unwrap()),
            PAGE.replace("    <li>Two</li>\n", "")
        );
        assert_eq!(
            run(delete_element(&doc, find(&doc, "img", 0)).unwrap()),
            PAGE.replace("<img src=a.png>", "")
        );
        // An implied end: where it stops isn't certain.
        let open = find(&doc, "p", 1);
        assert_eq!(
            delete_element(&doc, open),
            Err(PatchError::NotStructural(open))
        );
    }

    #[test]
    fn duplicate_copies_without_the_html_id() {
        let doc = Document::parse(PAGE);
        let (p, at) = duplicate_element(&doc, find(&doc, "li", 0)).unwrap();
        let out = run(p);
        assert_eq!(
            out,
            PAGE.replace(
                "    <li id=\"one\">One</li>\n",
                "    <li id=\"one\">One</li>\n    <li>One</li>\n"
            )
        );
        let after = Document::parse(out.clone());
        let copy = element_at(&after, at).unwrap();
        assert_eq!(&out[after.get(copy).unwrap().outer()], "<li>One</li>");

        let (p, _) = duplicate_element(&doc, find(&doc, "a", 0)).unwrap();
        assert!(run(p).contains("link</a><a href=\"a.html\" class=x>link</a> <img"));
    }

    #[test]
    fn move_swaps_with_a_sibling() {
        let doc = Document::parse(PAGE);
        let two = find(&doc, "li", 1);
        let (p, at) = move_element(&doc, two, true).unwrap();
        let out = run(p);
        assert_eq!(
            out,
            PAGE.replace(
                "<li id=\"one\">One</li>\n    <li>Two</li>",
                "<li>Two</li>\n    <li id=\"one\">One</li>"
            )
        );
        let after = Document::parse(out.clone());
        assert_eq!(
            &out[after.get(element_at(&after, at).unwrap()).unwrap().outer()],
            "<li>Two</li>"
        );

        let (p, at) = move_element(&doc, two, false).unwrap();
        let out = run(p);
        assert!(out.contains("<li>Three <b>!</b></li>\n    <li>Two</li>"));
        let after = Document::parse(out.clone());
        assert_eq!(
            &out[after.get(element_at(&after, at).unwrap()).unwrap().outer()],
            "<li>Two</li>"
        );

        let one = find(&doc, "li", 0);
        assert_eq!(
            move_element(&doc, one, true),
            Err(PatchError::NoSibling(one))
        );
    }

    proptest! {
        /// Structural edits leave every byte outside their range untouched and
        /// keep the rest of the tree's elements.
        #[test]
        fn structural_edits_are_local(which in 0usize..6, op in 0u8..4) {
            let doc = Document::parse(PAGE);
            let ids: Vec<_> = doc.elements().iter().filter(|e| structural(&doc, e)).map(|e| e.id).collect();
            let id = ids[which % ids.len()];
            let p = match op {
                0 => Some(delete_element(&doc, id).unwrap()),
                1 => Some(duplicate_element(&doc, id).unwrap().0),
                2 => move_element(&doc, id, true).ok().map(|x| x.0),
                _ => move_element(&doc, id, false).ok().map(|x| x.0),
            };
            if let Some(p) = p {
                let out = run(p.clone());
                prop_assert_eq!(&out[..p.range.start], &PAGE[..p.range.start]);
                let tail = PAGE.len() - p.range.end;
                prop_assert_eq!(&out[out.len() - tail..], &PAGE[p.range.end..]);
                let after = Document::parse(out);
                let n = doc.elements().len() as i64;
                let m = after.elements().len() as i64;
                let size = doc.elements().iter().filter(|e| {
                    let o = doc.get(id).unwrap().outer();
                    e.start_tag.start >= o.start && e.start_tag.start < o.end
                }).count() as i64;
                match op {
                    0 => prop_assert_eq!(m, n - size),
                    1 => prop_assert_eq!(m, n + size),
                    _ => prop_assert_eq!(m, n),
                }
            }
        }
    }
}
