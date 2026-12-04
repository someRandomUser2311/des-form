//! Design-system types and defaults. The content itself (bundled and the
//! user's) is read through [`crate::Library`].

use serde::{Deserialize, Serialize};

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Library;

    #[test]
    fn bundled_design_systems_are_complete() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::new(dir.path());
        let all = lib.design_systems();
        assert!(all.len() >= 5);
        assert!(all.iter().any(|d| d.mode == "dark"));
        for ds in &all {
            assert!(ds.builtin);
            let tokens = lib.design_file(&ds.id, "tokens.css").unwrap();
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
                lib.design_file(&ds.id, "DESIGN.md")
                    .unwrap()
                    .starts_with("# ")
            );
        }
        assert!(lib.design_system(DEFAULT_DESIGN_SYSTEM).is_some());
    }

    #[test]
    fn every_template_uses_only_defined_tokens() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::new(dir.path());
        let tokens = lib
            .design_file(DEFAULT_DESIGN_SYSTEM, "tokens.css")
            .unwrap();
        for kind in kiln_store::ProjectKind::ALL {
            assert!(
                lib.template(kind.as_str()).is_some_and(|t| t.kind == kind),
                "{kind:?}"
            );
        }
        for t in lib.templates() {
            let files = lib.template_files(&t.id);
            let names: Vec<_> = files.iter().map(|(p, _)| p.as_str()).collect();
            assert!(names.contains(&"index.html"), "{}", t.id);
            assert!(names.contains(&"styles.css"), "{}", t.id);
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
                        "{}/{path} uses undefined --{name}",
                        t.id
                    );
                }
            }
        }
    }
}
