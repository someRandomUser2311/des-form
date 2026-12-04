//! The agent's tools. Every path is checked to stay inside the project and away
//! from hidden files (`.kiln`) and `node_modules`.

use std::collections::BTreeSet;

use kiln_projects::safe_rel;
use kiln_providers::ToolDef;
use serde::Deserialize;
use serde_json::{Value, json};
use similar::{ChangeTag, TextDiff};

use crate::fs::{ProjectFs, writable};
use crate::motion;

/// Longest file the agent may write.
pub const MAX_WRITE: usize = 512 * 1024;
/// Longest file content returned by read_file.
const MAX_READ: usize = 120 * 1024;

/// The project's design system, as given to read_design_system.
#[derive(Debug, Clone, Default)]
pub struct DesignDoc {
    pub name: String,
    pub guide: String,
    pub tokens: String,
}

/// Result of one tool call.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ToolOutput {
    pub ok: bool,
    /// What the model gets back.
    pub result: String,
    /// One line for the chat, e.g. "Wrote index.html".
    pub summary: String,
    pub path: Option<String>,
    pub added: u32,
    pub removed: u32,
    /// The call wrote a file.
    pub wrote: bool,
    /// Other files the call wrote (write_motion regenerates motion.css, motion.js and links pages).
    pub also: Vec<String>,
}

impl ToolOutput {
    pub(crate) fn err(
        summary: impl Into<String>,
        result: impl Into<String>,
        path: Option<String>,
    ) -> Self {
        Self {
            ok: false,
            result: format!("Error: {}", result.into()),
            summary: summary.into(),
            path,
            ..Default::default()
        }
    }
}

pub const LIST_FILES: &str = "list_files";
pub const READ_FILE: &str = "read_file";
pub const WRITE_FILE: &str = "write_file";
pub const EDIT_FILE: &str = "edit_file";
pub const READ_DESIGN_SYSTEM: &str = "read_design_system";
pub const REQUEST_ESCALATION: &str = "request_escalation";
pub const REPORT_COMMENTS: &str = "report_comments";

/// What the agent said about one comment it was sent.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, serde::Serialize)]
pub struct CommentReport {
    /// The comment's number.
    pub n: u32,
    pub resolved: bool,
    /// Why it isn't resolved (or a short note on what was done).
    #[serde(default)]
    pub note: Option<String>,
}

/// The comments in a report_comments call (unknown or malformed entries are skipped).
pub fn comment_reports(args: &str) -> Vec<CommentReport> {
    let Ok(v) = serde_json::from_str::<Value>(args) else {
        return vec![];
    };
    v["comments"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|c| serde_json::from_value::<CommentReport>(c.clone()).ok())
                .map(|mut c| {
                    c.note = c
                        .note
                        .map(|n| n.trim().chars().take(300).collect::<String>())
                        .filter(|n| !n.is_empty());
                    c
                })
                .take(50)
                .collect()
        })
        .unwrap_or_default()
}

/// Which tools a phase of a run gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToolSet {
    /// Read and write (or `<artifact>` blocks for models without tools).
    #[default]
    Full,
    /// Read only: the Design lead writing a plan.
    ReadOnly,
    /// No tools and no artifacts: a plain reply (e.g. Vision describing images).
    None,
}

