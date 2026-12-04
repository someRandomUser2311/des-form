//! The system prompt for a run.

use std::fmt::Write as _;

use kiln_core::llm::AgentRole;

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
    /// Which role the model plays in this run.
    pub role: AgentRole,
    /// The Design lead writes a plan for the Editor instead of editing.
    pub plan_only: bool,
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
         - Prefer a small number of clear files: index.html, styles.css, and script.js only if needed. Put shared styles in the stylesheet rather than inline.\n\
         - Animations (entrances, scroll reveals, staggers, press and state effects) live in motion.json, which Kiln compiles into motion.css and motion.js. Simple hover colour transitions can stay in the stylesheet.\n\n",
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

    match (p.role, p.plan_only) {
        (_, true) => s.push_str(
            "## Your job: a plan\n\
             You are the Design lead. Don't change any files: the Editor, a faster model, will carry out your plan with edit_file and write_file. \
             Read the files you need, then reply with a short numbered plan (at most 8 steps). Each step names the file, the element or selector, and the exact change, \
             including any new copy. Order the steps so the page works after each one.\n\n",
        ),
        (AgentRole::Editor, false) => s.push_str(
            "## Your role: Editor\n\
             You make small, scoped edits: the selected elements, comment fixes, copy and style tweaks. Change only what the request needs, with edit_file. \
             Don't restyle other parts of the page or rewrite whole files. \
             If the request turns out to need more (several sections, a new layout, a restyle, a new page), call request_escalation with the reason instead of continuing; \
             the user can then hand it to the Design lead.\n\n",
        ),
        (AgentRole::Motion, false) => {
            s.push_str(
                "## Your role: Motion\n\
                 You design UI animations. Keep motion purposeful and short (150–600 ms for UI, staggered reveals under a second) and animate transform and opacity.\n\
                 Every animation lives in motion.json. Kiln compiles it into motion.css and motion.js (plain CSS and the Web Animations API, with a reduced-motion fallback) \
                 and links them from every page, so don't write animation CSS or JS yourself, and don't edit motion.css or motion.js.\n",
            );
            if p.use_tools {
                s.push_str(
                    "Call read_motion first (it explains the format), read the page to find selectors, then call write_motion with the complete spec, keeping the scenes you don't change.\n\n",
                );
            } else {
                let _ = write!(
                    s,
                    "Write the complete motion.json in an artifact block, keeping the scenes you don't change.\n\n{}\n\n",
                    kiln_motion::GUIDE
                );
            }
        }
        _ => {}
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
            role: AgentRole::Lead,
            plan_only: false,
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
        let ed = system_prompt(&PromptInput {
            role: AgentRole::Editor,
            ..base
        });
        assert!(ed.contains("request_escalation") && !t.contains("request_escalation"));
        let plan = system_prompt(&PromptInput {
            plan_only: true,
            ..base
        });
        assert!(plan.contains("numbered plan") && plan.contains("Don't change any files"));
        let motion = system_prompt(&PromptInput {
            role: AgentRole::Motion,
            ..base
        });
        assert!(motion.contains("write_motion") && !motion.contains("\"scenes\": ["));
        let motion_artifacts = system_prompt(&PromptInput {
            role: AgentRole::Motion,
            use_tools: false,
            ..base
        });
        assert!(
            motion_artifacts.contains("\"scenes\": [")
                && motion_artifacts.contains("artifact block")
        );
    }
}
