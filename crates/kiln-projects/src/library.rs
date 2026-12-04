//! The content library: skills, templates, craft guides and design systems.
//! Bundled content ships inside the binary (`resources/`); the user's own
//! skills, templates and design systems are plain folders under the library
//! root, so they can be read and edited outside Kiln.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use include_dir::{Dir, include_dir};
use kiln_store::ProjectKind;
use serde::{Deserialize, Serialize};

use crate::fsx::{is_ignored_name, safe_rel, write_atomic};
use crate::resources::{DesignSystem, Fonts, Swatches};
use crate::{ProjectError, Result, slugify};

static SKILLS: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../../resources/skills");
static TEMPLATES: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../../resources/templates");
static CRAFT: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../../resources/craft");
static DESIGN_SYSTEMS: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../../resources/design-systems");

/// Skill the agent follows when drafting a design system.
pub const DS_AUTHOR_SKILL: &str = "design-system-author";
/// Template a design-system draft starts from (a specimen page).
pub const DS_TEMPLATE: &str = "design-system";
/// Most text of a skill's references given to the agent.
const MAX_REFERENCES: usize = 12_000;
/// Largest file copied when importing a folder.
const MAX_IMPORT_FILE: u64 = 8 * 1024 * 1024;
/// Most files copied when importing a folder.
const MAX_IMPORT_FILES: usize = 400;

// ------------------------------------------------------------------- types

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Skill {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Library category, e.g. "Landing page", "Slides".
    pub category: String,
    /// Lucide icon name.
    pub icon: String,
    /// What the skill asks the user for.
    pub inputs: Vec<String>,
    /// Project types it works with.
    pub types: Vec<String>,
    /// Works best with a model that reads images.
    pub vision: bool,
    /// Thumbnail sketch for the library card.
    pub sketch: String,
    /// Shipped with Kiln (read-only).
    pub builtin: bool,
    /// Used by Kiln itself; not listed in the library.
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Template {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    /// Project type created from it.
    pub kind: ProjectKind,
    pub sketch: String,
    pub builtin: bool,
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CraftGuide {
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: String,
    /// Rough size added to every run (characters / 4).
    pub tokens: u32,
    /// On when the user hasn't chosen.
    pub default_on: bool,
}

/// A file in a library folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LibFile {
    pub path: String,
    #[cfg_attr(feature = "specta", specta(type = specta_typescript::Number))]
    pub size: u64,
}

/// What a folder offered for import holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FolderCheck {
    /// Folder name.
    pub folder: String,
    /// Suggested display name.
    pub name: String,
    /// Required files are there.
    pub ok: bool,
    pub rows: Vec<CheckRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CheckRow {
    pub path: String,
    pub found: bool,
    pub required: bool,
    pub note: String,
}

/// A skill written in the library's "Write new" form.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct NewSkill {
    pub name: String,
    pub category: String,
    /// When the agent should use it (the description).
    pub when: String,
    /// SKILL.md text; front matter is added if it has none.
    pub body: String,
}

/// A CSS custom property from tokens.css.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Token {
    pub name: String,
    pub value: String,
}

// ------------------------------------------------------------- front matter

/// Front matter of a Markdown file (`---` block of `key: value` lines; lists
/// as `[a, b]` or `- item` lines) and the body after it.
pub fn front_matter(text: &str) -> (BTreeMap<String, Vec<String>>, &str) {
    let mut map = BTreeMap::new();
    let t = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Some(rest) = t.strip_prefix("---") else {
        return (map, t);
    };
    let rest = rest.trim_start_matches([' ', '\t']);
    let Some(rest) = rest
        .strip_prefix('\n')
        .or_else(|| rest.strip_prefix("\r\n"))
    else {
        return (map, t);
    };
    let mut end = None;
    let mut off = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            end = Some((off, off + line.len()));
            break;
        }
        off += line.len();
    }
    let Some((head_end, body_start)) = end else {
        return (map, t);
    };
    let mut last: Option<String> = None;
    for line in rest[..head_end].lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let (Some(item), Some(key)) = (trimmed.strip_prefix("- "), last.as_ref()) {
            map.entry(key.clone())
                .or_insert_with(Vec::new)
                .push(unquote(item));
            continue;
        }
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim().to_string();
        let v = v.trim();
        let values = if let Some(inner) = v.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
            inner
                .split(',')
                .map(unquote)
                .filter(|x| !x.is_empty())
                .collect()
        } else if v.is_empty() {
            Vec::new()
        } else {
            vec![unquote(v)]
        };
        map.insert(key.clone(), values);
        last = Some(key);
    }
    (map, &rest[body_start..])
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    let q = s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')));
    if q {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

fn one(m: &BTreeMap<String, Vec<String>>, k: &str) -> Option<String> {
    m.get(k)
        .and_then(|v| v.first())
        .cloned()
        .filter(|s| !s.is_empty())
}

fn flag(m: &BTreeMap<String, Vec<String>>, k: &str) -> bool {
    one(m, k).is_some_and(|v| v == "true" || v == "yes")
}

/// First `# Heading` of a Markdown body.
fn heading(body: &str) -> Option<String> {
    body.lines()
        .find_map(|l| l.strip_prefix("# "))
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty())
}

/// First paragraph of prose (not a heading, list or table).
fn first_paragraph(body: &str) -> Option<String> {
    let mut para = String::new();
    for line in body.lines() {
        let l = line.trim();
        if l.is_empty() {
            if !para.is_empty() {
                break;
            }
            continue;
        }
        if l.starts_with('#') || l.starts_with('|') || l.starts_with('-') || l.starts_with('`') {
            if !para.is_empty() {
                break;
            }
            continue;
        }
        if !para.is_empty() {
            para.push(' ');
        }
        para.push_str(l);
    }
    (!para.is_empty()).then(|| clip(&para, 200))
}

fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max - 1).collect();
    out.push('…');
    out
}