/// Tool definitions for a phase. `escalation` adds request_escalation (the
/// Editor); `comments` adds report_comments (comments were sent).
pub fn definitions_for(
    has_design_system: bool,
    set: ToolSet,
    escalation: bool,
    comments: bool,
) -> Vec<ToolDef> {
    let mut defs = match set {
        ToolSet::None => return vec![],
        ToolSet::Full => definitions(has_design_system),
        ToolSet::ReadOnly => definitions(has_design_system)
            .into_iter()
            .filter(|d| {
                ![WRITE_FILE, EDIT_FILE, motion::WRITE_MOTION].contains(&d.function.name.as_str())
            })
            .collect(),
    };
    if escalation && set == ToolSet::Full {
        defs.push(ToolDef::function(
            REQUEST_ESCALATION,
            "Stop and hand the request to the Design lead. Call this instead of continuing when the request needs more than a small, scoped edit: changes across several sections or files, a new layout, or a restyle.",
            json!({
                "type": "object",
                "properties": { "reason": { "type": "string", "description": "One sentence on why the change is bigger than a small edit" } },
                "required": ["reason"],
                "additionalProperties": false
            }),
        ));
    }
    if comments && set == ToolSet::Full {
        defs.push(ToolDef::function(
            REPORT_COMMENTS,
            "Report, once you are done, which of the user's comments you addressed. Include every comment you were sent, by its number.",
            json!({
                "type": "object",
                "properties": {
                    "comments": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "n": { "type": "integer", "description": "The comment's number" },
                                "resolved": { "type": "boolean", "description": "True when the change it asks for is made" },
                                "note": { "type": "string", "description": "When not resolved: why, in one sentence" }
                            },
                            "required": ["n", "resolved"],
                            "additionalProperties": false
                        }
                    }
                },
                "required": ["comments"],
                "additionalProperties": false
            }),
        ));
    }
    defs
}

/// What a write_file or edit_file call would change, without writing: the
/// path and lines added/removed. None for other tools or calls that would fail.
pub fn preview_change(fs: &dyn ProjectFs, name: &str, args: &str) -> Option<(String, u32, u32)> {
    let (path, old, new) = planned_write(fs, name, args)?;
    let (add, del) = diffstat(&old, &new);
    Some((path, add, del))
}

/// What a write_file or edit_file call would leave in its file: (path, old, new).
/// None for other tools and for calls that would fail.
pub fn planned_write(
    fs: &dyn ProjectFs,
    name: &str,
    args: &str,
) -> Option<(String, String, String)> {
    match name {
        WRITE_FILE => {
            let a: WriteArgs = serde_json::from_str(args).ok()?;
            let path = check_path(&a.path).ok()?;
            let old = fs.read(&path).ok()?.unwrap_or_default();
            Some((path, old, a.content))
        }
        EDIT_FILE => {
            let a: EditArgs = serde_json::from_str(args).ok()?;
            let path = check_path(&a.path).ok()?;
            let old = fs.read(&path).ok()??;
            if a.old_string.is_empty() || !old.contains(&a.old_string) {
                return None;
            }
            let new = if a.replace_all {
                old.replace(&a.old_string, &a.new_string)
            } else {
                old.replacen(&a.old_string, &a.new_string, 1)
            };
            Some((path, old, new))
        }
        _ => None,
    }
}

/// The reason given to request_escalation.
pub fn escalation_reason(args: &str) -> String {
    serde_json::from_str::<Value>(args)
        .ok()
        .and_then(|v| v["reason"].as_str().map(str::trim).map(str::to_string))
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| "The request needs more than a small edit.".into())
}

pub fn definitions(has_design_system: bool) -> Vec<ToolDef> {
    let mut defs = vec![
        ToolDef::function(
            LIST_FILES,
            "List the project's files with their sizes in bytes.",
            json!({ "type": "object", "properties": {}, "additionalProperties": false }),
        ),
        ToolDef::function(
            READ_FILE,
            "Read a text file from the project. Read a file before editing it.",
            json!({
                "type": "object",
                "properties": { "path": { "type": "string", "description": "Path relative to the project, e.g. index.html or css/site.css" } },
                "required": ["path"],
                "additionalProperties": false
            }),
        ),
        ToolDef::function(
            WRITE_FILE,
            "Create a file or replace its whole content. Use for new files and large rewrites; use edit_file for small changes.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Path relative to the project" },
                    "content": { "type": "string", "description": "The complete new file content" }
                },
                "required": ["path", "content"],
                "additionalProperties": false
            }),
        ),
        ToolDef::function(
            EDIT_FILE,
            "Replace an exact piece of text in a file. old_string must match the file exactly (including whitespace and indentation) and be unique unless replace_all is true. Include enough surrounding lines to make it unique.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "old_string": { "type": "string", "description": "Exact text to replace" },
                    "new_string": { "type": "string", "description": "Replacement text" },
                    "replace_all": { "type": "boolean", "description": "Replace every occurrence (default false)" }
                },
                "required": ["path", "old_string", "new_string"],
                "additionalProperties": false
            }),
        ),
    ];
    defs.extend(motion::definitions(true));
    if has_design_system {
        defs.push(ToolDef::function(
            READ_DESIGN_SYSTEM,
            "Read the project's design system: its guide (voice, layout, components) and tokens.css (the CSS variables to use).",
            json!({ "type": "object", "properties": {}, "additionalProperties": false }),
        ));
    }
    defs
}

