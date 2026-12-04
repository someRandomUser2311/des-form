//! Anchors: several signals that find an element again after the file changed
//! (requirements CM-6). Element ids are positions in document order, so they
//! shift whenever an element is added or removed before them; an anchor keeps
//! what the element looked like (tag, classes, id attribute, start tag, text)
//! and where it was (its ancestors and its place among similar siblings).

use serde::{Deserialize, Serialize};

use crate::entities::decode_entities;
use crate::tree::{Document, Element, ElementId};

/// Longest start tag and text kept in an anchor.
const MAX_OPEN: usize = 300;
const MAX_TEXT: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Anchor {
    pub tag: String,
    pub classes: Vec<String>,
    /// The element's own `id` attribute, if any.
    #[serde(default)]
    pub id_attr: Option<String>,
    /// The start tag as written (cut at 300 bytes).
    pub open: String,
    /// Visible text, whitespace collapsed (cut at 200 characters).
    pub text: String,
    /// Ancestors from the root down, as `tag.class.class`.
    pub parents: Vec<String>,
    /// Its place (0-based) among siblings with the same tag and classes, and how many there are.
    pub nth: u32,
    pub of: u32,
}

/// `tag.class.class`.
pub fn signature(el: &Element) -> String {
    let mut s = el.tag.clone();
    for c in el.classes() {
        s.push('.');
        s.push_str(c);
    }
    s
}

