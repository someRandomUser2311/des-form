//! Fallback for models that can't (or won't) call tools: files come back as
//! `<artifact path="index.html">…</artifact>` blocks in the reply text.

use std::sync::LazyLock;

use regex::Regex;

static BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<artifact\b([^>]*)>(.*?)</artifact>").expect("artifact regex")
});
static PATH_ATTR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\b(?:path|file|filename)\s*=\s*["']([^"']+)["']"#).expect("attr regex")
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artifact {
    pub path: String,
    pub content: String,
}

/// Every complete artifact block, in order. Blocks without a path are skipped.
pub fn parse(text: &str) -> Vec<Artifact> {
    BLOCK
        .captures_iter(text)
        .filter_map(|c| {
            let path = PATH_ATTR.captures(&c[1])?[1].trim().to_string();
            Some(Artifact {
                path,
                content: unfence(&c[2]),
            })
        })
        .collect()
}

/// The reply with artifact blocks replaced by a short note.
pub fn strip(text: &str) -> String {
    BLOCK
        .replace_all(text, |c: &regex::Captures<'_>| {
            let path = PATH_ATTR
                .captures(&c[1])
                .map(|p| p[1].to_string())
                .unwrap_or_default();
            format!("[{path}]")
        })
        .trim()
        .to_string()
}

/// Drop a Markdown code fence wrapped around the content, and the newline
/// after the opening tag.
fn unfence(s: &str) -> String {
    let t = s.trim_matches(|c| c == '\n' || c == '\r');
    let trimmed = t.trim();
    if trimmed.starts_with("```") && trimmed.ends_with("```") && trimmed.len() > 6 {
        let inner = &trimmed[3..trimmed.len() - 3];
        let inner = inner.split_once('\n').map(|(_, rest)| rest).unwrap_or("");
        return ensure_newline(inner.trim_end_matches(['\n', '\r']));
    }
    ensure_newline(t)
}

fn ensure_newline(s: &str) -> String {
    let mut out = s.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_blocks_with_and_without_fences() {
        let text = r#"Here you go.
<artifact path="index.html">
<!doctype html>
<h1>Hi</h1>
</artifact>
<artifact identifier="css" file='styles.css'>
```css
h1 { color: red; }
```
</artifact>
<artifact>no path</artifact>
<artifact path="cut.html">unfinished"#;
        let a = parse(text);
        assert_eq!(a.len(), 2);
        assert_eq!(
            a[0],
            Artifact {
                path: "index.html".into(),
                content: "<!doctype html>\n<h1>Hi</h1>\n".into()
            }
        );
        assert_eq!(a[1].content, "h1 { color: red; }\n");
        assert!(strip(text).starts_with("Here you go.\n[index.html]\n[styles.css]"));
    }
}
