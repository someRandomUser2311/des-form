//! A small CSS scanner that finds `url(...)` references and `@import` rules,
//! skipping comments and strings, so they can be rewritten without a full parser.

use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CssRef {
    /// `url(x)`: the whole token's range and the (unquoted) URL.
    Url { range: Range<usize>, url: String },
    /// `@import "x.css" media;`: the whole rule including `;`, the URL and the media text.
    Import {
        range: Range<usize>,
        url: String,
        media: String,
    },
}

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
}

/// End of a quoted string starting at `i` (the quote), one past the closing quote.
fn skip_string(b: &[u8], i: usize) -> usize {
    let q = b[i];
    let mut j = i + 1;
    while j < b.len() {
        match b[j] {
            b'\\' => j += 2,
            c if c == q => return j + 1,
            b'\n' => return j,
            _ => j += 1,
        }
    }
    b.len()
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    let inner = if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        &s[1..s.len() - 1]
    } else {
        s
    };
    inner.replace("\\\"", "\"").replace("\\'", "'")
}

/// Parse `url(` at `i` (pointing at `u`). Returns (end, url).
fn parse_url(src: &str, i: usize) -> Option<(usize, String)> {
    let b = src.as_bytes();
    let mut j = i + 4;
    while j < b.len() && b[j].is_ascii_whitespace() {
        j += 1;
    }
    let start = j;
    if j < b.len() && (b[j] == b'"' || b[j] == b'\'') {
        j = skip_string(b, j);
        let url = unquote(&src[start..j]);
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        return (b.get(j) == Some(&b')')).then(|| (j + 1, url));
    }
    while j < b.len() && b[j] != b')' {
        j += 1;
    }
    (j < b.len()).then(|| (j + 1, src[start..j].trim().to_string()))
}

/// Every `url()` and `@import` in a stylesheet, in order.
pub fn scan(src: &str) -> Vec<CssRef> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i = src[i + 2..].find("*/").map_or(b.len(), |p| i + 2 + p + 2);
            }
            b'"' | b'\'' => i = skip_string(b, i),
            b'@' if src[i..].len() >= 7 && src[i + 1..i + 7].eq_ignore_ascii_case("import") => {
                let start = i;
                let mut j = i + 7;
                // Find the terminating `;`, skipping strings and parentheses.
                let mut depth = 0;
                while j < b.len() {
                    match b[j] {
                        b'"' | b'\'' => {
                            j = skip_string(b, j);
                            continue;
                        }
                        b'(' => depth += 1,
                        b')' => depth -= 1,
                        b';' if depth <= 0 => break,
                        _ => {}
                    }
                    j += 1;
                }
                let end = (j + 1).min(b.len());
                let body = src[i + 7..j.min(b.len())].trim();
                let (url, rest) = if body.len() >= 4 && body[..4].eq_ignore_ascii_case("url(") {
                    match parse_url(body, 0) {
                        Some((e, u)) => (u, &body[e..]),
                        None => (String::new(), ""),
                    }
                } else if body.starts_with('"') || body.starts_with('\'') {
                    let e = skip_string(body.as_bytes(), 0);
                    (unquote(&body[..e]), &body[e..])
                } else {
                    (String::new(), "")
                };
                if !url.is_empty() {
                    out.push(CssRef::Import {
                        range: start..end,
                        url,
                        media: rest.trim().to_string(),
                    });
                }
                i = end;
            }
            b'u' | b'U'
                if src[i..].len() >= 4
                    && src[i..i + 4].eq_ignore_ascii_case("url(")
                    && (i == 0 || !is_ident(b[i - 1])) =>
            {
                match parse_url(src, i) {
                    Some((end, url)) => {
                        out.push(CssRef::Url { range: i..end, url });
                        i = end;
                    }
                    None => i += 4,
                }
            }
            _ => i += 1,
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn urls(src: &str) -> Vec<String> {
        scan(src)
            .into_iter()
            .map(|r| match r {
                CssRef::Url { url, .. } => url,
                CssRef::Import { url, media, .. } => format!("@{url}|{media}"),
            })
            .collect()
    }

    #[test]
    fn finds_urls_and_imports_but_not_in_comments_or_strings() {
        let css = r#"
@import "reset.css";
@import url('print.css') print;
/* url(commented.png) */
.a { background: url(img/a.png) no-repeat, URL( "b c.png" ); }
.b::after { content: "url(not-a-url.png)"; }
@font-face { src: url(fonts/x.woff2) format("woff2"); }
.c { mask: my-url(nope.png); }
"#;
        assert_eq!(
            urls(css),
            [
                "@reset.css|",
                "@print.css|print",
                "img/a.png",
                "b c.png",
                "fonts/x.woff2"
            ]
        );
    }

    #[test]
    fn ranges_cover_the_whole_token() {
        let css = "a{b:url( 'x.png' )}@import 'y.css' screen;";
        let refs = scan(css);
        let CssRef::Url { range, .. } = &refs[0] else {
            panic!()
        };
        assert_eq!(&css[range.clone()], "url( 'x.png' )");
        let CssRef::Import { range, .. } = &refs[1] else {
            panic!()
        };
        assert_eq!(&css[range.clone()], "@import 'y.css' screen;");
    }
}
