//! Just enough CSS scanning to find style rules and their declarations by byte
//! range, so a style edit changes one declaration and nothing else.

use std::ops::Range;

use crate::ops::check_declaration;
use crate::patch::{Patch, PatchError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    /// Lowercased property name.
    pub prop: String,
    pub value: String,
    /// Property start to just past its `;` (or the value's end when there is none).
    pub range: Range<usize>,
    pub value_range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    /// The selector list, whitespace collapsed.
    pub selector: String,
    /// Between the braces.
    pub block: Range<usize>,
    /// 1-based line of the selector.
    pub line: u32,
    /// Inside `@media`, `@supports` or similar.
    pub conditional: bool,
    pub declarations: Vec<Declaration>,
}

/// Skip a comment or string starting at `i`; returns the index after it.
fn skip_trivia(b: &[u8], i: usize) -> Option<usize> {
    match b[i] {
        b'/' if b.get(i + 1) == Some(&b'*') => {
            Some(find(b, i + 2, b"*/").map_or(b.len(), |e| e + 2))
        }
        q @ (b'"' | b'\'') => {
            let mut j = i + 1;
            while j < b.len() && b[j] != q {
                if b[j] == b'\\' {
                    j += 1;
                }
                j += 1;
            }
            Some((j + 1).min(b.len()))
        }
        _ => None,
    }
}

fn find(b: &[u8], from: usize, pat: &[u8]) -> Option<usize> {
    b.get(from..)?
        .windows(pat.len())
        .position(|w| w == pat)
        .map(|p| p + from)
}

