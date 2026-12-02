//! Tree building: turns tags into an element tree with byte ranges, applying the
//! implied end tags browsers apply. Elements the browser creates on its own
//! (an implied `<tbody>`, for example) are not in the source and so are not here;
//! the preview treats those as runtime-only nodes.

use std::ops::Range;

use serde::Serialize;

use crate::scan::{Token, Tokenizer};

/// Index of an element in document order. Stable while the tag structure is unchanged.
pub type ElementId = u32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Attr {
    /// Lowercased name.
    pub name: String,
    /// Raw (undecoded) value; `None` for a bare attribute like `disabled`.
    pub value: Option<String>,
    #[serde(skip)]
    pub name_range: Range<usize>,
    #[serde(skip)]
    pub value_range: Option<Range<usize>>,
}

/// How an element's content ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Closure {
    /// A matching end tag in the source.
    Explicit,
    /// Closed implicitly by a following tag (e.g. `<p>` before another `<p>`), as browsers do.
    Implied,
    /// A void element (`<img>`, `<br>`, ...) with no content.
    Void,
    /// `<x/>` inside SVG or MathML.
    SelfClosing,
    /// Still open at the end of the file.
    Eof,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Element {
    pub id: ElementId,
    /// Lowercased tag name.
    pub tag: String,
    pub attrs: Vec<Attr>,
    /// The start tag, `<` .. one past `>`.
    pub start_tag: Range<usize>,
    /// Where extra attributes can be inserted (before `>` or the `/` of `/>`).
    pub attr_insert_at: usize,
    /// Between the start tag and the end tag (or the tag that implied the end).
    pub content: Option<Range<usize>>,
    pub end_tag: Option<Range<usize>>,
    pub closure: Closure,
    pub parent: Option<ElementId>,
    pub children: Vec<ElementId>,
    /// 1-based line and column (in characters) of the start tag.
    pub line: u32,
    pub col: u32,
    /// False when the browser may build a different tree here (mis-nested tags).
    /// Structural edits must not target low-confidence elements.
    pub confident: bool,
    /// Inside `<head>` (or the head itself / `<html>`): not selectable in the preview.
    pub in_head: bool,
}

impl Element {
    pub fn attr(&self, name: &str) -> Option<&Attr> {
        self.attrs.iter().find(|a| a.name == name)
    }

    pub fn classes(&self) -> Vec<&str> {
        self.attr("class")
            .and_then(|a| a.value.as_deref())
            .map(|v| v.split_ascii_whitespace().collect())
            .unwrap_or_default()
    }

    /// The whole element in the source, start tag to end tag.
    pub fn outer(&self) -> Range<usize> {
        let end = self
            .end_tag
            .as_ref()
            .map(|r| r.end)
            .or(self.content.as_ref().map(|r| r.end))
            .unwrap_or(self.start_tag.end);
        self.start_tag.start..end
    }
}

fn line_col_in(src: &str, line_starts: &[usize], offset: usize) -> (u32, u32) {
    let line = line_starts.partition_point(|&s| s <= offset) - 1;
    let start = line_starts[line];
    let col = src[start..offset].chars().count();
    (line as u32 + 1, col as u32 + 1)
}

#[derive(Debug, Clone)]
pub struct Document {
    src: String,
    elements: Vec<Element>,
    roots: Vec<ElementId>,
    line_starts: Vec<usize>,
}

const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

/// Start tags that close an open `<p>` (WHATWG "close a p element").
const CLOSES_P: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "center",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "hr",
    "li",
    "main",
    "menu",
    "nav",
    "ol",
    "p",
    "pre",
    "search",
    "section",
    "summary",
    "table",
    "ul",
    "dd",
    "dt",
    "listing",
    "plaintext",
    "xmp",
];

/// Elements that bound "scope" when looking for an open element to close.
const SCOPE: &[&str] = &[
    "applet", "caption", "html", "table", "td", "th", "marquee", "object", "template", "svg",
    "math",
];