#[derive(Deserialize)]
struct PathArg {
    path: String,
}

#[derive(Deserialize)]
struct WriteArgs {
    path: String,
    content: String,
}

#[derive(Deserialize)]
struct EditArgs {
    path: String,
    old_string: String,
    new_string: String,
    #[serde(default)]
    replace_all: bool,
}

fn check_path(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_start_matches("./");
    safe_rel(trimmed).ok_or_else(|| {
        format!("`{raw}` is not allowed. Use a relative path inside the project, without `..`, and not a hidden file.")
    })
}

/// Lines added and removed going from `old` to `new`.
pub fn diffstat(old: &str, new: &str) -> (u32, u32) {
    let diff = TextDiff::from_lines(old, new);
    let (mut add, mut del) = (0u32, 0u32);
    for c in diff.iter_all_changes() {
        match c.tag() {
            ChangeTag::Insert => add += 1,
            ChangeTag::Delete => del += 1,
            ChangeTag::Equal => {}
        }
    }
    (add, del)
}

/// Write `text` to `path`, reporting the diffstat. Shared by write_file and
/// the artifact fallback.
pub fn write(fs: &dyn ProjectFs, raw_path: &str, text: &str) -> ToolOutput {
    let path = match check_path(raw_path) {
        Ok(p) => p,
        Err(e) => return ToolOutput::err(format!("Can't write {raw_path}"), e, None),
    };
    if !writable(&path) {
        return ToolOutput::err(
            format!("Can't write {path}"),
            format!(
                "{path} is not a text file. Write HTML, CSS, JS, JSON, SVG, Markdown or text files."
            ),
            Some(path),
        );
    }
    if path == kiln_motion::SPEC_FILE {
        return motion::write_spec_text(fs, text);
    }
    if let Some(why) = motion::refuse(fs, &path) {
        return ToolOutput::err(format!("Can't write {path}"), why, Some(path));
    }
    if text.len() > MAX_WRITE {
        return ToolOutput::err(
            format!("Can't write {path}"),
            format!(
                "{path} would be {} KB; the limit is {} KB. Split it into smaller files.",
                text.len() / 1024,
                MAX_WRITE / 1024
            ),
            Some(path),
        );
    }
    let old = match fs.read(&path) {
        Ok(o) => o,
        Err(e) => return ToolOutput::err(format!("Can't write {path}"), e.to_string(), Some(path)),
    };
    if old.as_deref() == Some(text) {
        return ToolOutput {
            ok: true,
            result: format!("{path} already has this content; nothing changed."),
            summary: format!("Wrote {path} (no change)"),
            path: Some(path),
            ..Default::default()
        };
    }
    if let Err(e) = fs.write(&path, text) {
        return ToolOutput::err(format!("Can't write {path}"), e.to_string(), Some(path));
    }
    let (added, removed) = diffstat(old.as_deref().unwrap_or(""), text);
    let created = old.is_none();
    ToolOutput {
        ok: true,
        result: format!(
            "{} {path} ({} lines).",
            if created { "Created" } else { "Replaced" },
            text.lines().count()
        ),
        summary: format!("{} {path}", if created { "Created" } else { "Wrote" }),
        path: Some(path),
        added,
        removed,
        wrote: true,
        ..Default::default()
    }
}