fn title_case(slug: &str) -> String {
    slug.split(['-', '_', ' '])
        .filter(|w| !w.is_empty())
        .enumerate()
        .map(|(i, w)| {
            if i == 0 {
                let mut c = w.chars();
                c.next()
                    .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                    .unwrap_or_default()
            } else {
                w.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn skill_from(id: &str, doc: &str, builtin: bool) -> Skill {
    let (m, body) = front_matter(doc);
    let name = one(&m, "title")
        .or_else(|| heading(body))
        .or_else(|| one(&m, "name").map(|n| title_case(&n)))
        .unwrap_or_else(|| title_case(id));
    let category = one(&m, "category").unwrap_or_else(|| "Other".into());
    Skill {
        id: id.to_string(),
        description: one(&m, "description")
            .or_else(|| first_paragraph(body))
            .unwrap_or_default(),
        icon: one(&m, "icon").unwrap_or_else(|| "wand-sparkles".into()),
        inputs: m.get("inputs").cloned().unwrap_or_default(),
        types: m
            .get("project_types")
            .cloned()
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| vec![category.clone()]),
        vision: flag(&m, "vision"),
        sketch: one(&m, "sketch").unwrap_or_else(|| "landing".into()),
        hidden: flag(&m, "hidden"),
        category,
        name,
        builtin,
    }
}

fn template_from(id: &str, doc: &str, builtin: bool) -> Template {
    let (m, body) = front_matter(doc);
    let kind = one(&m, "kind")
        .map(|k| ProjectKind::parse(&k))
        .unwrap_or_default();
    Template {
        id: id.to_string(),
        name: one(&m, "title")
            .or_else(|| heading(body))
            .unwrap_or_else(|| title_case(id)),
        description: one(&m, "description")
            .or_else(|| first_paragraph(body))
            .unwrap_or_default(),
        category: one(&m, "category").unwrap_or_else(|| kind.label().to_string()),
        sketch: one(&m, "sketch").unwrap_or_else(|| "landing".into()),
        hidden: flag(&m, "hidden"),
        kind,
        builtin,
    }
}

// ------------------------------------------------------------------ tokens

/// Custom properties declared in a stylesheet, in order (later declarations of
/// the same name win in place).
pub fn parse_tokens(css: &str) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    // Strip comments.
    let mut clean = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(i) = rest.find("/*") {
        clean.push_str(&rest[..i]);
        match rest[i + 2..].find("*/") {
            Some(j) => rest = &rest[i + 2 + j + 2..],
            None => {
                rest = "";
                break;
            }
        }
    }
    clean.push_str(rest);
    let bytes = clean.as_bytes();
    let mut i = 0;
    while let Some(p) = clean[i..].find("--") {
        let start = i + p;
        // Must start a declaration: preceded by `{`, `;` or whitespace.
        let prev = clean[..start].trim_end().chars().last();
        if !matches!(prev, Some('{') | Some(';') | None) {
            i = start + 2;
            continue;
        }
        let mut j = start + 2;
        while j < bytes.len()
            && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'-' || bytes[j] == b'_')
        {
            j += 1;
        }
        let name = &clean[start..j];
        let after = clean[j..].trim_start();
        if name.len() <= 2 || !after.starts_with(':') {
            i = j;
            continue;
        }
        let vstart = clean.len() - after.len() + 1;
        // Value runs to `;` or `}` at depth 0.
        let mut depth = 0i32;
        let mut k = vstart;
        while k < bytes.len() {
            match bytes[k] {
                b'(' => depth += 1,
                b')' => depth -= 1,
                b';' | b'}' if depth <= 0 => break,
                _ => {}
            }
            k += 1;
        }
        let value = clean[vstart..k].trim().to_string();
        match seen.get(name) {
            Some(&idx) => out[idx].value = value,
            None => {
                seen.insert(name.to_string(), out.len());
                out.push(Token {
                    name: name.to_string(),
                    value,
                });
            }
        }
        i = k;
    }
    out
}

/// A token's value with `var(--x)` references followed (a few levels).
fn resolve(map: &HashMap<&str, &str>, name: &str) -> Option<String> {
    let mut v = (*map.get(name)?).to_string();
    for _ in 0..4 {
        let Some(i) = v.find("var(") else { break };
        let inner_end = v[i..].find(')').map(|e| i + e)?;
        let inner = &v[i + 4..inner_end];
        let (refname, fallback) = match inner.split_once(',') {
            Some((a, b)) => (a.trim(), Some(b.trim())),
            None => (inner.trim(), None),
        };
        let sub = map
            .get(refname)
            .map(|s| s.to_string())
            .or_else(|| fallback.map(str::to_string))?;
        v = format!("{}{}{}", &v[..i], sub, &v[inner_end + 1..]);
    }
    Some(v)
}

fn hex_luma(c: &str) -> Option<f32> {
    let h = c.trim().strip_prefix('#')?;
    let (r, g, b) = match h.len() {
        3 | 4 => {
            let d = |i: usize| u8::from_str_radix(&h[i..i + 1].repeat(2), 16).ok();
            (d(0)?, d(1)?, d(2)?)
        }
        6 | 8 => {
            let d = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
            (d(0)?, d(2)?, d(4)?)
        }
        _ => return None,
    };
    Some((0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0)
}

/// A manifest for a design system that has none, from its tokens.
pub fn manifest_from(id: &str, name: &str, description: &str, tokens: &str) -> DesignSystem {
    let toks = parse_tokens(tokens);
    let map: HashMap<&str, &str> = toks
        .iter()
        .map(|t| (t.name.as_str(), t.value.as_str()))
        .collect();
    let get = |n: &str, d: &str| resolve(&map, n).unwrap_or_else(|| d.to_string());
    let bg = get("--color-bg", "#ffffff");
    let radius = resolve(&map, "--radius-md")
        .and_then(|r| {
            r.trim()
                .strip_suffix("px")
                .and_then(|n| n.trim().parse::<f32>().ok())
        })
        .map(|r| r.round() as u32)
        .unwrap_or(8);
    DesignSystem {
        id: id.to_string(),
        name: name.to_string(),
        description: description.to_string(),
        mode: if hex_luma(&bg).is_some_and(|l| l < 0.5) {
            "dark"
        } else {
            "light"
        }
        .into(),
        swatches: Swatches {
            surface: get("--color-surface", &bg),
            text: get("--color-text", "#111111"),
            muted: get("--color-muted", "#666666"),
            accent: get("--color-accent", "#2563eb"),
            soft: get("--color-accent-soft", "#dbeafe"),
            bg,
        },
        fonts: Fonts {
            display: get("--font-display", "system-ui, sans-serif"),
            body: get("--font-body", "system-ui, sans-serif"),
        },
        radius,
        builtin: false,
    }
}

// ------------------------------------------------------------------ library

/// The user's library folder and the bundled content.
#[derive(Debug, Clone)]
pub struct Library {
    root: PathBuf,
}

/// Which kind of library folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shelf {
    Skills,
    Templates,
    DesignSystems,
}

impl Shelf {
    fn dir(self) -> &'static str {
        match self {
            Self::Skills => "skills",
            Self::Templates => "templates",
            Self::DesignSystems => "design-systems",
        }
    }
}

fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
}

fn bundled_files(dir: &'static Dir<'static>) -> Vec<LibFile> {
    let mut out = Vec::new();
    fn walk(d: &'static Dir<'static>, base: &Path, out: &mut Vec<LibFile>) {
        for f in d.files() {
            if let Ok(rel) = f.path().strip_prefix(base) {
                out.push(LibFile {
                    path: rel.to_string_lossy().replace('\\', "/"),
                    size: f.contents().len() as u64,
                });
            }
        }
        for sub in d.dirs() {
            walk(sub, base, out);
        }
    }
    walk(dir, dir.path(), &mut out);
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

fn disk_files(root: &Path) -> Vec<LibFile> {
    let Ok((walked, _)) = crate::fsx::walk(root, MAX_IMPORT_FILES) else {
        return Vec::new();
    };
    let mut out: Vec<LibFile> = walked
        .into_iter()
        .map(|w| LibFile {
            size: w.meta.len(),
            path: w.rel,
        })
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// Copy a folder's files (skipping hidden and ignored ones) into `dest`.
fn copy_folder(src: &Path, dest: &Path) -> Result<usize> {
    let (walked, truncated) = crate::fsx::walk(src, MAX_IMPORT_FILES)?;
    if truncated {
        return Err(ProjectError::Invalid(format!(
            "The folder has more than {MAX_IMPORT_FILES} files."
        )));
    }
    std::fs::create_dir_all(dest)?;
    let mut n = 0;
    for w in walked {
        if w.meta.len() > MAX_IMPORT_FILE {
            continue;
        }
        let bytes = std::fs::read(src.join(&w.rel))?;
        write_atomic(&dest.join(&w.rel), &bytes)?;
        n += 1;
    }
    Ok(n)
}

fn folder_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn count_files(dir: &Path) -> usize {
    crate::fsx::walk(dir, MAX_IMPORT_FILES)
        .map(|(w, _)| w.len())
        .unwrap_or(0)
}

fn plural(n: usize, one: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {one}s")
    }
}

impl Library {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn shelf(&self, s: Shelf) -> PathBuf {
        self.root.join(s.dir())
    }

    /// The user's folders on a shelf, by id.
    fn user_dirs(&self, s: Shelf) -> Vec<(String, PathBuf)> {
        let Ok(rd) = std::fs::read_dir(self.shelf(s)) else {
            return Vec::new();
        };
        let mut out: Vec<(String, PathBuf)> = rd
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| {
                let id = e.file_name().to_string_lossy().to_string();
                (is_id(&id) && !is_ignored_name(&id)).then(|| (id, e.path()))
            })
            .collect();
        out.sort();
        out
    }

    /// A free id for a new folder on a shelf (bundled ids count as taken).
    fn free_id(&self, s: Shelf, name: &str) -> String {
        let base = {
            let b = slugify(name);
            if b.is_empty() {
                "untitled".to_string()
            } else {
                b
            }
        };
        let taken = |id: &str| {
            self.shelf(s).join(id).exists()
                || match s {
                    Shelf::Skills => SKILLS.get_dir(id).is_some(),
                    Shelf::Templates => TEMPLATES.get_dir(id).is_some(),
                    Shelf::DesignSystems => DESIGN_SYSTEMS.get_dir(id).is_some(),
                }
        };
        if !taken(&base) {
            return base;
        }
        (2..)
            .map(|n| format!("{base}-{n}"))
            .find(|c| !taken(c))
            .unwrap_or(base)
    }

    // -------------------------------------------------------------- skills

    pub fn skills(&self) -> Vec<Skill> {
        let mut out: Vec<Skill> = SKILLS
            .dirs()
            .filter_map(|d| {
                let id = folder_name(d.path());
                let doc = d.get_file(d.path().join("SKILL.md"))?.contents_utf8()?;
                Some(skill_from(&id, doc, true))
            })
            .collect();
        for (id, dir) in self.user_dirs(Shelf::Skills) {
            if out.iter().any(|s| s.id == id) {
                continue;
            }
            if let Ok(doc) = std::fs::read_to_string(dir.join("SKILL.md")) {
                out.push(skill_from(&id, &doc, false));
            }
        }
        out.sort_by(|a, b| {
            a.builtin
                .cmp(&b.builtin)
                .reverse()
                .then(a.name.cmp(&b.name))
        });
        out
    }

    pub fn skill(&self, id: &str) -> Option<Skill> {
        self.skills().into_iter().find(|s| s.id == id)
    }

    /// SKILL.md as written.
    pub fn skill_doc(&self, id: &str) -> Option<String> {
        if !is_id(id) {
            return None;
        }
        if let Some(f) = SKILLS.get_file(format!("{id}/SKILL.md")) {
            return f.contents_utf8().map(str::to_string);
        }
        std::fs::read_to_string(self.shelf(Shelf::Skills).join(id).join("SKILL.md")).ok()
    }

    pub fn skill_files(&self, id: &str) -> Vec<LibFile> {
        if !is_id(id) {
            return Vec::new();
        }
        match SKILLS.get_dir(id) {
            Some(d) => bundled_files(d),
            None => disk_files(&self.shelf(Shelf::Skills).join(id)),
        }
    }

    /// The user's folder for a skill they added.
    pub fn skill_folder(&self, id: &str) -> Option<PathBuf> {
        let p = self.shelf(Shelf::Skills).join(id);
        (is_id(id) && SKILLS.get_dir(id).is_none() && p.is_dir()).then_some(p)
    }

    /// What the agent reads: the skill's instructions (no front matter) and its
    /// Markdown references, cut to a size.
    pub fn skill_instructions(&self, id: &str) -> Option<(String, String)> {
        let skill = self.skill(id)?;
        let doc = self.skill_doc(id)?;
        let (_, body) = front_matter(&doc);
        let mut text = body.trim().to_string();
        let mut budget = MAX_REFERENCES;
        for f in self.skill_files(id) {
            if !f.path.starts_with("references/") || !f.path.ends_with(".md") || budget == 0 {
                continue;
            }
            let content = match SKILLS.get_file(format!("{id}/{}", f.path)) {
                Some(b) => b.contents_utf8().map(str::to_string),
                None => {
                    std::fs::read_to_string(self.shelf(Shelf::Skills).join(id).join(&f.path)).ok()
                }
            };
            if let Some(c) = content {
                let c: String = c.chars().take(budget).collect();
                budget = budget.saturating_sub(c.len());
                text.push_str(&format!("\n\n### Reference: {}\n{}", f.path, c.trim()));
            }
        }
        Some((skill.name, text))
    }

    /// Check a folder offered as a skill.
    pub fn check_skill_folder(&self, path: &Path) -> Result<FolderCheck> {
        if !path.is_dir() {
            return Err(ProjectError::NotFound(path.display().to_string()));
        }
        let doc = std::fs::read_to_string(path.join("SKILL.md")).ok();
        let (name, desc_ok) = match &doc {
            Some(d) => {
                let s = skill_from(&slugify(&folder_name(path)), d, false);
                (s.name, !s.description.is_empty())
            }
            None => (title_case(&folder_name(path)), false),
        };
        let refs = count_files(&path.join("references"));
        let assets = count_files(&path.join("assets"));
        let rows = vec![
            CheckRow {
                path: "SKILL.md".into(),
                found: doc.is_some(),
                required: true,
                note: match (&doc, desc_ok) {
                    (None, _) => "Missing · required".into(),
                    (Some(_), true) => "name + description found".into(),
                    (Some(_), false) => "No description · the first paragraph is used".into(),
                },
            },
            CheckRow {
                path: "references/".into(),
                found: refs > 0,
                required: false,
                note: if refs > 0 {
                    plural(refs, "file")
                } else {
                    "Not found · optional".into()
                },
            },
            CheckRow {
                path: "assets/".into(),
                found: assets > 0,
                required: false,
                note: if assets > 0 {
                    plural(assets, "file")
                } else {
                    "Not found · optional".into()
                },
            },
        ];
        Ok(FolderCheck {
            folder: folder_name(path),
            name,
            ok: doc.is_some(),
            rows,
        })
    }

    /// Copy a skill folder into the library.
    pub fn import_skill(&self, path: &Path) -> Result<Skill> {
        let check = self.check_skill_folder(path)?;
        if !check.ok {
            return Err(ProjectError::Invalid("The folder has no SKILL.md.".into()));
        }
        let id = self.free_id(Shelf::Skills, &check.folder);
        let dest = self.shelf(Shelf::Skills).join(&id);
        if let Err(e) = copy_folder(path, &dest) {
            let _ = std::fs::remove_dir_all(&dest);
            return Err(e);
        }
        self.skill(&id).ok_or_else(|| ProjectError::NotFound(id))
    }

    /// Write a new skill from the library form.
    pub fn write_skill(&self, input: &NewSkill) -> Result<Skill> {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(ProjectError::Invalid("Give the skill a name.".into()));
        }
        if input.body.trim().is_empty() {
            return Err(ProjectError::Invalid(
                "Write the skill's instructions.".into(),
            ));
        }
        let id = self.free_id(Shelf::Skills, name);
        let (m, body) = front_matter(&input.body);
        let one_line = |s: &str| s.replace(['\n', '\r'], " ").trim().to_string();
        let mut doc = String::from("---\n");
        doc.push_str(&format!("name: {id}\ntitle: {}\n", one_line(name)));
        let when = one(&m, "description").unwrap_or_else(|| one_line(&input.when));
        if !when.is_empty() {
            doc.push_str(&format!("description: {}\n", one_line(&when)));
        }
        let cat = one_line(&input.category);
        if !cat.is_empty() {
            doc.push_str(&format!("category: {cat}\n"));
        }
        doc.push_str("---\n\n");
        doc.push_str(body.trim_start());
        if !doc.ends_with('\n') {
            doc.push('\n');
        }
        let dir = self.shelf(Shelf::Skills).join(&id);
        std::fs::create_dir_all(&dir)?;
        write_atomic(&dir.join("SKILL.md"), doc.as_bytes())?;
        self.skill(&id).ok_or_else(|| ProjectError::NotFound(id))
    }

    /// Move a user skill to the Trash.
    pub fn delete_skill(&self, id: &str) -> Result<()> {
        let dir = self
            .skill_folder(id)
            .ok_or_else(|| ProjectError::Invalid("Bundled skills can't be deleted.".into()))?;
        trash::delete(&dir).map_err(|e| ProjectError::Invalid(e.to_string()))
    }

    // ----------------------------------------------------------- templates

    pub fn templates(&self) -> Vec<Template> {
        let mut out: Vec<Template> = TEMPLATES
            .dirs()
            .map(|d| {
                let id = folder_name(d.path());
                let doc = d
                    .get_file(d.path().join("TEMPLATE.md"))
                    .and_then(|f| f.contents_utf8())
                    .unwrap_or("");
                template_from(&id, doc, true)
            })
            .collect();
        for (id, dir) in self.user_dirs(Shelf::Templates) {
            if out.iter().any(|t| t.id == id) || !dir.join("index.html").is_file() {
                continue;
            }
            let doc = std::fs::read_to_string(dir.join("TEMPLATE.md")).unwrap_or_default();
            out.push(template_from(&id, &doc, false));
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    pub fn template(&self, id: &str) -> Option<Template> {
        self.templates().into_iter().find(|t| t.id == id)
    }

    pub fn template_doc(&self, id: &str) -> Option<String> {
        if !is_id(id) {
            return None;
        }
        if let Some(d) = TEMPLATES.get_dir(id) {
            return Some(
                d.get_file(d.path().join("TEMPLATE.md"))
                    .and_then(|f| f.contents_utf8())
                    .unwrap_or("")
                    .to_string(),
            );
        }
        std::fs::read_to_string(self.shelf(Shelf::Templates).join(id).join("TEMPLATE.md")).ok()
    }

    pub fn template_listing(&self, id: &str) -> Vec<LibFile> {
        if !is_id(id) {
            return Vec::new();
        }
        match TEMPLATES.get_dir(id) {
            Some(d) => bundled_files(d),
            None => disk_files(&self.shelf(Shelf::Templates).join(id)),
        }
    }

    /// The files a project starts with: (relative path, contents). TEMPLATE.md
    /// and preview images stay in the library.
    pub fn template_files(&self, id: &str) -> Vec<(String, Cow<'static, [u8]>)> {
        if !is_id(id) {
            return Vec::new();
        }
        let keep = |rel: &str| rel != "TEMPLATE.md" && !rel.starts_with("preview.");
        if let Some(dir) = TEMPLATES.get_dir(id) {
            let mut out = Vec::new();
            fn collect(
                d: &'static Dir<'static>,
                base: &Path,
                out: &mut Vec<(String, Cow<'static, [u8]>)>,
            ) {
                for f in d.files() {
                    if let Ok(rel) = f.path().strip_prefix(base) {
                        out.push((
                            rel.to_string_lossy().replace('\\', "/"),
                            Cow::Borrowed(f.contents()),
                        ));
                    }
                }
                for sub in d.dirs() {
                    collect(sub, base, out);
                }
            }
            collect(dir, dir.path(), &mut out);
            out.retain(|(r, _)| keep(r));
            out.sort_by(|a, b| a.0.cmp(&b.0));
            return out;
        }
        let root = self.shelf(Shelf::Templates).join(id);
        disk_files(&root)
            .into_iter()
            .filter(|f| keep(&f.path))
            .filter_map(|f| {
                let bytes = std::fs::read(root.join(&f.path)).ok()?;
                Some((f.path, Cow::Owned(bytes)))
            })
            .collect()
    }

    // --------------------------------------------------------------- craft

    pub fn craft_guides(&self) -> Vec<CraftGuide> {
        let mut out: Vec<(u32, CraftGuide)> = CRAFT
            .files()
            .filter_map(|f| {
                let id = f.path().file_stem()?.to_string_lossy().to_string();
                let doc = f.contents_utf8()?;
                let (m, body) = front_matter(doc);
                let order = one(&m, "order").and_then(|o| o.parse().ok()).unwrap_or(99);
                Some((
                    order,
                    CraftGuide {
                        name: one(&m, "title")
                            .or_else(|| heading(body))
                            .unwrap_or_else(|| title_case(&id)),
                        description: one(&m, "description").unwrap_or_default(),
                        icon: one(&m, "icon").unwrap_or_else(|| "ruler".into()),
                        tokens: (body.trim().len() as u32).div_ceil(4),
                        default_on: flag(&m, "default"),
                        id,
                    },
                ))
            })
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.name.cmp(&b.1.name)));
        out.into_iter().map(|(_, g)| g).collect()
    }

    /// A guide's text without front matter.
    pub fn craft_text(&self, id: &str) -> Option<String> {
        let f = CRAFT.get_file(format!("{id}.md"))?;
        let (_, body) = front_matter(f.contents_utf8()?);
        Some(body.trim().to_string())
    }

    // ------------------------------------------------------ design systems

    fn user_design_system(&self, id: &str, dir: &Path) -> Option<DesignSystem> {
        if !dir.join("DESIGN.md").is_file() {
            return None;
        }
        let manifest = std::fs::read(dir.join("manifest.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<DesignSystem>(&b).ok());
        let mut ds = match manifest {
            Some(m) => m,
            None => {
                let guide = std::fs::read_to_string(dir.join("DESIGN.md")).unwrap_or_default();
                let tokens = std::fs::read_to_string(dir.join("tokens.css")).unwrap_or_default();
                manifest_from(
                    id,
                    &heading(&guide).unwrap_or_else(|| title_case(id)),
                    &first_paragraph(&guide).unwrap_or_default(),
                    &tokens,
                )
            }
        };
        ds.id = id.to_string();
        ds.builtin = false;
        Some(ds)
    }

    /// Bundled systems first, then the user's, each by name.
    pub fn design_systems(&self) -> Vec<DesignSystem> {
        let mut out: Vec<DesignSystem> = DESIGN_SYSTEMS
            .dirs()
            .filter_map(|d| {
                let manifest = d.get_file(d.path().join("manifest.json"))?;
                match serde_json::from_slice::<DesignSystem>(manifest.contents()) {
                    Ok(mut ds) => {
                        ds.builtin = true;
                        Some(ds)
                    }
                    Err(e) => {
                        tracing::error!(dir = %d.path().display(), %e, "bad design system manifest");
                        None
                    }
                }
            })
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        let mut mine: Vec<DesignSystem> = self
            .user_dirs(Shelf::DesignSystems)
            .into_iter()
            .filter(|(id, _)| DESIGN_SYSTEMS.get_dir(id).is_none())
            .filter_map(|(id, dir)| self.user_design_system(&id, &dir))
            .collect();
        mine.sort_by(|a, b| a.name.cmp(&b.name));
        out.extend(mine);
        out
    }

    pub fn design_system(&self, id: &str) -> Option<DesignSystem> {
        if !is_id(id) {
            return None;
        }
        if DESIGN_SYSTEMS.get_dir(id).is_some() {
            return self.design_systems().into_iter().find(|d| d.id == id);
        }
        self.user_design_system(id, &self.shelf(Shelf::DesignSystems).join(id))
    }

    /// A design system's file (`tokens.css`, `DESIGN.md`, …).
    pub fn design_file(&self, id: &str, name: &str) -> Option<String> {
        if !is_id(id) {
            return None;
        }
        let rel = safe_rel(name)?;
        if DESIGN_SYSTEMS.get_dir(id).is_some() {
            return DESIGN_SYSTEMS
                .get_file(format!("{id}/{rel}"))
                .and_then(|f| f.contents_utf8())
                .map(str::to_string);
        }
        std::fs::read_to_string(self.shelf(Shelf::DesignSystems).join(id).join(rel)).ok()
    }

    pub fn design_files(&self, id: &str) -> Vec<LibFile> {
        if !is_id(id) {
            return Vec::new();
        }
        match DESIGN_SYSTEMS.get_dir(id) {
            Some(d) => bundled_files(d),
            None => disk_files(&self.shelf(Shelf::DesignSystems).join(id)),
        }
    }

    /// The user's folder for a design system they added.
    pub fn design_folder(&self, id: &str) -> Option<PathBuf> {
        let p = self.shelf(Shelf::DesignSystems).join(id);
        (is_id(id) && DESIGN_SYSTEMS.get_dir(id).is_none() && p.is_dir()).then_some(p)
    }

    /// Every file of a design system, for copying into a draft project.
    pub fn design_contents(&self, id: &str) -> Vec<(String, Vec<u8>)> {
        if !is_id(id) {
            return Vec::new();
        }
        if let Some(d) = DESIGN_SYSTEMS.get_dir(id) {
            return bundled_files(d)
                .into_iter()
                .filter_map(|f| {
                    let b = DESIGN_SYSTEMS.get_file(format!("{id}/{}", f.path))?;
                    Some((f.path, b.contents().to_vec()))
                })
                .collect();
        }
        let root = self.shelf(Shelf::DesignSystems).join(id);
        disk_files(&root)
            .into_iter()
            .filter_map(|f| Some((f.path.clone(), std::fs::read(root.join(&f.path)).ok()?)))
            .collect()
    }

    /// Check a folder offered as a design system.
    pub fn check_design_folder(&self, path: &Path) -> Result<FolderCheck> {
        if !path.is_dir() {
            return Err(ProjectError::NotFound(path.display().to_string()));
        }
        let guide = std::fs::read_to_string(path.join("DESIGN.md")).ok();
        let tokens = std::fs::read_to_string(path.join("tokens.css")).ok();
        let assets = count_files(&path.join("assets"));
        let manifest = path.join("manifest.json").is_file();
        let name = guide
            .as_deref()
            .and_then(|g| heading(front_matter(g).1))
            .unwrap_or_else(|| title_case(&folder_name(path)));
        let words = guide
            .as_deref()
            .map(|g| g.split_whitespace().count())
            .unwrap_or(0);
        let rows = vec![
            CheckRow {
                path: "DESIGN.md".into(),
                found: guide.is_some(),
                required: true,
                note: if guide.is_some() {
                    format!("Required · {} words", group(words))
                } else {
                    "Missing · required".into()
                },
            },
            CheckRow {
                path: "tokens.css".into(),
                found: tokens.is_some(),
                required: false,
                note: match &tokens {
                    Some(t) => format!("{} custom properties", parse_tokens(t).len()),
                    None => "Not found · optional".into(),
                },
            },
            CheckRow {
                path: "assets/".into(),
                found: assets > 0,
                required: false,
                note: if assets > 0 {
                    plural(assets, "file")
                } else {
                    "Not found · optional".into()
                },
            },
            CheckRow {
                path: "manifest.json".into(),
                found: manifest,
                required: false,
                note: if manifest {
                    "Found".into()
                } else {
                    "Missing · optional, Kiln makes one".into()
                },
            },
        ];
        Ok(FolderCheck {
            folder: folder_name(path),
            name,
            ok: guide.is_some(),
            rows,
        })
    }

    /// Copy a design-system folder into the library, named `name`.
    pub fn import_design_system(&self, path: &Path, name: &str) -> Result<DesignSystem> {
        let check = self.check_design_folder(path)?;
        if !check.ok {
            return Err(ProjectError::Invalid("The folder has no DESIGN.md.".into()));
        }
        let name = if name.trim().is_empty() {
            check.name.clone()
        } else {
            name.trim().to_string()
        };
        let id = self.free_id(Shelf::DesignSystems, &name);
        let dest = self.shelf(Shelf::DesignSystems).join(&id);
        let result = (|| -> Result<DesignSystem> {
            copy_folder(path, &dest)?;
            self.write_manifest(&id, &name, None)
        })();
        if result.is_err() {
            let _ = std::fs::remove_dir_all(&dest);
        }
        result
    }

    /// Write (or refresh) a user design system's manifest from its files.
    fn write_manifest(
        &self,
        id: &str,
        name: &str,
        description: Option<&str>,
    ) -> Result<DesignSystem> {
        let dir = self.shelf(Shelf::DesignSystems).join(id);
        let guide = std::fs::read_to_string(dir.join("DESIGN.md")).unwrap_or_default();
        let tokens = std::fs::read_to_string(dir.join("tokens.css")).unwrap_or_default();
        let old = std::fs::read(dir.join("manifest.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<DesignSystem>(&b).ok());
        let desc = description
            .map(str::to_string)
            .or_else(|| {
                old.as_ref()
                    .map(|o| o.description.clone())
                    .filter(|d| !d.is_empty())
            })
            .or_else(|| first_paragraph(front_matter(&guide).1))
            .unwrap_or_default();
        let ds = manifest_from(id, name, &desc, &tokens);
        let mut json = serde_json::to_vec_pretty(&ManifestOut::from(&ds))?;
        json.push(b'\n');
        write_atomic(&dir.join("manifest.json"), &json)?;
        Ok(ds)
    }

    /// Save a draft project's DESIGN.md, tokens.css and assets/ as design system
    /// `id` (created if new, replaced otherwise). Returns the system.
    pub fn save_design_system(
        &self,
        id: &str,
        project_root: &Path,
        fallback_name: &str,
    ) -> Result<DesignSystem> {
        if !is_id(id) || DESIGN_SYSTEMS.get_dir(id).is_some() {
            return Err(ProjectError::Invalid(
                "That design system can't be changed.".into(),
            ));
        }
        let guide = std::fs::read_to_string(project_root.join("DESIGN.md"))
            .map_err(|_| ProjectError::Invalid("The draft has no DESIGN.md yet.".into()))?;
        if guide.trim().is_empty() {
            return Err(ProjectError::Invalid("DESIGN.md is empty.".into()));
        }
        let dir = self.shelf(Shelf::DesignSystems).join(id);
        let staging = self
            .shelf(Shelf::DesignSystems)
            .join(format!(".{id}.saving"));
        let _ = std::fs::remove_dir_all(&staging);
        std::fs::create_dir_all(&staging)?;
        let result = (|| -> Result<()> {
            write_atomic(&staging.join("DESIGN.md"), guide.as_bytes())?;
            if let Ok(t) = std::fs::read(project_root.join("tokens.css")) {
                write_atomic(&staging.join("tokens.css"), &t)?;
            }
            if project_root.join("assets").is_dir() {
                copy_folder(&project_root.join("assets"), &staging.join("assets"))?;
            }
            if let Ok(m) = std::fs::read(dir.join("manifest.json")) {
                write_atomic(&staging.join("manifest.json"), &m)?;
            }
            Ok(())
        })();
        if let Err(e) = result {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        std::fs::rename(&staging, &dir)?;
        let name = heading(front_matter(&guide).1).unwrap_or_else(|| fallback_name.to_string());
        self.write_manifest(id, &name, None)
    }

    /// A free id for a new design system named `name`.
    pub fn new_design_id(&self, name: &str) -> String {
        self.free_id(Shelf::DesignSystems, name)
    }

    /// Move a user design system to the Trash.
    pub fn delete_design_system(&self, id: &str) -> Result<()> {
        let dir = self.design_folder(id).ok_or_else(|| {
            ProjectError::Invalid("Bundled design systems can't be deleted.".into())
        })?;
        trash::delete(&dir).map_err(|e| ProjectError::Invalid(e.to_string()))
    }
}

/// Thousands separators for a word count.
fn group(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// manifest.json as written (no `builtin`).
#[derive(Serialize)]
struct ManifestOut<'a> {
    id: &'a str,
    name: &'a str,
    description: &'a str,
    mode: &'a str,
    swatches: &'a Swatches,
    fonts: &'a Fonts,
    radius: u32,
}

impl<'a> From<&'a DesignSystem> for ManifestOut<'a> {
    fn from(d: &'a DesignSystem) -> Self {
        Self {
            id: &d.id,
            name: &d.name,
            description: &d.description,
            mode: &d.mode,
            swatches: &d.swatches,
            fonts: &d.fonts,
            radius: d.radius,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn front_matter_reads_keys_lists_and_body() {
        let doc = "---\nname: pitch-deck\ntitle: \"Pitch deck\"\nproject_types: [Slides, Prototype]\ninputs:\n  - Company and raise\n  - Slide count\nvision: true\n---\n\n# Pitch deck\nBody.\n";
        let (m, body) = front_matter(doc);
        assert_eq!(one(&m, "title").as_deref(), Some("Pitch deck"));
        assert_eq!(m["project_types"], vec!["Slides", "Prototype"]);
        assert_eq!(m["inputs"], vec!["Company and raise", "Slide count"]);
        assert!(flag(&m, "vision"));
        assert_eq!(body, "\n# Pitch deck\nBody.\n");
        let (m, body) = front_matter("# No front matter\n");
        assert!(m.is_empty());
        assert_eq!(body, "# No front matter\n");
    }

    #[test]
    fn tokens_parse_and_make_a_manifest() {
        let css = ":root {\n  /* brand */\n  --brand: #0b1220;\n  --color-bg: var(--brand);\n  --color-text: #e5e7eb;\n  --color-accent: #22d3ee;\n  --font-display: \"Inter\", system-ui;\n  --radius-md: 10px;\n  --shadow: 0 1px 2px rgb(0 0 0 / .2), 0 0 0 1px red;\n}\n.x { color: var(--color-text); }\n";
        let t = parse_tokens(css);
        assert_eq!(t.len(), 7);
        assert_eq!(t[6].value, "0 1px 2px rgb(0 0 0 / .2), 0 0 0 1px red");
        let ds = manifest_from("night", "Night", "", css);
        assert_eq!(ds.mode, "dark");
        assert_eq!(ds.swatches.bg, "#0b1220");
        assert_eq!(ds.swatches.accent, "#22d3ee");
        assert_eq!(ds.fonts.display, "\"Inter\", system-ui");
        assert_eq!(ds.radius, 10);
    }

    #[test]
    fn bundled_content_is_complete() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::new(dir.path());
        let skills = lib.skills();
        assert!(skills.iter().filter(|s| !s.hidden).count() >= 10);
        for s in &skills {
            assert!(
                s.builtin && !s.description.is_empty() && !s.category.is_empty(),
                "{}",
                s.id
            );
            assert!(
                lib.skill_instructions(&s.id)
                    .is_some_and(|(_, b)| b.len() > 200),
                "{}",
                s.id
            );
        }
        assert!(lib.skill(DS_AUTHOR_SKILL).is_some_and(|s| s.hidden));
        let templates = lib.templates();
        assert!(templates.iter().filter(|t| !t.hidden).count() >= 7);
        for t in &templates {
            let files = lib.template_files(&t.id);
            assert!(files.iter().any(|(p, _)| p == "index.html"), "{}", t.id);
            assert!(!files.iter().any(|(p, _)| p == "TEMPLATE.md"));
        }
        assert!(lib.template(DS_TEMPLATE).is_some_and(|t| t.hidden));
        let craft = lib.craft_guides();
        assert_eq!(craft.len(), 8);
        assert!(craft.iter().filter(|c| c.default_on).count() >= 3);
        assert!(
            craft
                .iter()
                .all(|c| lib.craft_text(&c.id).is_some_and(|t| t.len() > 300))
        );
    }

    #[test]
    fn skills_import_write_and_delete() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::new(dir.path().join("lib"));
        let src = dir.path().join("Release Notes");
        std::fs::create_dir_all(src.join("references")).unwrap();
        std::fs::write(src.join("SKILL.md"), "---\nname: release-notes\ndescription: Changelog page.\ncategory: Marketing\n---\n\n# Release notes\nGroup by version.\n").unwrap();
        std::fs::write(src.join("references/tone.md"), "Short and plain.").unwrap();
        let check = lib.check_skill_folder(&src).unwrap();
        assert!(check.ok);
        assert_eq!(check.rows[1].note, "1 file");
        assert!(!check.rows[2].found);
        let s = lib.import_skill(&src).unwrap();
        assert_eq!(
            (s.id.as_str(), s.name.as_str(), s.builtin),
            ("release-notes", "Release notes", false)
        );
        let (_, text) = lib.skill_instructions(&s.id).unwrap();
        assert!(
            text.contains("Group by version.") && text.contains("Reference: references/tone.md")
        );
        // A second import gets a fresh id; bundled ids are taken.
        assert_eq!(lib.import_skill(&src).unwrap().id, "release-notes-2");
        let w = lib
            .write_skill(&NewSkill {
                name: "Pitch deck".into(),
                category: "Slides".into(),
                when: "Investor decks.".into(),
                body: "# Mine\n1. One idea per slide.".into(),
            })
            .unwrap();
        assert_eq!(w.id, "pitch-deck-2");
        assert_eq!(w.description, "Investor decks.");
        assert!(
            lib.skill_doc(&w.id)
                .unwrap()
                .starts_with("---\nname: pitch-deck-2\ntitle: Pitch deck\n")
        );
        assert!(lib.delete_skill("pitch-deck").is_err());
        assert!(lib.skills().iter().any(|s| s.id == "release-notes-2"));
    }

    #[test]
    fn design_systems_import_save_and_list() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::new(dir.path().join("lib"));
        let src = dir.path().join("harbor-health");
        std::fs::create_dir_all(src.join("assets")).unwrap();
        std::fs::write(
            src.join("DESIGN.md"),
            "# Harbor Health\n\nCalm and trustworthy.\n\n## Color\n",
        )
        .unwrap();
        std::fs::write(
            src.join("tokens.css"),
            ":root { --color-bg: #f7faf9; --color-accent: #0f766e; --radius-md: 12px; }",
        )
        .unwrap();
        std::fs::write(src.join("assets/logo.svg"), "<svg/>").unwrap();
        let check = lib.check_design_folder(&src).unwrap();
        assert!(check.ok);
        assert_eq!(check.name, "Harbor Health");
        assert_eq!(check.rows[1].note, "3 custom properties");
        assert!(!check.rows[3].found);
        let ds = lib.import_design_system(&src, "").unwrap();
        assert_eq!(
            (ds.id.as_str(), ds.mode.as_str(), ds.radius),
            ("harbor-health", "light", 12)
        );
        assert_eq!(ds.description, "Calm and trustworthy.");
        assert!(
            lib.design_folder("harbor-health")
                .unwrap()
                .join("manifest.json")
                .is_file()
        );
        let all = lib.design_systems();
        assert!(all.first().unwrap().builtin);
        assert_eq!(all.last().unwrap().id, "harbor-health");
        assert_eq!(
            lib.design_file("harbor-health", "assets/logo.svg")
                .as_deref(),
            Some("<svg/>")
        );
        assert!(lib.design_file("harbor-health", "../x").is_none());

        // Save a draft over it: the new heading names it, tokens change.
        let draft = dir.path().join("draft");
        std::fs::create_dir_all(&draft).unwrap();
        std::fs::write(draft.join("DESIGN.md"), "# Harbor\n\nNew voice.\n").unwrap();
        std::fs::write(draft.join("tokens.css"), ":root { --color-bg: #101820; }").unwrap();
        let saved = lib
            .save_design_system("harbor-health", &draft, "Draft")
            .unwrap();
        assert_eq!(
            (saved.name.as_str(), saved.mode.as_str()),
            ("Harbor", "dark")
        );
        // The old description is kept; the old asset is gone with the folder.
        assert_eq!(saved.description, "Calm and trustworthy.");
        assert!(
            lib.design_file("harbor-health", "assets/logo.svg")
                .is_none()
        );
        assert!(lib.save_design_system("editorial", &draft, "x").is_err());
        assert_eq!(lib.new_design_id("Editorial"), "editorial-2");
    }
}
