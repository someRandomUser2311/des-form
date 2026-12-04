//! Line diffs between two versions of a project's files (History, HV-2).

use std::collections::BTreeMap;

use serde::Serialize;
use similar::{ChangeTag, TextDiff};

/// Lines of context around each change.
const CONTEXT: usize = 3;
/// Files bigger than this (either side) are reported without their lines.
const MAX_DIFF_BYTES: usize = 1_000_000;
/// Most lines shown for one file.
const MAX_LINES: usize = 4_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum FileStatus {
    Added,
    Removed,
    Changed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum LineKind {
    Context,
    Add,
    Del,
    /// A `@@` separator between hunks.
    Hunk,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DiffLine {
    pub kind: LineKind,
    /// Line number in the older version.
    pub old: Option<u32>,
    /// Line number in the newer version.
    pub new: Option<u32>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FileDiff {
    pub path: String,
    pub status: FileStatus,
    pub added: u32,
    pub removed: u32,
    /// Not text (or too big): no lines.
    pub binary: bool,
    /// More lines than were kept.
    pub truncated: bool,
    pub lines: Vec<DiffLine>,
}

fn text(bytes: &[u8]) -> Option<&str> {
    if bytes.len() > MAX_DIFF_BYTES || bytes.contains(&0) {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}

/// Diff of one file; `None` on a side means it doesn't exist there.
pub fn diff_file(path: &str, before: Option<&[u8]>, after: Option<&[u8]>) -> Option<FileDiff> {
    if before == after {
        return None;
    }
    let status = match (before, after) {
        (None, Some(_)) => FileStatus::Added,
        (Some(_), None) => FileStatus::Removed,
        _ => FileStatus::Changed,
    };
    let mut out = FileDiff {
        path: path.to_string(),
        status,
        added: 0,
        removed: 0,
        binary: false,
        truncated: false,
        lines: vec![],
    };
    let (a, b) = match (
        before.map(text).unwrap_or(Some("")),
        after.map(text).unwrap_or(Some("")),
    ) {
        (Some(a), Some(b)) => (a, b),
        _ => {
            out.binary = true;
            return Some(out);
        }
    };
    let diff = TextDiff::from_lines(a, b);
    for (i, group) in diff.grouped_ops(CONTEXT).iter().enumerate() {
        if let (Some(first), Some(last)) = (group.first(), group.last()) {
            let (o, n) = (first.old_range(), first.new_range());
            let (oe, ne) = (last.old_range().end, last.new_range().end);
            if i > 0 || o.start > 0 || n.start > 0 {
                out.lines.push(DiffLine {
                    kind: LineKind::Hunk,
                    old: None,
                    new: None,
                    text: format!(
                        "@@ -{},{} +{},{} @@",
                        o.start + 1,
                        oe - o.start,
                        n.start + 1,
                        ne - n.start
                    ),
                });
            }
        }
        for op in group {
            for change in diff.iter_changes(op) {
                let kind = match change.tag() {
                    ChangeTag::Equal => LineKind::Context,
                    ChangeTag::Insert => {
                        out.added += 1;
                        LineKind::Add
                    }
                    ChangeTag::Delete => {
                        out.removed += 1;
                        LineKind::Del
                    }
                };
                if out.lines.len() >= MAX_LINES {
                    out.truncated = true;
                    continue;
                }
                out.lines.push(DiffLine {
                    kind,
                    old: change.old_index().map(|i| i as u32 + 1),
                    new: change.new_index().map(|i| i as u32 + 1),
                    text: change.value().trim_end_matches(['\n', '\r']).to_string(),
                });
            }
        }
    }
    Some(out)
}

/// Diff of every file that differs between two versions (path → contents).
pub fn diff_files(
    before: &BTreeMap<String, Vec<u8>>,
    after: &BTreeMap<String, Vec<u8>>,
) -> Vec<FileDiff> {
    let mut paths: Vec<&String> = before.keys().chain(after.keys()).collect();
    paths.sort();
    paths.dedup();
    paths
        .into_iter()
        .filter_map(|p| {
            diff_file(
                p,
                before.get(p).map(Vec::as_slice),
                after.get(p).map(Vec::as_slice),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(files: &[(&str, &str)]) -> BTreeMap<String, Vec<u8>> {
        files
            .iter()
            .map(|(p, c)| (p.to_string(), c.as_bytes().to_vec()))
            .collect()
    }

    #[test]
    fn changed_added_and_removed_files() {
        let a = map(&[("index.html", "a\nb\nc\n"), ("old.css", "x\n")]);
        let b = map(&[("index.html", "a\nB\nc\n"), ("new.js", "y\n")]);
        let d = diff_files(&a, &b);
        let summary: Vec<_> = d
            .iter()
            .map(|f| (f.path.as_str(), f.status, f.added, f.removed))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("index.html", FileStatus::Changed, 1, 1),
                ("new.js", FileStatus::Added, 1, 0),
                ("old.css", FileStatus::Removed, 0, 1),
            ]
        );
        let kinds: Vec<_> = d[0]
            .lines
            .iter()
            .map(|l| (l.kind, l.old, l.new, l.text.as_str()))
            .collect();
        assert_eq!(
            kinds,
            vec![
                (LineKind::Context, Some(1), Some(1), "a"),
                (LineKind::Del, Some(2), None, "b"),
                (LineKind::Add, None, Some(2), "B"),
                (LineKind::Context, Some(3), Some(3), "c"),
            ]
        );
    }

    #[test]
    fn hunks_are_separated() {
        let a: String = (1..=40).map(|i| format!("line {i}\n")).collect();
        let b = a
            .replace("line 2\n", "line two\n")
            .replace("line 30\n", "line thirty\n");
        let d = diff_file("f.txt", Some(a.as_bytes()), Some(b.as_bytes())).unwrap();
        let hunks: Vec<_> = d
            .lines
            .iter()
            .filter(|l| l.kind == LineKind::Hunk)
            .map(|l| l.text.as_str())
            .collect();
        assert_eq!(hunks, vec!["@@ -27,7 +27,7 @@"]);
        assert_eq!((d.added, d.removed), (2, 2));
    }

    #[test]
    fn binary_and_identical_files() {
        assert!(diff_file("a", Some(b"same"), Some(b"same")).is_none());
        let d = diff_file("img.png", Some(&[0, 1, 2]), Some(&[0, 1, 3])).unwrap();
        assert!(d.binary && d.lines.is_empty());
    }
}
