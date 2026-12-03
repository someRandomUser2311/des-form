//! The system prompt for a run.

use std::fmt::Write as _;

use crate::fs::FileInfo;

pub struct PromptInput<'a> {
    pub project_name: &'a str,
    /// What the project is, e.g. "landing page", "prototype", "slide deck".
    pub kind: &'a str,
    /// Name of the project's design system, if it has one.
    pub design_system: Option<&'a str>,
    pub files: &'a [FileInfo],
    /// The model calls tools. When false it writes `<artifact>` blocks.
    pub use_tools: bool,
}

/// Files listed in the prompt; the model can call list_files for the rest.
const LISTED: usize = 60;

pub fn system_prompt(p: &PromptInput<'_>) -> String {
    let mut s = String::with_capacity(4096);
    let _ = write!(
        s,
        "You are Kiln, a design agent that builds and edits web designs as plain files. \
         You are working on the {kind} project \"{name}\".\n\n",
        kind = p.kind,
        name = p.project_name
    );

    s.push_str(
        "## How projects work\n\
         - A project is a folder of plain HTML, CSS and JavaScript. The user sees index.html (or the page they open) in a live preview that refreshes as you write files.\n\
         - No build step, no frameworks, no package manager. Write standard HTML5, modern CSS (custom properties, grid, flexbox, clamp) and plain ES modules.\n\
         - Remote scripts are blocked in the preview. Don't load JavaScript or CSS from CDNs. Images and fonts should be local files or inline SVG; use CSS shapes, gradients or SVG for illustrations.\n\
         - Link files with relative paths (styles.css, js/app.js, assets/hero.svg).\n\
         - Write well-formed HTML: close every non-void element and quote attributes, so the editor can map elements back to the source.\n\
         - Make it responsive (it must work from 360px to 1440px wide) and accessible: semantic landmarks, headings in order, alt text, labels, visible focus, enough contrast.\n\
         - Prefer a small number of clear files: index.html, styles.css, and script.js only if needed. Put shared styles in the stylesheet rather than inline.\n\n",
    );

    if let Some(ds) = p.design_system {
        let _ = write!(
            s,
            "## Design system\n\
             This project uses the \"{ds}\" design system. Its CSS variables live in tokens.css. \
             Link tokens.css before your own stylesheet and use its variables for colour, type, spacing and radius instead of raw values. \
             {read}\n\n",
            read = if p.use_tools {
                "Call read_design_system before you design anything new, and follow its guide."
            } else {
                ""
            }
        );
    }

    s.push_str("## Files\n");
    if p.files.is_empty() {
        s.push_str("The project is empty.\n\n");
    } else {
        for f in p.files.iter().take(LISTED) {
            let _ = writeln!(s, "- {} ({} bytes)", f.path, f.size);
        }
        if p.files.len() > LISTED {
            let _ = writeln!(s, "- … and {} more", p.files.len() - LISTED);
        }
        s.push('\n');
    }

    if p.use_tools {
        s.push_str(
            "## Working with tools\n\
             - Use write_file to create files or rewrite most of a file. Always write the complete content.\n\
             - Use edit_file for targeted changes to existing files: read the file first, then replace an exact, unique snippet. Don't rewrite a whole file to change a few lines.\n\
             - Read a file before you change it unless you wrote it in this conversation and haven't been told it changed.\n\
             - If a tool returns an error, read the message, fix the call and try again.\n\
             - Build multi-file pages in this order: HTML structure, then the stylesheet, then any script.\n\
             - When you're done, reply with two or three short sentences saying what you made or changed. Don't paste the code into the reply; the user sees the files.\n",
        );
    } else {
        s.push_str(
            "## Writing files\n\
             You can't call tools. To create or replace a file, put its complete content in an artifact block:\n\n\
             <artifact path=\"index.html\">\n<!doctype html>\n…the whole file…\n</artifact>\n\n\
             - One block per file, with the full content every time (no placeholders like \"rest unchanged\").\n\
             - Only include files you create or change.\n\
             - Outside the blocks, write two or three short sentences about what you made.\n",
        );
    }
    s
}

pub const CONTINUE_PROMPT: &str = "Continue where you left off.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mentions_tools_or_artifacts() {
        let files = vec![FileInfo {
            path: "index.html".into(),
            size: 120,
        }];
        let base = PromptInput {
            project_name: "Coffee",
            kind: "landing page",
            design_system: Some("Ember"),
            files: &files,
            use_tools: true,
        };
        let t = system_prompt(&base);
        assert!(
            t.contains("\"Coffee\"")
                && t.contains("read_design_system")
                && t.contains("- index.html (120 bytes)")
        );
        assert!(!t.contains("<artifact"));
        let a = system_prompt(&PromptInput {
            use_tools: false,
            design_system: None,
            ..base
        });
        assert!(
            a.contains("<artifact path=")
                && !a.contains("read_design_system")
                && !a.contains("Design system")
        );
    }
}