fn cut(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

/// The element's text with tags removed, entities decoded and whitespace collapsed.
pub fn element_text(doc: &Document, id: ElementId) -> String {
    let Some(el) = doc.get(id) else {
        return String::new();
    };
    let Some(content) = el.content.clone() else {
        return String::new();
    };
    let src = &doc.source()[content];
    let mut plain = String::with_capacity(src.len().min(4096));
    let mut in_tag = false;
    for ch in src.chars() {
        match ch {
            '<' => {
                in_tag = true;
                plain.push(' ');
            }
            '>' if in_tag => in_tag = false,
            _ if !in_tag => plain.push(ch),
            _ => {}
        }
        if plain.len() > 8 * MAX_TEXT {
            break;
        }
    }
    let decoded = decode_entities(&plain);
    let collapsed = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    cut(&collapsed, MAX_TEXT)
}

/// Ancestors of `id` from the root down, as signatures.
pub fn parent_chain(doc: &Document, id: ElementId) -> Vec<String> {
    let mut chain = vec![];
    let mut cur = doc.get(id).and_then(|e| e.parent);
    while let Some(p) = cur.and_then(|p| doc.get(p)) {
        chain.push(signature(p));
        cur = p.parent;
    }
    chain.reverse();
    chain
}

/// Siblings of `el` (itself included) that share its signature, in order.
fn same_siblings(doc: &Document, el: &Element) -> Vec<ElementId> {
    let sig = signature(el);
    let list: &[ElementId] = match el.parent.and_then(|p| doc.get(p)) {
        Some(p) => &p.children,
        None => doc.roots(),
    };
    list.iter()
        .copied()
        .filter(|&s| doc.get(s).is_some_and(|e| signature(e) == sig))
        .collect()
}

pub fn anchor_of(doc: &Document, id: ElementId) -> Option<Anchor> {
    let el = doc.get(id)?;
    let sibs = same_siblings(doc, el);
    let open = &doc.source()[el.start_tag.clone()];
    let open = if open.len() > MAX_OPEN {
        let mut end = MAX_OPEN;
        while !open.is_char_boundary(end) {
            end -= 1;
        }
        &open[..end]
    } else {
        open
    };
    Some(Anchor {
        tag: el.tag.clone(),
        classes: el.classes().iter().map(|c| c.to_string()).collect(),
        id_attr: el.attr("id").and_then(|a| a.value.clone()),
        open: open.to_string(),
        text: element_text(doc, id),
        parents: parent_chain(doc, id),
        nth: sibs.iter().position(|&s| s == id).unwrap_or(0) as u32,
        of: sibs.len() as u32,
    })
}

/// How alike two texts are: shared words over all words (0..=1).
fn similarity(a: &str, b: &str) -> f32 {
    let wa: std::collections::HashSet<&str> = a.split(' ').filter(|w| !w.is_empty()).collect();
    let wb: std::collections::HashSet<&str> = b.split(' ').filter(|w| !w.is_empty()).collect();
    if wa.is_empty() && wb.is_empty() {
        return 1.0;
    }
    let shared = wa.intersection(&wb).count() as f32;
    shared / wa.union(&wb).count().max(1) as f32
}

/// Where the anchored element is now, if it still exists.
///
/// An element whose text was rewritten is still found when it sits in the same
/// place among the same number of similar siblings; one that was removed is not
/// mistaken for the sibling that moved into its place (their count changed).
pub fn find_anchor(doc: &Document, a: &Anchor) -> Option<ElementId> {
    let mut best: Option<(i32, ElementId)> = None;
    for el in doc.elements() {
        if el.tag != a.tag || !doc.is_selectable(el) {
            continue;
        }
        let id_attr = el.attr("id").and_then(|x| x.value.as_deref());
        let id_match = a.id_attr.is_some() && id_attr == a.id_attr.as_deref();
        if a.id_attr.is_some() && id_attr.is_some() && !id_match {
            continue;
        }
        let text = element_text(doc, el.id);
        let text_exact = text == a.text;
        let text_sim = similarity(&text, &a.text);
        let open_exact = doc.source()[el.start_tag.clone()].starts_with(&a.open);
        let classes: Vec<&str> = el.classes();
        let classes_same =
            classes.len() == a.classes.len() && classes.iter().zip(&a.classes).all(|(x, y)| x == y);
        let parents_same = parent_chain(doc, el.id) == a.parents;
        let sibs = same_siblings(doc, el);
        let nth = sibs.iter().position(|&s| s == el.id).unwrap_or(0) as u32;
        let slot_same = nth == a.nth && sibs.len() as u32 == a.of;

        let mut score = 0;
        if id_match {
            score += 100;
        }
        if text_exact && !a.text.is_empty() {
            score += 60;
        } else if !a.text.is_empty() && text_sim >= 0.5 {
            score += 30;
        }
        if open_exact {
            score += 25;
        } else if classes_same {
            score += 15;
        }
        if parents_same {
            score += 20;
        }
        if slot_same {
            score += 15;
        } else if nth == a.nth {
            score += 3;
        }
        // Text matches, or the element has an id, or it is in exactly the same
        // place (its text was rewritten), or it never had text to go by.
        let text_ok = (text_exact || text_sim >= 0.5) && !a.text.is_empty();
        let same_place = slot_same && parents_same && (open_exact || classes_same);
        let accepted = id_match || text_ok || same_place;
        if !accepted || score < 45 {
            continue;
        }
        if best.is_none_or(|(s, _)| score > s) {
            best = Some((score, el.id));
        }
    }
    best.map(|(_, id)| id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<body>
  <h1 class="title">Notes that stay out of your way</h1>
  <section class="cards">
    <article class="card"><h2>Fast capture</h2></article>
    <article class="card"><h2>Calm search</h2></article>
    <article class="card"><h2>Yours</h2></article>
  </section>
  <p id="cta">Start free</p>
</body>"#;

    fn find(src: &str, a: &Anchor) -> Option<String> {
        let doc = Document::parse(src);
        find_anchor(&doc, a).map(|id| element_text(&doc, id))
    }

    fn anchor(text_of: &str, tag: &str) -> Anchor {
        let doc = Document::parse(PAGE);
        let el = doc
            .elements()
            .iter()
            .find(|e| e.tag == tag && element_text(&doc, e.id) == text_of)
            .unwrap();
        anchor_of(&doc, el.id).unwrap()
    }

    #[test]
    fn records_the_signals() {
        let a = anchor("Calm search", "article");
        assert_eq!(a.parents, ["body", "section.cards"]);
        assert_eq!((a.nth, a.of), (1, 3));
        assert_eq!(a.open, r#"<article class="card">"#);
        assert_eq!(a.classes, ["card"]);
    }

    #[test]
    fn follows_the_element_through_edits() {
        let card = anchor("Calm search", "article");
        // Something added before it: its id changes, the anchor still finds it.
        let moved = PAGE.replace("<section", "<p>New intro</p>\n  <section");
        assert_eq!(find(&moved, &card).as_deref(), Some("Calm search"));
        // Its text was rewritten in place.
        let title = anchor("Notes that stay out of your way", "h1");
        let rewritten = PAGE.replace(
            "Notes that stay out of your way",
            "Field notes that survive rain",
        );
        assert_eq!(
            find(&rewritten, &title).as_deref(),
            Some("Field notes that survive rain")
        );
        // Reordered.
        let swapped = PAGE.replace(
            "<article class=\"card\"><h2>Fast capture</h2></article>\n    <article class=\"card\"><h2>Calm search</h2></article>",
            "<article class=\"card\"><h2>Calm search</h2></article>\n    <article class=\"card\"><h2>Fast capture</h2></article>",
        );
        assert_eq!(find(&swapped, &card).as_deref(), Some("Calm search"));
        // By id attribute, even with new text and a new place.
        let cta = anchor("Start free", "p");
        let changed = PAGE
            .replace(r#"<p id="cta">Start free</p>"#, "")
            .replace("<body>", r#"<body><p id="cta" class="big">Try it now</p>"#);
        assert_eq!(find(&changed, &cta).as_deref(), Some("Try it now"));
    }

    #[test]
    fn a_removed_element_is_not_found() {
        let first = anchor("Fast capture", "article");
        let removed = PAGE.replace(
            "<article class=\"card\"><h2>Fast capture</h2></article>\n    ",
            "",
        );
        assert_eq!(find(&removed, &first), None);
        let title = anchor("Notes that stay out of your way", "h1");
        assert_eq!(
            find(
                &PAGE.replace(
                    "<h1 class=\"title\">Notes that stay out of your way</h1>",
                    ""
                ),
                &title
            ),
            None
        );
    }
}
