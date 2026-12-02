//! Tokenizer: finds tags and their byte ranges. Text, comments and doctypes are
//! skipped (the tree only needs tags), but they are scanned exactly so that a `<`
//! inside a comment or a quoted attribute never starts a tag.

use std::ops::Range;

use crate::tree::Attr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Token {
    StartTag {
        /// Lowercased tag name.
        name: String,
        /// `<` .. one past `>`.
        range: Range<usize>,
        attrs: Vec<Attr>,
        /// Offset of the `/` in a `/>` ending (only meaningful for void or foreign elements).
        self_closing_slash: Option<usize>,
    },
    EndTag {
        name: String,
        range: Range<usize>,
    },
}

/// Elements whose content is not markup: everything up to the matching end tag is text.
pub(crate) fn is_raw_text(name: &str) -> bool {
    matches!(
        name,
        "script"
            | "style"
            | "xmp"
            | "iframe"
            | "noembed"
            | "noframes"
            | "noscript"
            | "textarea"
            | "title"
    )
}

pub(crate) struct Tokenizer<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    /// Set after a raw-text start tag: the next token is its end tag (or EOF).
    raw_end: Option<String>,
}

impl<'a> Tokenizer<'a> {
    pub(crate) fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            raw_end: None,
        }
    }

    pub(crate) fn next_token(&mut self) -> Option<Token> {
        if let Some(name) = self.raw_end.take() {
            return self.raw_text_end(&name);
        }
        while self.pos < self.bytes.len() {
            let Some(rel) = memchr(b'<', &self.bytes[self.pos..]) else {
                self.pos = self.bytes.len();
                return None;
            };
            let lt = self.pos + rel;
            self.pos = lt + 1;
            match self.bytes.get(lt + 1).copied() {
                Some(b'!') => self.skip_markup_declaration(lt),
                Some(b'?') => self.skip_to_gt(lt + 2),
                Some(b'/') => {
                    match self.bytes.get(lt + 2).copied() {
                        Some(c) if c.is_ascii_alphabetic() => {
                            if let Some(tok) = self.end_tag(lt) {
                                return Some(tok);
                            }
                        }
                        Some(b'>') => self.pos = lt + 3, // `</>` is ignored
                        Some(_) => self.skip_to_gt(lt + 2), // bogus comment
                        None => {}
                    }
                }
                Some(c) if c.is_ascii_alphabetic() => {
                    if let Some(tok) = self.start_tag(lt) {
                        return Some(tok);
                    }
                }
                _ => {} // a literal `<` in text
            }
        }
        None
    }

    fn skip_markup_declaration(&mut self, lt: usize) {
        let rest = &self.src[lt..];
        if rest.starts_with("<!--") {
            // `<!-->` and `<!--->` are complete (empty) comments.
            let body = lt + 4;
            if self.src[body..].starts_with('>') {
                self.pos = body + 1;
            } else if self.src[body..].starts_with("->") {
                self.pos = body + 2;
            } else {
                self.pos = self.src[body..]
                    .find("-->")
                    .map_or(self.bytes.len(), |i| body + i + 3);
            }
        } else if rest.starts_with("<![CDATA[") {
            self.pos = self.src[lt..]
                .find("]]>")
                .map_or(self.bytes.len(), |i| lt + i + 3);
        } else {
            self.skip_to_gt(lt + 2); // doctype or bogus comment
        }
    }

    fn skip_to_gt(&mut self, from: usize) {
        self.pos = memchr(b'>', &self.bytes[from.min(self.bytes.len())..])
            .map_or(self.bytes.len(), |i| from + i + 1);
    }

    fn tag_name(&self, from: usize) -> (String, usize) {
        let mut i = from;
        while i < self.bytes.len()
            && !is_ws(self.bytes[i])
            && self.bytes[i] != b'/'
            && self.bytes[i] != b'>'
        {
            i += 1;
        }
        (self.src[from..i].to_ascii_lowercase(), i)
    }

    fn end_tag(&mut self, lt: usize) -> Option<Token> {
        let (name, mut i) = self.tag_name(lt + 2);
        // End tags may carry (ignored) attributes; skip them respecting quotes.
        let (_, _, gt) = self.attributes(&mut i)?;
        self.pos = gt + 1;
        Some(Token::EndTag {
            name,
            range: lt..gt + 1,
        })
    }

    fn start_tag(&mut self, lt: usize) -> Option<Token> {
        let (name, mut i) = self.tag_name(lt + 1);
        let Some((attrs, self_closing_slash, gt)) = self.attributes(&mut i) else {
            // EOF inside a tag: browsers drop the tag entirely.
            self.pos = self.bytes.len();
            return None;
        };
        self.pos = gt + 1;
        if is_raw_text(&name) && self_closing_slash.is_none() {
            self.raw_end = Some(name.clone());
        }
        Some(Token::StartTag {
            name,
            range: lt..gt + 1,
            attrs,
            self_closing_slash,
        })
    }

    /// Parses attributes from `*i` up to and including the closing `>`.
    /// Returns `(attrs, self_closing_slash, gt_offset)`, or `None` at EOF.
    fn attributes(&self, i: &mut usize) -> Option<(Vec<Attr>, Option<usize>, usize)> {
        let b = self.bytes;
        let mut attrs = Vec::new();
        loop {
            while *i < b.len() && is_ws(b[*i]) {
                *i += 1;
            }
            let c = *b.get(*i)?;
            match c {
                b'>' => return Some((attrs, None, *i)),
                b'/' => {
                    if b.get(*i + 1) == Some(&b'>') {
                        return Some((attrs, Some(*i), *i + 1));
                    }
                    *i += 1;
                    continue;
                }
                _ => {}
            }
            // Attribute name: a leading `=` is part of the name (spec quirk).
            let name_start = *i;
            *i += 1;
            while *i < b.len() && !is_ws(b[*i]) && !matches!(b[*i], b'/' | b'>' | b'=') {
                *i += 1;
            }
            let name_range = name_start..*i;
            let mut j = *i;
            while j < b.len() && is_ws(b[j]) {
                j += 1;
            }
            let mut value_range = None;
            if b.get(j) == Some(&b'=') {
                j += 1;
                while j < b.len() && is_ws(b[j]) {
                    j += 1;
                }
                match b.get(j).copied() {
                    Some(q @ (b'"' | b'\'')) => {
                        let start = j + 1;
                        let end = start + memchr(q, &b[start..])?;
                        value_range = Some(start..end);
                        j = end + 1;
                    }
                    Some(b'>') | None => value_range = Some(j..j),
                    Some(_) => {
                        let start = j;
                        while j < b.len() && !is_ws(b[j]) && b[j] != b'>' {
                            j += 1;
                        }
                        value_range = Some(start..j);
                    }
                }
                *i = j;
            }
            attrs.push(Attr {
                name: self.src[name_range.clone()].to_ascii_lowercase(),
                value: value_range.clone().map(|r| self.src[r].to_string()),
                name_range,
                value_range,
            });
        }
    }

    fn raw_text_end(&mut self, name: &str) -> Option<Token> {
        let mut from = self.pos;
        while let Some(rel) = self.src[from..].find("</") {
            let lt = from + rel;
            let name_start = lt + 2;
            let name_end = name_start + name.len();
            let matches_name = self.src.len() >= name_end
                && self.src.is_char_boundary(name_end)
                && self.src[name_start..name_end].eq_ignore_ascii_case(name);
            let terminated = matches!(self.bytes.get(name_end), Some(c) if is_ws(*c) || *c == b'/' || *c == b'>');
            if matches_name && terminated {
                let mut i = name_end;
                if let Some((_, _, gt)) = self.attributes(&mut i) {
                    self.pos = gt + 1;
                    return Some(Token::EndTag {
                        name: name.to_string(),
                        range: lt..gt + 1,
                    });
                }
                break;
            }
            from = lt + 2;
        }
        self.pos = self.bytes.len();
        None
    }
}

