//! `mock-agent`: a scripted design agent. The step is the number of tool
//! results since the last user message.
//!
//! - default: (read_design_system) → write index.html → write styles.css → summary
//! - "journal" in the prompt: read_file index.html → edit_file adds a Journal link → summary
//! - "loop" in the prompt: list_files forever (for limit tests)
//! - "[artifact]" in the prompt, or no tools offered with a brief: `<artifact>` blocks
//! - no tools and a title/label request (Utility calls): a short phrase
//! - no tools and "the conversation to summarize" (compaction): a structured summary
//! - no tools and an image in the last user message (Vision): a description
//! - read-only tools (the Design lead's plan): read index.html, then a numbered plan
//! - write_motion offered and "stagger" in the prompt (the Motion role): read_motion,
//!   then write_motion staggering the bean cards in on scroll, then a summary
//! - report_comments offered (comments were sent): shorten the hero title with
//!   edit_file, then report each "### Comment N" resolved (not resolved when its
//!   text says "[cannot]"), then a summary
//! - request_escalation offered (the Editor):
//!   - "[escalate]": calls request_escalation
//!   - "[overreach]": rewrites styles.css with 150 extra lines (trips the scope guard)
//!   - "journal": as above
//!   - otherwise: read index.html, then shorten the hero title with edit_file

use serde_json::{Value, json};

pub enum Script {
    Text(String),
    Calls(Vec<(String, String)>),
}

fn has_tool(body: &Value, name: &str) -> bool {
    body["tools"]
        .as_array()
        .is_some_and(|t| t.iter().any(|t| t["function"]["name"] == name))
}

/// Tool results after the last user message.
fn step(body: &Value) -> usize {
    let msgs = body["messages"].as_array().cloned().unwrap_or_default();
    msgs.iter()
        .rev()
        .take_while(|m| m["role"] != "user")
        .filter(|m| m["role"] == "tool")
        .count()
}

fn last_tool_result(body: &Value) -> String {
    let msgs = body["messages"].as_array().cloned().unwrap_or_default();
    msgs.iter()
        .rev()
        .take_while(|m| m["role"] != "user")
        .find(|m| m["role"] == "tool")
        .and_then(|m| m["content"].as_str().map(str::to_string))
        .unwrap_or_default()
}

/// The last user message carries an image part.
fn has_image(body: &Value) -> bool {
    body["messages"]
        .as_array()
        .and_then(|m| m.iter().rev().find(|m| m["role"] == "user"))
        .and_then(|m| m["content"].as_array())
        .is_some_and(|parts| parts.iter().any(|p| p["type"] == "image_url"))
}

fn call(name: &str, args: Value) -> Script {
    Script::Calls(vec![(name.to_string(), args.to_string())])
}

pub const INDEX_HTML: &str = r##"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Ember &amp; Oak Coffee</title>
  <link rel="stylesheet" href="styles.css">
</head>
<body>
  <header class="site-header">
    <a class="brand" href="#">Ember &amp; Oak</a>
    <nav class="nav">
      <a href="#beans">Beans</a>
      <a href="#visit">Visit</a>
    </nav>
  </header>
  <main>
    <section class="hero">
      <h1 class="title">Small-batch coffee, roasted on Tuesdays.</h1>
      <p class="lede">Single-origin beans from farms we know by name.</p>
      <a class="button" href="#beans">See this week's beans</a>
    </section>
    <section id="beans" class="features">
      <article class="card"><h2>Ethiopia Guji</h2><p>Peach, jasmine, black tea.</p></article>
      <article class="card"><h2>Colombia Huila</h2><p>Red apple, caramel, cocoa.</p></article>
      <article class="card"><h2>House espresso</h2><p>Dark chocolate and hazelnut.</p></article>
    </section>
  </main>
  <footer id="visit" class="site-footer">
    <p>12 Mill Lane · Open 7–3 daily</p>
  </footer>
</body>
</html>
"##;