fn edit(fs: &dyn ProjectFs, a: EditArgs) -> ToolOutput {
    let path = match check_path(&a.path) {
        Ok(p) => p,
        Err(e) => return ToolOutput::err(format!("Can't edit {}", a.path), e, None),
    };
    let fail =
        |msg: String| ToolOutput::err(format!("Couldn't edit {path}"), msg, Some(path.clone()));
    let old = match fs.read(&path) {
        Ok(Some(t)) => t,
        Ok(None) => {
            return fail(format!(
                "{path} doesn't exist. Use write_file to create it."
            ));
        }
        Err(e) => return fail(e.to_string()),
    };
    if let Some(why) = motion::refuse(fs, &path) {
        return fail(why);
    }
    if a.old_string.is_empty() {
        return fail("old_string is empty. Give the exact text to replace.".into());
    }
    if a.old_string == a.new_string {
        return fail("old_string and new_string are the same.".into());
    }
    let count = old.matches(&a.old_string).count();
    if count == 0 {
        let hint = nearest_hint(&old, &a.old_string);
        return fail(format!(
            "old_string was not found in {path}. It must match exactly, including whitespace. Read the file again before retrying.{hint}"
        ));
    }
    if count > 1 && !a.replace_all {
        return fail(format!(
            "old_string appears {count} times in {path}. Include more surrounding text to make it unique, or set replace_all."
        ));
    }
    let new = if a.replace_all {
        old.replace(&a.old_string, &a.new_string)
    } else {
        old.replacen(&a.old_string, &a.new_string, 1)
    };
    if new.len() > MAX_WRITE {
        return fail(format!("the result would exceed {} KB", MAX_WRITE / 1024));
    }
    if path == kiln_motion::SPEC_FILE {
        return motion::write_spec_text(fs, &new);
    }
    if let Err(e) = fs.write(&path, &new) {
        return fail(e.to_string());
    }
    let (added, removed) = diffstat(&old, &new);
    ToolOutput {
        ok: true,
        result: format!(
            "Edited {path}: replaced {} occurrence{}.",
            if a.replace_all { count } else { 1 },
            if a.replace_all && count != 1 { "s" } else { "" }
        ),
        summary: format!("Edited {path}"),
        path: Some(path),
        added,
        removed,
        wrote: true,
        ..Default::default()
    }
}

/// When old_string isn't found, point at the line that looks closest to its
/// first line (usually an indentation or quote mismatch).
fn nearest_hint(text: &str, needle: &str) -> String {
    let first = needle
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim();
    if first.len() < 4 {
        return String::new();
    }
    let hit = text.lines().enumerate().find(|(_, l)| {
        l.contains(first) || (first.len() > 12 && l.trim().starts_with(&first[..12]))
    });
    match hit {
        Some((i, l)) => format!(
            " A similar line is at line {}: `{}`",
            i + 1,
            l.trim().chars().take(160).collect::<String>()
        ),
        None => String::new(),
    }
}

