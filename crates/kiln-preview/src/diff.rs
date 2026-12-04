//! Which elements changed between two versions of a page (History, HV-2): the
//! side-by-side view outlines them. Elements are matched by their source:
//! children are aligned by an LCS over their outer HTML, unmatched ones of the
//! same tag are paired and compared in turn, and the rest were added or removed.
//! Ids are the ones the preview injects (`data-od-id`), so the bridge can find
//! the elements in each version.

use kiln_sourcemap::{Document, ElementId};
use serde::Serialize;

use crate::element_attr_value;

/// Most marks returned for one side.
const MAX_MARKS: usize = 200;
/// Largest children LCS table; bigger lists are compared as a whole.
const MAX_LCS: usize = 250_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum MarkKind {
    Changed,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ElementMark {
    /// `data-od-id` in that version.
    pub id: String,
    pub kind: MarkKind,
    /// `tag.class`, for the outline's label.
    pub label: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ElementDiff {
    /// Changed or removed, in the older version.
    pub before: Vec<ElementMark>,
    /// Changed or added, in the newer version.
    pub after: Vec<ElementMark>,
}

struct Side<'a> {
    doc: &'a Document,
    marks: Vec<ElementMark>,
}

impl<'a> Side<'a> {
    fn outer(&self, id: ElementId) -> &'a str {
        let doc = self.doc;
        let el = doc.get(id).expect("element");
        &doc.source()[el.outer()]
    }

    /// The element's own tag and text, without its children: what changes
    /// when the element itself changes, but not when a child comes, goes or changes.
    fn skeleton(&self, id: ElementId) -> String {
        let el = self.doc.get(id).expect("element");
        let src = self.doc.source();
        let outer = el.outer();
        let mut out = String::new();
        let mut at = outer.start;
        let mut push = |text: &str| {
            let t = text.trim();
            if !t.is_empty() {
                out.push_str(t);
                out.push('\u{0}');
            }
        };
        for &c in &el.children {
            let r = self.doc.get(c).expect("child").outer();
            push(&src[at..r.start]);
            at = r.end;
        }
        push(&src[at..outer.end]);
        out
    }

    fn tag(&self, id: ElementId) -> &'a str {
        let doc = self.doc;
        &doc.get(id).expect("element").tag
    }

    fn mark(&mut self, id: ElementId, kind: MarkKind) {
        if self.marks.len() >= MAX_MARKS {
            return;
        }
        let el = self.doc.get(id).expect("element");
        if !self.doc.is_selectable(el) {
            // e.g. <head>: outline what's inside instead.
            for c in el.children.clone() {
                self.mark(c, kind);
            }
            return;
        }
        let classes = el.classes();
        let label = match classes.first() {
            Some(c) => format!("{}.{c}", el.tag),
            None => el.tag.clone(),
        };
        self.marks.push(ElementMark {
            id: element_attr_value(id),
            kind,
            label,
        });
    }
}

/// Elements that differ between `before` and `after` (two versions of one HTML file).
pub fn changed_elements(before: &str, after: &str) -> ElementDiff {
    if before == after {
        return ElementDiff::default();
    }
    let (da, db) = (Document::parse(before), Document::parse(after));
    let mut a = Side {
        doc: &da,
        marks: vec![],
    };
    let mut b = Side {
        doc: &db,
        marks: vec![],
    };
    let (ra, rb) = (da.roots().to_vec(), db.roots().to_vec());
    align(&mut a, &mut b, &ra, &rb);
    ElementDiff {
        before: a.marks,
        after: b.marks,
    }
}

fn compare(a: &mut Side, b: &mut Side, x: ElementId, y: ElementId) {
    if a.outer(x) == b.outer(y) {
        return;
    }
    if a.skeleton(x) != b.skeleton(y) {
        a.mark(x, MarkKind::Changed);
        b.mark(y, MarkKind::Changed);
        return;
    }
    let (cx, cy) = (
        a.doc.get(x).expect("element").children.clone(),
        b.doc.get(y).expect("element").children.clone(),
    );
    align(a, b, &cx, &cy);
}