pub const STYLES_CSS: &str = r#":root {
  --ink: #1d1a17;
  --paper: #faf6f0;
  --accent: #b4532a;
}
* { box-sizing: border-box; }
body { margin: 0; font: 17px/1.6 system-ui, sans-serif; color: var(--ink); background: var(--paper); }
.site-header { display: flex; justify-content: space-between; align-items: center; padding: 20px clamp(20px, 5vw, 64px); }
.brand { font-weight: 700; color: inherit; text-decoration: none; }
.nav { display: flex; gap: 24px; }
.nav a { color: inherit; text-decoration: none; }
.hero { padding: clamp(48px, 10vw, 120px) clamp(20px, 5vw, 64px); max-width: 880px; }
.title { font-size: clamp(36px, 6vw, 64px); line-height: 1.05; margin: 0 0 16px; }
.lede { font-size: 20px; margin: 0 0 28px; }
.button { display: inline-block; padding: 12px 20px; border-radius: 999px; background: var(--accent); color: #fff; text-decoration: none; }
.features { display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); gap: 20px; padding: 0 clamp(20px, 5vw, 64px) 80px; }
.card { background: #fff; border-radius: 16px; padding: 24px; }
.site-footer { padding: 32px clamp(20px, 5vw, 64px); border-top: 1px solid #e6ddd0; }
"#;

/// motion.json for "stagger the cards in on scroll" on [`INDEX_HTML`].
pub fn stagger_spec() -> Value {
    json!({
        "version": 1,
        "scenes": [{
            "id": "beans-reveal",
            "name": "Scroll: .features",
            "trigger": { "type": "scroll", "target": ".features", "threshold": 0.2 },
            "tracks": [{
                "id": "bean-cards",
                "selector": ".features",
                "stagger": { "children": ".card", "step": 0.08 },
                "duration": 0.5,
                "easing": "smooth",
                "keyframes": [
                    { "offset": 0, "opacity": 0, "y": 24 },
                    { "offset": 1, "opacity": 1, "y": 0 }
                ]
            }]
        }]
    })
}

pub fn script(body: &Value, text: &str) -> Script {
    let lower = text.to_ascii_lowercase();
    let tools = body["tools"].as_array().is_some_and(|t| !t.is_empty());
    let artifact = lower.contains("[artifact]");

    if !tools && has_image(body) {
        return Script::Text(
            "The image shows a pricing table with three columns (Starter, Pro, Team) on a cream background, \
             with the middle column highlighted in terracotta and a rounded \"Choose Pro\" button."
                .into(),
        );
    }
    if !tools && lower.contains("the conversation to summarize") {
        // Utility: compaction.
        return Script::Text(format!(
            "## Decisions made\n- Coffee roaster landing page: hero, three bean cards, footer.\n{}\n\
             ## Current state of the design\n- `index.html` and `styles.css`; cream background, terracotta accent.\n\
             ## Open comments\n- None\n\
             ## User preferences\n- Short, calm copy.",
            if lower.contains("journal") {
                "- Journal link added to the nav."
            } else {
                "- No nav changes yet."
            }
        ));
    }
    if !tools && !artifact {
        // Utility calls: chat titles and revision labels.
        if lower.contains("label") || lower.contains("summar") {
            return Script::Text(
                // Only the request matters; the instructions may quote examples.
                if lower
                    .lines()
                    .filter(|l| l.starts_with("request:") || l.starts_with("summary:"))
                    .any(|l| l.contains("journal"))
                {
                    "Added Journal link"
                } else {
                    "Built landing page"
                }
                .into(),
            );
        }
        if lower.contains("title") {
            return Script::Text("Coffee roaster landing".into());
        }
    }
    if artifact || !tools {
        return Script::Text(format!(
            "Here's a first version.\n<artifact path=\"index.html\">\n{INDEX_HTML}</artifact>\n<artifact path=\"styles.css\">\n```css\n{STYLES_CSS}```\n</artifact>\nIt has a hero, three bean cards and a footer."
        ));
    }

    let n = step(body);
    if lower.contains("loop") {
        return call("list_files", json!({}));
    }
    // The Design lead planning for the Editor: read-only tools.
    if !has_tool(body, "write_file") {
        return match n {
            0 => call("read_file", json!({ "path": "index.html" })),
            _ => Script::Text(
                "1. In `index.html`, add `<a href=\"#journal\">Journal</a>` as the last link in `nav.nav`.\n\
                 2. No style changes: `.nav a` already covers it."
                    .into(),
            ),
        };
    }
    if has_tool(body, "write_motion") && lower.contains("stagger") {
        return match n {
            0 => call("read_motion", json!({})),
            1 => call("write_motion", json!({ "spec": stagger_spec() })),
            _ => Script::Text(
                "The bean cards now fade up one after another as they scroll into view: 0.08 s apart, 0.5 s each. With reduced motion on they just fade in.".into(),
            ),
        };
    }
    if has_tool(body, "report_comments") {
        // Comment numbers, and whether each one can be done.
        let mut comments = vec![];
        let mut cur: Option<(u64, bool)> = None;
        for l in lower.lines() {
            if let Some(rest) = l.strip_prefix("### comment ") {
                if let Some(c) = cur.take() {
                    comments.push(c);
                }
                let n: String = rest.chars().take_while(char::is_ascii_digit).collect();
                cur = n.parse().ok().map(|n| (n, true));
            } else if l.contains("[cannot]")
                && let Some(c) = cur.as_mut()
            {
                c.1 = false;
            }
        }
        comments.extend(cur);
        return match n {
            0 => call(
                "edit_file",
                json!({
                    "path": "index.html",
                    "old_string": "Small-batch coffee, roasted on Tuesdays.",
                    "new_string": "Roasted on Tuesdays.",
                }),
            ),
            1 => call(
                "report_comments",
                json!({ "comments": comments.iter().map(|&(n, ok)| if ok {
                    json!({ "n": n, "resolved": true })
                } else {
                    json!({ "n": n, "resolved": false, "note": "That needs a photo the project doesn't have." })
                }).collect::<Vec<_>>() }),
            ),
            _ => Script::Text(
                "I addressed the comments and only touched the commented elements.".into(),
            ),
        };
    }
    if has_tool(body, "request_escalation") {
        if lower.contains("[escalate]") {
            return match n {
                0 => call(
                    "request_escalation",
                    json!({ "reason": "This needs a new section and layout changes across the page." }),
                ),
                _ => Script::Text("Handing this to the Design lead.".into()),
            };
        }
        if lower.contains("[overreach]") {
            let mut css = STYLES_CSS.to_string();
            for i in 0..150 {
                css.push_str(&format!(".extra-{i} {{ margin: {i}px; }}\n"));
            }
            return match n {
                0 => call(
                    "write_file",
                    json!({ "path": "styles.css", "content": css }),
                ),
                _ => Script::Text("I restyled the cards.".into()),
            };
        }
        if !lower.contains("journal") {
            return match n {
                0 => call("read_file", json!({ "path": "index.html" })),
                1 if last_tool_result(body)
                    .contains("Small-batch coffee, roasted on Tuesdays.") =>
                {
                    call(
                        "edit_file",
                        json!({
                            "path": "index.html",
                            "old_string": "Small-batch coffee, roasted on Tuesdays.",
                            "new_string": "Roasted on Tuesdays.",
                        }),
                    )
                }
                _ => Script::Text("I shortened the hero title to **Roasted on Tuesdays.**".into()),
            };
        }
    }
    if lower.contains("journal") {
        return match n {
            0 => call("read_file", json!({ "path": "index.html" })),
            1 => {
                let html = last_tool_result(body);
                let indent = html
                    .lines()
                    .find(|l| l.trim() == "</nav>")
                    .map(|l| &l[..l.len() - l.trim_start().len()])
                    .unwrap_or("    ");
                call(
                    "edit_file",
                    json!({
                        "path": "index.html",
                        "old_string": format!("{indent}</nav>"),
                        "new_string": format!("{indent}  <a href=\"#journal\">Journal</a>\n{indent}</nav>"),
                    }),
                )
            }
            _ => Script::Text("I added a **Journal** link to the end of the navigation.".into()),
        };
    }

    // Build: optionally read the design system first.
    let offset = usize::from(has_tool(body, "read_design_system"));
    if offset == 1 && n == 0 {
        return call("read_design_system", json!({}));
    }
    match n - offset {
        0 => call("write_file", json!({ "path": "index.html", "content": INDEX_HTML })),
        1 => call("write_file", json!({ "path": "styles.css", "content": STYLES_CSS })),
        _ => Script::Text(
            "I built a landing page for **Ember & Oak**: a hero with the roast-day promise, three bean cards and a footer with opening hours.\n\n- `index.html` — structure\n- `styles.css` — layout and colours"
                .into(),
        ),
    }
}

/// Split `s` into pieces of about `size` chars.
pub fn chunks(s: &str, size: usize) -> Vec<String> {
    let chars: Vec<char> = s.chars().collect();
    chars
        .chunks(size.max(1))
        .map(|c| c.iter().collect())
        .collect()
}