/// Run one tool call. Arguments are the JSON text the model sent.
pub fn run_tool(
    fs: &dyn ProjectFs,
    design: Option<&DesignDoc>,
    name: &str,
    args: &str,
) -> ToolOutput {
    let args = if args.trim().is_empty() { "{}" } else { args };
    let parsed: Result<Value, _> = serde_json::from_str(args);
    let bad_args = |e: String| {
        ToolOutput::err(
            format!("{name}: bad arguments"),
            format!(
                "the arguments for {name} are not valid JSON for this tool ({e}). Send a JSON object with the documented fields."
            ),
            None,
        )
    };
    let value = match parsed {
        Ok(v) => v,
        Err(e) => return bad_args(e.to_string()),
    };
    match name {
        LIST_FILES => match fs.list() {
            Ok(files) => {
                let lines: Vec<String> = files
                    .iter()
                    .map(|f| format!("{} ({} bytes)", f.path, f.size))
                    .collect();
                ToolOutput {
                    ok: true,
                    result: if lines.is_empty() {
                        "The project has no files yet.".into()
                    } else {
                        lines.join("\n")
                    },
                    summary: format!("Listed {} files", files.len()),
                    ..Default::default()
                }
            }
            Err(e) => ToolOutput::err("Couldn't list files", e.to_string(), None),
        },
        READ_FILE => {
            let a: PathArg = match serde_json::from_value(value) {
                Ok(a) => a,
                Err(e) => return bad_args(e.to_string()),
            };
            let path = match check_path(&a.path) {
                Ok(p) => p,
                Err(e) => return ToolOutput::err(format!("Can't read {}", a.path), e, None),
            };
            match fs.read(&path) {
                Ok(Some(text)) => {
                    let lines = text.lines().count();
                    let body = if text.len() > MAX_READ {
                        let mut cut = MAX_READ;
                        while !text.is_char_boundary(cut) {
                            cut -= 1;
                        }
                        format!(
                            "{}\n[… truncated: the file is {} KB]",
                            &text[..cut],
                            text.len() / 1024
                        )
                    } else {
                        text
                    };
                    ToolOutput {
                        ok: true,
                        result: body,
                        summary: format!("Read {path} · {lines} lines"),
                        path: Some(path),
                        ..Default::default()
                    }
                }
                Ok(None) => ToolOutput::err(
                    format!("Read {path}: not found"),
                    format!("{path} doesn't exist."),
                    Some(path),
                ),
                Err(e) => {
                    ToolOutput::err(format!("Couldn't read {path}"), e.to_string(), Some(path))
                }
            }
        }
        WRITE_FILE => match serde_json::from_value::<WriteArgs>(value) {
            Ok(a) => write(fs, &a.path, &a.content),
            Err(e) => bad_args(e.to_string()),
        },
        EDIT_FILE => match serde_json::from_value::<EditArgs>(value) {
            Ok(a) => edit(fs, a),
            Err(e) => bad_args(e.to_string()),
        },
        READ_DESIGN_SYSTEM => match design {
            Some(d) => ToolOutput {
                ok: true,
                result: format!(
                    "# Design system: {}\n\n{}\n\n## tokens.css (already linked from the project's pages)\n\n```css\n{}\n```",
                    d.name, d.guide, d.tokens
                ),
                summary: format!("Read design system {}", d.name),
                path: None,
                ..Default::default()
            },
            None => ToolOutput::err(
                "No design system",
                "this project has no design system.",
                None,
            ),
        },
        motion::READ_MOTION => motion::read(fs),
        motion::WRITE_MOTION => motion::write(fs, value),
        other => ToolOutput::err(
            format!("Unknown tool {other}"),
            format!(
                "there is no tool named {other}. Use list_files, read_file, write_file or edit_file."
            ),
            None,
        ),
    }
}

/// The path argument of a call, for showing "Writing index.html…" early.
pub fn path_of(args: &str) -> Option<String> {
    let v: Value = serde_json::from_str(args).ok()?;
    v.get("path")?
        .as_str()
        .map(|s| s.trim().trim_start_matches("./").to_string())
}

/// Arguments as stored with the tool call: long strings (file contents) trimmed.
pub fn trimmed_args(args: &str) -> String {
    fn trim(v: &mut Value) {
        match v {
            Value::String(s) if s.chars().count() > 300 => {
                let n = s.chars().count();
                *s = format!("{}… [{n} chars]", s.chars().take(200).collect::<String>());
            }
            Value::Object(o) => o.values_mut().for_each(trim),
            Value::Array(a) => a.iter_mut().for_each(trim),
            _ => {}
        }
    }
    match serde_json::from_str::<Value>(args) {
        Ok(mut v) => {
            trim(&mut v);
            v.to_string()
        }
        Err(_) => args.chars().take(500).collect(),
    }
}