/// Align two lists of siblings and compare what moved, changed, came or went.
fn align(a: &mut Side, b: &mut Side, xs: &[ElementId], ys: &[ElementId]) {
    let (n, m) = (xs.len(), ys.len());
    if n.saturating_mul(m) > MAX_LCS {
        for &x in xs {
            a.mark(x, MarkKind::Changed);
        }
        for &y in ys {
            b.mark(y, MarkKind::Changed);
        }
        return;
    }
    let ka: Vec<&str> = xs.iter().map(|&x| a.outer(x)).collect();
    let kb: Vec<&str> = ys.iter().map(|&y| b.outer(y)).collect();
    // dp[i][j]: LCS length of ka[i..] and kb[j..].
    let mut dp = vec![0u32; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[at(i, j)] = if ka[i] == kb[j] {
                dp[at(i + 1, j + 1)] + 1
            } else {
                dp[at(i + 1, j)].max(dp[at(i, j + 1)])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let (mut gone, mut came): (Vec<ElementId>, Vec<ElementId>) = (vec![], vec![]);
    while i < n || j < m {
        if i < n && j < m && ka[i] == kb[j] {
            settle(a, b, &mut gone, &mut came);
            i += 1;
            j += 1;
        } else if j >= m || (i < n && dp[at(i + 1, j)] >= dp[at(i, j + 1)]) {
            gone.push(xs[i]);
            i += 1;
        } else {
            came.push(ys[j]);
            j += 1;
        }
    }
    settle(a, b, &mut gone, &mut came);
}

/// Between two matched siblings: pair removed and added elements of the same
/// tag (in order) and compare them; the rest were removed or added.
fn settle(a: &mut Side, b: &mut Side, gone: &mut Vec<ElementId>, came: &mut Vec<ElementId>) {
    let mut used = vec![false; came.len()];
    for &x in gone.iter() {
        let pair = came
            .iter()
            .enumerate()
            .find(|(k, y)| !used[*k] && b.tag(**y) == a.tag(x))
            .map(|(k, _)| k);
        match pair {
            Some(k) => {
                used[k] = true;
                compare(a, b, x, came[k]);
            }
            None => a.mark(x, MarkKind::Removed),
        }
    }
    for (k, &y) in came.iter().enumerate() {
        if !used[k] {
            b.mark(y, MarkKind::Added);
        }
    }
    gone.clear();
    came.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(marks: &[ElementMark]) -> Vec<(String, MarkKind)> {
        marks.iter().map(|m| (m.label.clone(), m.kind)).collect()
    }

    const PAGE: &str = "<!doctype html><html><head><title>x</title></head><body>\
<header class=\"hero\"><h1>Hello</h1><p class=\"lede\">Sub</p><a class=\"btn\">Go</a></header>\
<section class=\"features\"><article>One</article><article>Two</article></section></body></html>";

    #[test]
    fn identical_pages_have_no_marks() {
        assert_eq!(changed_elements(PAGE, PAGE), ElementDiff::default());
    }

    #[test]
    fn text_change_marks_only_that_element() {
        let after = PAGE.replace("<h1>Hello</h1>", "<h1>Hi there</h1>");
        let d = changed_elements(PAGE, &after);
        assert_eq!(ids(&d.before), vec![("h1".into(), MarkKind::Changed)]);
        assert_eq!(ids(&d.after), vec![("h1".into(), MarkKind::Changed)]);
    }

    #[test]
    fn attribute_change_marks_the_element() {
        let after = PAGE.replace("class=\"btn\"", "class=\"btn primary\"");
        let d = changed_elements(PAGE, &after);
        assert_eq!(ids(&d.after), vec![("a.btn".into(), MarkKind::Changed)]);
    }

    #[test]
    fn added_and_removed_sections() {
        let after = PAGE.replace(
            "</header>",
            "</header><section class=\"proof\"><p>Trusted</p></section>",
        );
        let d = changed_elements(PAGE, &after);
        assert!(d.before.is_empty());
        assert_eq!(
            ids(&d.after),
            vec![("section.proof".into(), MarkKind::Added)]
        );
        let back = changed_elements(&after, PAGE);
        assert_eq!(
            ids(&back.before),
            vec![("section.proof".into(), MarkKind::Removed)]
        );
        assert!(back.after.is_empty());
    }

    #[test]
    fn ids_match_the_injected_ones() {
        let after = PAGE.replace("<p class=\"lede\">Sub</p>", "<p class=\"lede\">New sub</p>");
        let d = changed_elements(PAGE, &after);
        let served = crate::inject_html(&after, "index.html");
        let id = &d.after[0].id;
        assert!(served.contains(&format!("data-od-id=\"{id}\" class=\"lede\">New sub")));
    }

    #[test]
    fn a_removed_child_among_many() {
        let after = PAGE.replace("<article>One</article>", "");
        let d = changed_elements(PAGE, &after);
        assert_eq!(ids(&d.before), vec![("article".into(), MarkKind::Removed)]);
        assert!(d.after.is_empty());
    }
}