/// Index of the `}` matching the `{` at `open`.
fn block_end(b: &[u8], open: usize) -> usize {
    let mut depth = 0;
    let mut i = open;
    while i < b.len() {
        if let Some(n) = skip_trivia(b, i) {
            i = n;
            continue;
        }
        match b[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
        i += 1;
    }
    b.len()
}

fn line_of(src: &str, at: usize) -> u32 {
    src[..at].bytes().filter(|&c| c == b'\n').count() as u32 + 1
}

/// Every style rule, in source order, including those inside conditional
/// at-rules. `@font-face`, `@keyframes` and the like are skipped.
pub fn parse_rules(src: &str) -> Vec<Rule> {
    let mut out = Vec::new();
    scan(src, 0..src.len(), false, &mut out);
    out
}

fn scan(src: &str, range: Range<usize>, conditional: bool, out: &mut Vec<Rule>) {
    let b = src.as_bytes();
    let mut i = range.start;
    let mut prelude = i;
    while i < range.end {
        if let Some(n) = skip_trivia(b, i) {
            i = n;
            continue;
        }
        match b[i] {
            b';' => {
                // A statement at-rule such as @import.
                i += 1;
                prelude = i;
            }
            b'{' => {
                let end = block_end(b, i).min(range.end);
                let head = strip_comments(&src[prelude..i]);
                let head = head.trim();
                if let Some(at) = head.strip_prefix('@') {
                    let name = at
                        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
                        .next()
                        .unwrap_or("");
                    if matches!(
                        name,
                        "media" | "supports" | "layer" | "container" | "document"
                    ) {
                        scan(src, i + 1..end, true, out);
                    }
                } else if !head.is_empty() {
                    let sel_start =
                        prelude + (src[prelude..i].len() - src[prelude..i].trim_start().len());
                    out.push(Rule {
                        selector: head.split_whitespace().collect::<Vec<_>>().join(" "),
                        block: i + 1..end,
                        line: line_of(src, sel_start),
                        conditional,
                        declarations: declarations(src, i + 1..end),
                    });
                }
                i = end + 1;
                prelude = i;
            }
            b'}' => {
                i += 1;
                prelude = i;
            }
            _ => i += 1,
        }
    }
}

fn strip_comments(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(p) = rest.find("/*") {
        out.push_str(&rest[..p]);
        rest = rest[p + 2..]
            .find("*/")
            .map_or("", |e| &rest[p + 2 + e + 2..]);
    }
    out.push_str(rest);
    out
}

/// Declarations of a block; nested rules (CSS nesting) are skipped.
fn declarations(src: &str, block: Range<usize>) -> Vec<Declaration> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = block.start;
    let mut start = i;
    let mut depth = 0;
    let finish = |from: usize, to: usize, with_semi: bool, out: &mut Vec<Declaration>| {
        let part = &src[from..to];
        let lead = part.len() - part.trim_start().len();
        let decl_start = from + lead;
        let Some(colon) = part.find(':') else { return };
        let prop = part[..colon].trim();
        if prop.is_empty() || prop.contains(['{', '}']) || prop.starts_with("/*") {
            return;
        }
        let v = &part[colon + 1..];
        let v_lead = v.len() - v.trim_start().len();
        let v_start = from + colon + 1 + v_lead;
        let v_end = from + colon + 1 + v.trim_end().len();
        out.push(Declaration {
            prop: prop.to_ascii_lowercase(),
            value: src[v_start..v_end.max(v_start)].to_string(),
            range: decl_start..if with_semi {
                to + 1
            } else {
                v_end.max(v_start)
            },
            value_range: v_start..v_end.max(v_start),
        });
    };
    while i < block.end {
        if let Some(n) = skip_trivia(b, i) {
            if depth == 0 && src[start..i].trim().is_empty() {
                start = n;
            }
            i = n;
            continue;
        }
        match b[i] {
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth -= 1,
            b'{' => {
                // A nested rule: skip it.
                i = block_end(b, i) + 1;
                start = i;
                continue;
            }
            b';' if depth <= 0 => {
                finish(start, i, true, &mut out);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if !src[start..block.end].trim().is_empty() {
        finish(start, block.end, false, &mut out);
    }
    out
}

/// Rules whose whole selector is exactly `.class` (not part of a list or a
/// compound), outside conditional at-rules.
pub fn class_rules<'a>(rules: &'a [Rule], class: &str) -> Vec<(usize, &'a Rule)> {
    let want = format!(".{class}");
    rules
        .iter()
        .enumerate()
        .filter(|(_, r)| !r.conditional && r.selector == want)
        .collect()
}

/// Set (or remove) one declaration in a rule. An existing declaration keeps
/// its place; a new one goes after the last, matching the block's layout.
pub fn set_rule_declaration(
    src: &str,
    rule_index: usize,
    prop: &str,
    value: Option<&str>,
) -> Result<Option<Patch>, PatchError> {
    check_declaration(prop, value)?;
    let rules = parse_rules(src);
    let rule = rules
        .get(rule_index)
        .ok_or(PatchError::Invalid(format!("rule {rule_index}")))?;
    let base_hash = crate::doc_hash(src);
    let mk = |range: Range<usize>, replacement: String| {
        Ok(Some(Patch {
            base_hash: base_hash.clone(),
            range,
            replacement,
        }))
    };
    let existing = rule.declarations.iter().rposition(|d| d.prop == prop);
    match (existing, value.map(str::trim)) {
        (None, None) => Ok(None),
        (Some(i), Some(v)) => {
            let d = &rule.declarations[i];
            if d.value == v {
                return Ok(None);
            }
            mk(d.value_range.clone(), v.to_string())
        }
        (Some(i), None) => {
            let d = &rule.declarations[i];
            let line_start = src[..d.range.start].rfind('\n').map_or(0, |p| p + 1);
            let rest = &src[d.range.end..];
            let nl = rest.find('\n');
            let alone = src[line_start..d.range.start].trim().is_empty()
                && nl.is_some_and(|n| rest[..n].trim().is_empty());
            if alone {
                mk(line_start..d.range.end + nl.unwrap_or(0) + 1, String::new())
            } else {
                let start = src[..d.range.start].trim_end().len().max(rule.block.start);
                mk(start..d.range.end, String::new())
            }
        }
        (None, Some(v)) => {
            let inner = &src[rule.block.clone()];
            let multiline = inner.contains('\n');
            match rule.declarations.last() {
                Some(last) => {
                    let needs_semi = !src[last.range.clone()].ends_with(';');
                    let semi = if needs_semi { ";" } else { "" };
                    if multiline {
                        let line_start = src[..last.range.start].rfind('\n').map_or(0, |p| p + 1);
                        let indent = &src[line_start..last.range.start];
                        let indent = if indent.trim().is_empty() {
                            indent
                        } else {
                            "  "
                        };
                        mk(
                            last.range.end..last.range.end,
                            format!("{semi}\n{indent}{prop}: {v};"),
                        )
                    } else {
                        mk(
                            last.range.end..last.range.end,
                            format!("{semi} {prop}: {v};"),
                        )
                    }
                }
                None if multiline => {
                    let close_line = src[..rule.block.end].rfind('\n').map_or(0, |p| p + 1);
                    let indent = &src[close_line..rule.block.end];
                    let indent = if indent.trim().is_empty() { indent } else { "" };
                    mk(
                        rule.block.clone(),
                        format!("\n{indent}  {prop}: {v};\n{indent}"),
                    )
                }
                None => mk(rule.block.clone(), format!(" {prop}: {v}; ")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apply_patch;

    const CSS: &str = "/* site */\n@import url(\"tokens.css\");\n.card {\n  padding: 16px;\n  background: url(\"a;b.png\");\n}\n.card, .tile { margin: 0 }\n@media (max-width: 600px) {\n  .card { padding: 8px; }\n}\n@font-face { font-family: X; src: url(x.woff2); }\n.empty {}\n.open {\n}\n.nest { color: red; & .x { color: blue; } gap: 4px }\n";

    fn edit(rule: &str, prop: &str, value: Option<&str>) -> String {
        let rules = parse_rules(CSS);
        let i = rules.iter().position(|r| r.selector == rule).unwrap();
        apply_patch(
            CSS,
            &set_rule_declaration(CSS, i, prop, value).unwrap().unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn finds_rules_and_declarations() {
        let rules = parse_rules(CSS);
        let sel: Vec<_> = rules
            .iter()
            .map(|r| (r.selector.as_str(), r.line, r.conditional))
            .collect();
        assert_eq!(
            sel,
            [
                (".card", 3, false),
                (".card, .tile", 7, false),
                (".card", 9, true),
                (".empty", 12, false),
                (".open", 13, false),
                (".nest", 15, false)
            ]
        );
        let card = &rules[0];
        assert_eq!(
            card.declarations
                .iter()
                .map(|d| (d.prop.as_str(), d.value.as_str()))
                .collect::<Vec<_>>(),
            [("padding", "16px"), ("background", "url(\"a;b.png\")")]
        );
        assert_eq!(rules[1].declarations[0].value, "0");
        assert_eq!(
            rules[5]
                .declarations
                .iter()
                .map(|d| d.prop.as_str())
                .collect::<Vec<_>>(),
            ["color", "gap"]
        );
        assert_eq!(class_rules(&rules, "card").len(), 1);
    }

    #[test]
    fn edits_one_declaration() {
        assert_eq!(
            edit(".card", "padding", Some("var(--space-5)")),
            CSS.replace("padding: 16px;", "padding: var(--space-5);")
        );
        assert_eq!(
            edit(".card", "color", Some("red")),
            CSS.replace(
                "url(\"a;b.png\");\n}",
                "url(\"a;b.png\");\n  color: red;\n}"
            )
        );
        assert_eq!(
            edit(".card", "padding", None),
            CSS.replace("  padding: 16px;\n", "")
        );
        assert_eq!(
            edit(".card, .tile", "color", Some("red")),
            CSS.replace("{ margin: 0 }", "{ margin: 0; color: red; }")
        );
        assert_eq!(
            edit(".card, .tile", "margin", None),
            CSS.replace("{ margin: 0 }", "{ }")
        );
        assert_eq!(
            edit(".empty", "color", Some("red")),
            CSS.replace(".empty {}", ".empty { color: red; }")
        );
        assert_eq!(
            edit(".open", "color", Some("red")),
            CSS.replace(".open {\n}", ".open {\n  color: red;\n}")
        );
        let rules = parse_rules(CSS);
        assert_eq!(
            set_rule_declaration(CSS, 0, "padding", Some("16px")).unwrap(),
            None
        );
        assert!(set_rule_declaration(CSS, 0, "padding", Some("1px } body { x: y")).is_err());
        assert_eq!(rules.len(), 6);
    }
}