/// Elements whose end tag browsers may legitimately leave out.
const OPTIONAL_END: &[&str] = &[
    "p", "li", "dt", "dd", "option", "optgroup", "rb", "rp", "rt", "rtc", "tr", "td", "th",
    "thead", "tbody", "tfoot", "colgroup", "caption", "body", "html", "head",
];

impl Document {
    pub fn parse(src: impl Into<String>) -> Self {
        let src = src.into();
        let line_starts = std::iter::once(0)
            .chain(
                src.bytes()
                    .enumerate()
                    .filter(|&(_, b)| b == b'\n')
                    .map(|(i, _)| i + 1),
            )
            .collect();
        let mut doc = Document {
            src,
            elements: Vec::new(),
            roots: Vec::new(),
            line_starts,
        };
        doc.build();
        doc
    }

    pub fn source(&self) -> &str {
        &self.src
    }

    pub fn elements(&self) -> &[Element] {
        &self.elements
    }

    pub fn roots(&self) -> &[ElementId] {
        &self.roots
    }

    pub fn get(&self, id: ElementId) -> Option<&Element> {
        self.elements.get(id as usize)
    }

    pub fn hash(&self) -> String {
        crate::doc_hash(&self.src)
    }

    /// 1-based (line, column in characters) for a byte offset.
    pub fn line_col(&self, offset: usize) -> (u32, u32) {
        line_col_in(&self.src, &self.line_starts, offset)
    }

    /// Elements the preview can select (everything outside `<head>` except scripts and styles).
    pub fn is_selectable(&self, el: &Element) -> bool {
        !el.in_head
            && !matches!(
                el.tag.as_str(),
                "script" | "style" | "template" | "noscript" | "base"
            )
    }

    fn build(&mut self) {
        let src = std::mem::take(&mut self.src);
        let mut tokens = Tokenizer::new(&src);
        let mut stack: Vec<ElementId> = Vec::new();

        while let Some(tok) = tokens.next_token() {
            match tok {
                Token::StartTag {
                    name,
                    range,
                    attrs,
                    self_closing_slash,
                } => {
                    self.implied_closes(&mut stack, &name, range.start);
                    let parent = stack.last().copied();
                    let in_foreign = stack
                        .iter()
                        .any(|&i| matches!(self.elements[i as usize].tag.as_str(), "svg" | "math"))
                        || name == "svg"
                        || name == "math";
                    let in_head = name == "html"
                        || name == "head"
                        || stack
                            .iter()
                            .any(|&i| self.elements[i as usize].tag == "head");
                    let id = self.elements.len() as ElementId;
                    let line_col = line_col_in(&src, &self.line_starts, range.start);
                    let is_void = VOID.contains(&name.as_str());
                    let self_closes = self_closing_slash.is_some() && in_foreign;
                    let (content, closure) = if is_void {
                        (None, Closure::Void)
                    } else if self_closes {
                        (None, Closure::SelfClosing)
                    } else {
                        (Some(range.end..range.end), Closure::Eof)
                    };
                    let attr_insert_at = self_closing_slash.unwrap_or(range.end - 1);
                    self.elements.push(Element {
                        id,
                        tag: name.clone(),
                        attrs,
                        start_tag: range,
                        attr_insert_at,
                        content,
                        end_tag: None,
                        closure,
                        parent,
                        children: Vec::new(),
                        line: line_col.0,
                        col: line_col.1,
                        confident: true,
                        in_head,
                    });
                    match parent {
                        Some(p) => self.elements[p as usize].children.push(id),
                        None => self.roots.push(id),
                    }
                    if !is_void && !self_closes {
                        stack.push(id);
                    }
                }
                Token::EndTag { name, range } => {
                    if VOID.contains(&name.as_str()) {
                        continue; // `</br>` and friends: nothing to close
                    }
                    let Some(pos) = stack
                        .iter()
                        .rposition(|&i| self.elements[i as usize].tag == name)
                    else {
                        continue; // stray end tag, ignored by browsers too
                    };
                    // Everything above it ends here, implicitly.
                    while stack.len() > pos + 1 {
                        let top = stack.pop().unwrap();
                        let legit =
                            OPTIONAL_END.contains(&self.elements[top as usize].tag.as_str());
                        self.close(top, range.start, None, Closure::Implied);
                        if !legit {
                            self.elements[top as usize].confident = false;
                        }
                    }
                    let id = stack.pop().unwrap();
                    self.close(id, range.start, Some(range), Closure::Explicit);
                }
            }
        }
        let end = src.len();
        while let Some(id) = stack.pop() {
            let tag = self.elements[id as usize].tag.as_str();
            let legit = OPTIONAL_END.contains(&tag);
            self.close(id, end, None, Closure::Eof);
            if !legit {
                // Unclosed non-optional elements are fine for the browser, but our content
                // range may swallow trailing markup: keep text edits off them.
                self.elements[id as usize].confident = false;
            }
        }
        self.src = src;
    }