/// Paths written in a run, in order of first write.
#[derive(Debug, Default, Clone)]
pub struct Written(pub BTreeSet<String>);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::FolderFs;

    fn fs() -> (tempfile::TempDir, FolderFs) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("index.html"),
            "<nav>\n  <a href=\"#a\">A</a>\n</nav>\n",
        )
        .unwrap();
        std::fs::create_dir(d.path().join(".kiln")).unwrap();
        std::fs::write(d.path().join(".kiln/project.json"), "{}").unwrap();
        let f = FolderFs::new(d.path());
        (d, f)
    }

    #[test]
    fn write_edit_read_list() {
        let (_d, f) = fs();
        let w = run_tool(
            &f,
            None,
            WRITE_FILE,
            r#"{"path":"css/site.css","content":"body{}\na{}\n"}"#,
        );
        assert!(w.ok && w.wrote, "{w:?}");
        assert_eq!(
            (w.added, w.removed, w.summary.as_str()),
            (2, 0, "Created css/site.css")
        );

        let e = run_tool(
            &f,
            None,
            EDIT_FILE,
            r##"{"path":"index.html","old_string":"  <a href=\"#a\">A</a>\n","new_string":"  <a href=\"#a\">A</a>\n  <a href=\"#j\">Journal</a>\n"}"##,
        );
        assert!(e.ok, "{e:?}");
        assert_eq!((e.added, e.removed), (1, 0));
        assert!(f.read("index.html").unwrap().unwrap().contains("Journal"));

        let l = run_tool(&f, None, LIST_FILES, "");
        assert!(l.result.contains("css/site.css") && l.result.contains("index.html"));
        assert!(!l.result.contains(".kiln"));

        let r = run_tool(&f, None, READ_FILE, r#"{"path":"./index.html"}"#);
        assert!(r.ok && r.result.contains("Journal"));
    }

    #[test]
    fn clear_errors() {
        let (_d, f) = fs();
        let e = run_tool(
            &f,
            None,
            EDIT_FILE,
            r##"{"path":"index.html","old_string":"<a href=\"#a\">B</a>","new_string":"x"}"##,
        );
        assert!(!e.ok && e.result.contains("not found"), "{}", e.result);
        let e = run_tool(
            &f,
            None,
            EDIT_FILE,
            r#"{"path":"index.html","old_string":"a","new_string":"b"}"#,
        );
        assert!(e.result.contains("appears"), "{}", e.result);
        let e = run_tool(
            &f,
            None,
            WRITE_FILE,
            r#"{"path":"../x.html","content":"x"}"#,
        );
        assert!(!e.ok && e.result.contains("not allowed"));
        let e = run_tool(
            &f,
            None,
            WRITE_FILE,
            r#"{"path":".kiln/project.json","content":"x"}"#,
        );
        assert!(!e.ok);
        let e = run_tool(&f, None, WRITE_FILE, r#"{"path":"logo.png","content":"x"}"#);
        assert!(e.result.contains("not a text file"));
        let e = run_tool(&f, None, WRITE_FILE, r#"{"path":"a.html""#);
        assert!(e.result.contains("not valid JSON"));
        let e = run_tool(&f, None, "delete_everything", "{}");
        assert!(e.result.contains("no tool named"));
        let e = run_tool(&f, None, READ_FILE, r#"{"path":"missing.css"}"#);
        assert!(!e.ok);
        // The edit hint points at the near miss.
        let e = run_tool(
            &f,
            None,
            EDIT_FILE,
            r##"{"path":"index.html","old_string":"<a href=\"#a\">A</a>\n</nav>X","new_string":"y"}"##,
        );
        assert!(e.result.contains("line 2"), "{}", e.result);
    }

    #[test]
    fn trims_long_args() {
        let long = "x".repeat(1000);
        let t = trimmed_args(&format!(r#"{{"path":"a.html","content":"{long}"}}"#));
        assert!(t.len() < 400 && t.contains("[1000 chars]") && t.contains("a.html"));
        assert_eq!(path_of(r#"{"path":"./a.html"}"#).as_deref(), Some("a.html"));
    }
}
