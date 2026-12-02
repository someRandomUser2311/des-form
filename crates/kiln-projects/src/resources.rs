//! Content bundled into the app binary: design systems and starter templates
//! (from `resources/` at the repo root).

use include_dir::{Dir, include_dir};
use kiln_store::ProjectKind;
use serde::{Deserialize, Serialize};

static DESIGN_SYSTEMS: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../../resources/design-systems");
static TEMPLATES: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../../resources/templates");

/// Used when a project has no design system.
pub const DEFAULT_DESIGN_SYSTEM: &str = "editorial";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Swatches {
    pub bg: String,
    pub surface: String,
    pub text: String,
    pub muted: String,
    pub accent: String,
    pub soft: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Fonts {
    pub display: String,
    pub body: String,
}

/// A design system's manifest (`manifest.json`). `DESIGN.md` and `tokens.css` sit beside it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DesignSystem {
    pub id: String,
    pub name: String,
    pub description: String,
    /// "light" or "dark".
    pub mode: String,
    pub swatches: Swatches,
    pub fonts: Fonts,
    pub radius: u32,
    /// Shipped with Kiln (read-only).
    #[serde(default)]
    pub builtin: bool,
}

/// Bundled design systems, by name.
pub fn design_systems() -> Vec<DesignSystem> {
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
    out
}

pub fn design_system(id: &str) -> Option<DesignSystem> {
    design_systems().into_iter().find(|d| d.id == id)
}

/// A bundled design system's file (`tokens.css`, `DESIGN.md`).
pub fn design_system_file(id: &str, name: &str) -> Option<&'static str> {
    DESIGN_SYSTEMS
        .get_file(format!("{id}/{name}"))
        .and_then(|f| f.contents_utf8())
}

/// The starter files for a project kind: (relative path, contents).
pub fn template_files(kind: ProjectKind) -> Vec<(String, &'static [u8])> {
    let Some(dir) = TEMPLATES.get_dir(kind.as_str()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    collect(dir, dir.path(), &mut out);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn collect(
    dir: &'static Dir<'static>,
    base: &std::path::Path,
    out: &mut Vec<(String, &'static [u8])>,
) {
    for f in dir.files() {
        if let Ok(rel) = f.path().strip_prefix(base) {
            out.push((rel.to_string_lossy().replace('\\', "/"), f.contents()));
        }
    }
    for d in dir.dirs() {
        collect(d, base, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_design_systems_are_complete() {
        let all = design_systems();
        assert!(all.len() >= 3);
        for ds in &all {
            assert!(ds.builtin);
            let tokens = design_system_file(&ds.id, "tokens.css").unwrap();
            // Every system defines the shared token vocabulary the templates use.
            for var in [
                "--color-bg:",
                "--color-surface:",
                "--color-surface-2:",
                "--color-text:",
                "--color-muted:",
                "--color-border:",
                "--color-accent:",
                "--color-accent-contrast:",
                "--color-accent-soft:",
                "--color-success:",
                "--color-warning:",
                "--color-danger:",
                "--font-display:",
                "--font-body:",
                "--font-mono:",
                "--display-weight:",
                "--display-tracking:",
                "--text-4xl:",
                "--leading-tight:",
                "--space-9:",
                "--radius-pill:",
                "--shadow-md:",
            ] {
                assert!(tokens.contains(var), "{} lacks {var}", ds.id);
            }
            assert!(
                design_system_file(&ds.id, "DESIGN.md")
                    .unwrap()
                    .starts_with("# ")
            );
        }
        assert!(design_system(DEFAULT_DESIGN_SYSTEM).is_some());
    }

    #[test]
    fn every_kind_has_a_template_using_only_defined_tokens() {
        let tokens = design_system_file(DEFAULT_DESIGN_SYSTEM, "tokens.css").unwrap();
        for kind in ProjectKind::ALL {
            let files = template_files(kind);
            let names: Vec<_> = files.iter().map(|(p, _)| p.as_str()).collect();
            assert!(names.contains(&"index.html"), "{kind:?}");
            assert!(names.contains(&"styles.css"), "{kind:?}");
            let all: String = files
                .iter()
                .map(|(_, b)| std::str::from_utf8(b).unwrap())
                .collect();
            for (path, body) in &files {
                let text = std::str::from_utf8(body).unwrap();
                // Every var(--x) a template uses is defined by the tokens (or locally).
                for part in text.split("var(--").skip(1) {
                    let name: String = part
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                        .collect();
                    let def = format!("--{name}:");
                    assert!(
                        tokens.contains(&def) || all.replace(": ", ":").contains(&def),
                        "{kind:?}/{path} uses undefined --{name}"
                    );
                }
            }
        }
    }
}