    fn close(
        &mut self,
        id: ElementId,
        content_end: usize,
        end_tag: Option<Range<usize>>,
        closure: Closure,
    ) {
        let el = &mut self.elements[id as usize];
        if let Some(content) = &mut el.content {
            content.end = content_end;
        }
        el.end_tag = end_tag;
        el.closure = closure;
    }

    /// Applies the end tags a new start tag implies, as browsers do.
    fn implied_closes(&mut self, stack: &mut Vec<ElementId>, name: &str, at: usize) {
        let tag_of = |els: &Vec<Element>, i: ElementId| els[i as usize].tag.clone();
        let close_to =
            |this: &mut Self, stack: &mut Vec<ElementId>, targets: &[&str], bounds: &[&str]| {
                let found = stack.iter().rposition(|&i| {
                    let t = tag_of(&this.elements, i);
                    targets.contains(&t.as_str())
                });
                let Some(pos) = found else { return };
                let blocked = stack[pos + 1..]
                    .iter()
                    .any(|&i| bounds.contains(&tag_of(&this.elements, i).as_str()));
                if blocked {
                    return;
                }
                while stack.len() > pos {
                    let top = stack.pop().unwrap();
                    this.close(top, at, None, Closure::Implied);
                }
            };

        if CLOSES_P.contains(&name) {
            let mut bounds = SCOPE.to_vec();
            bounds.push("button");
            close_to(self, stack, &["p"], &bounds);
        }
        match name {
            "li" => {
                let mut b = SCOPE.to_vec();
                b.extend(["ol", "ul"]);
                close_to(self, stack, &["li"], &b);
            }
            "dt" | "dd" => {
                let mut b = SCOPE.to_vec();
                b.push("dl");
                close_to(self, stack, &["dt", "dd"], &b);
            }
            "option" => {
                if stack
                    .last()
                    .is_some_and(|&i| self.elements[i as usize].tag == "option")
                {
                    let top = stack.pop().unwrap();
                    self.close(top, at, None, Closure::Implied);
                }
            }
            "optgroup" => close_to(
                self,
                stack,
                &["option", "optgroup"],
                &["select", "datalist"],
            ),
            "tr" => close_to(self, stack, &["tr"], &["table"]),
            "td" | "th" => close_to(self, stack, &["td", "th"], &["tr", "table"]),
            "thead" | "tbody" | "tfoot" => {
                close_to(self, stack, &["thead", "tbody", "tfoot"], &["table"]);
                close_to(self, stack, &["tr", "caption", "colgroup"], &["table"]);
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                if stack.last().is_some_and(|&i| {
                    matches!(
                        self.elements[i as usize].tag.as_str(),
                        "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
                    )
                }) {
                    let top = stack.pop().unwrap();
                    self.close(top, at, None, Closure::Implied);
                    self.elements[top as usize].confident = false;
                }
            }
            "a" | "button" => {
                // A nested <a> (or <button>) closes the open one; browsers then rebuild
                // formatting elements, so everything closed here is low confidence.
                let found = stack
                    .iter()
                    .rposition(|&i| self.elements[i as usize].tag == name);
                if let Some(pos) = found {
                    let blocked = stack[pos + 1..]
                        .iter()
                        .any(|&i| SCOPE.contains(&self.elements[i as usize].tag.as_str()));
                    if !blocked {
                        while stack.len() > pos {
                            let top = stack.pop().unwrap();
                            self.close(top, at, None, Closure::Implied);
                            self.elements[top as usize].confident = false;
                        }
                    }
                }
            }
            "body" => close_to(self, stack, &["head"], &[]),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One line per element: indentation, tag, line:col, closure, flags.
    pub(crate) fn outline(doc: &Document) -> String {
        fn walk(doc: &Document, id: ElementId, depth: usize, out: &mut String) {
            let el = doc.get(id).unwrap();
            let content = el
                .content
                .as_ref()
                .map(|r| &doc.source()[r.clone()])
                .unwrap_or("");
            let text = if el.children.is_empty() && !content.trim().is_empty() {
                format!(" {:?}", content.trim())
            } else {
                String::new()
            };
            out.push_str(&format!(
                "{}{} @{}:{} {:?}{}{}{}\n",
                "  ".repeat(depth),
                el.tag,
                el.line,
                el.col,
                el.closure,
                if el.confident { "" } else { " LOW" },
                if el.in_head { " head" } else { "" },
                text
            ));
            for &c in &el.children {
                walk(doc, c, depth + 1, out);
            }
        }
        let mut out = String::new();
        for &r in doc.roots() {
            walk(doc, r, 0, &mut out);
        }
        out
    }

    #[test]
    fn landing_page_outline() {
        let src = include_str!("../tests/fixtures/landing.html");
        insta::assert_snapshot!(outline(&Document::parse(src)));
    }

    #[test]
    fn implied_end_tags() {
        let src =
            "<ul><li>one<li>two</ul><p>a<p>b<div>c</div><table><tr><td>1<td>2<tr><td>3</table>";
        insta::assert_snapshot!(outline(&Document::parse(src)));
    }

    #[test]
    fn misnested_formatting_is_low_confidence() {
        let doc = Document::parse("<div><b><i>x</b></i></div>");
        let i = doc.elements().iter().find(|e| e.tag == "i").unwrap();
        assert!(!i.confident);
        let b = doc.elements().iter().find(|e| e.tag == "b").unwrap();
        assert!(b.confident);
    }

    #[test]
    fn svg_self_closing_and_void() {
        let doc =
            Document::parse(r#"<p>a<br/>b</p><svg><path d="M0"/><circle r="1"></circle></svg>"#);
        let tags: Vec<_> = doc
            .elements()
            .iter()
            .map(|e| (e.tag.as_str(), e.closure))
            .collect();
        assert_eq!(
            tags,
            [
                ("p", Closure::Explicit),
                ("br", Closure::Void),
                ("svg", Closure::Explicit),
                ("path", Closure::SelfClosing),
                ("circle", Closure::Explicit)
            ]
        );
    }

    #[test]
    fn ranges_point_at_source() {
        let src = "<h1 class=\"title\">Hello</h1>";
        let doc = Document::parse(src);
        let h1 = doc.get(0).unwrap();
        assert_eq!(&src[h1.start_tag.clone()], "<h1 class=\"title\">");
        assert_eq!(&src[h1.content.clone().unwrap()], "Hello");
        assert_eq!(&src[h1.end_tag.clone().unwrap()], "</h1>");
        assert_eq!(h1.attr_insert_at, 17);
        assert_eq!(h1.classes(), ["title"]);
        assert_eq!(&src[h1.outer()], src);
    }

    #[test]
    fn line_col_counts_characters() {
        let doc = Document::parse("<p>é</p>\n  <span>x</span>");
        let span = doc.get(1).unwrap();
        assert_eq!((span.line, span.col), (2, 3));
        assert_eq!(doc.line_col(5), (1, 5));
    }
}