fn is_ws(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b'\x0c')
}

fn memchr(needle: u8, hay: &[u8]) -> Option<usize> {
    hay.iter().position(|&c| c == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(src: &str) -> Vec<String> {
        let mut t = Tokenizer::new(src);
        let mut out = Vec::new();
        while let Some(tok) = t.next_token() {
            out.push(match tok {
                Token::StartTag {
                    name,
                    self_closing_slash,
                    ..
                } => {
                    format!(
                        "<{name}{}>",
                        if self_closing_slash.is_some() {
                            "/"
                        } else {
                            ""
                        }
                    )
                }
                Token::EndTag { name, .. } => format!("</{name}>"),
            });
        }
        out
    }

    #[test]
    fn skips_comments_doctype_and_text_lt() {
        assert_eq!(
            tags("<!doctype html><!-- <div> --><p>a < b</p><!--><b></b>"),
            ["<p>", "</p>", "<b>", "</b>"]
        );
    }

    #[test]
    fn quoted_attribute_may_contain_gt() {
        let mut t = Tokenizer::new(r#"<a title="x > y" href=go data-x>t</a>"#);
        let Some(Token::StartTag { attrs, range, .. }) = t.next_token() else {
            panic!()
        };
        assert_eq!(range, 0..32);
        let names: Vec<_> = attrs
            .iter()
            .map(|a| (a.name.as_str(), a.value.as_deref()))
            .collect();
        assert_eq!(
            names,
            [
                ("title", Some("x > y")),
                ("href", Some("go")),
                ("data-x", None)
            ]
        );
    }

    #[test]
    fn raw_text_hides_markup() {
        assert_eq!(
            tags("<script>if (a<b) x='</div>'</script><style>p>b{}</STYLE ><p>"),
            ["<script>", "</script>", "<style>", "</style>", "<p>"]
        );
    }

    #[test]
    fn unquoted_value_keeps_slash() {
        let mut t = Tokenizer::new("<img src=a.png/><br/>");
        let Some(Token::StartTag {
            attrs,
            self_closing_slash,
            ..
        }) = t.next_token()
        else {
            panic!()
        };
        assert_eq!(attrs[0].value.as_deref(), Some("a.png/"));
        assert_eq!(self_closing_slash, None);
        let Some(Token::StartTag {
            self_closing_slash, ..
        }) = t.next_token()
        else {
            panic!()
        };
        assert_eq!(self_closing_slash, Some(19));
    }

    #[test]
    fn eof_inside_tag_drops_it() {
        assert_eq!(tags("<p>ok</p><div class=\"x"), ["<p>", "</p>"]);
    }
}
