//! Auto routing (requirements MR-5): which role handles a message. Simple,
//! visible rules; the reason is shown in the composer and on the reply.

use std::sync::LazyLock;

use kiln_core::llm::AgentRole;
use regex::Regex;
use serde::{Deserialize, Serialize};

/// Routing thresholds and switches, editable in Settings → Model roles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Routing {
    /// Requests scoped to at most this many selected elements or comments go to the Editor.
    pub editor_max_targets: u32,
    /// Stop the Editor when its change grows beyond its scope, and offer the Design lead.
    pub escalate: bool,
    /// The Editor's scope: files it may change in one run…
    pub editor_max_files: u32,
    /// …and lines it may add plus remove.
    pub editor_max_lines: u32,
    /// Plan with the Design lead, apply with the Editor (default for new messages).
    pub plan_apply: bool,
    /// Describe images with the Vision model when the acting model can't read them.
    pub vision_prepass: bool,
}

impl Default for Routing {
    fn default() -> Self {
        Self {
            editor_max_targets: 5,
            escalate: true,
            editor_max_files: 2,
            editor_max_lines: 120,
            plan_apply: false,
            vision_prepass: true,
        }
    }
}

/// What routing looks at.
#[derive(Debug, Clone, Default)]
pub struct RouteInput<'a> {
    pub text: &'a str,
    /// Elements selected in the preview and attached to the message.
    pub selected: u32,
    /// Comments attached to the message.
    pub comments: u32,
    /// Of those, comments pinned to a moment of an animation.
    pub motion_comments: u32,
    /// The chat has no messages yet: this is the brief.
    pub first_message: bool,
    /// A role pinned for this message or the rest of the chat.
    pub pinned: Option<AgentRole>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Route {
    pub role: AgentRole,
    /// Short reason, e.g. "1 selected element" or "page-wide change".
    pub reason: String,
    /// Chosen by Auto (not pinned).
    pub auto: bool,
}

static MOTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(animat\w*|motion|stagger\w*|transitions?|hover effects?|keyframes?|parallax|scroll[- ]triggered)\b")
        .expect("motion regex")
});
static PAGE_WIDE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(redesign\w*|whole page|entire page|every section|all sections|new (section|page)s?|restyl\w*|start over|from scratch|rebuild)\b")
        .expect("page regex")
});

fn plural(n: u32, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

pub fn route(input: &RouteInput<'_>, routing: &Routing) -> Route {
    let auto = |role, reason: String| Route {
        role,
        reason,
        auto: true,
    };
    if let Some(role) = input.pinned {
        return Route {
            role,
            reason: "pinned".into(),
            auto: false,
        };
    }
    if input.motion_comments > 0 {
        return auto(
            AgentRole::Motion,
            plural(input.motion_comments, "timeline comment"),
        );
    }
    if MOTION.is_match(input.text) {
        return auto(AgentRole::Motion, "motion request".into());
    }
    // A first message about chosen elements or comments isn't a brief.
    if input.first_message && input.selected + input.comments == 0 {
        return auto(AgentRole::Lead, "new brief".into());
    }
    if PAGE_WIDE.is_match(input.text) {
        return auto(AgentRole::Lead, "page-wide change".into());
    }
    let targets = input.selected + input.comments;
    if targets > routing.editor_max_targets {
        return auto(
            AgentRole::Lead,
            format!(
                "more than {}",
                plural(routing.editor_max_targets, "element")
            ),
        );
    }
    if targets > 0 {
        let mut parts = vec![];
        if input.selected > 0 {
            parts.push(plural(input.selected, "selected element"));
        }
        if input.comments > 0 {
            parts.push(plural(input.comments, "comment"));
        }
        return auto(AgentRole::Editor, parts.join(" + "));
    }
    auto(AgentRole::Lead, "open-ended request".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(text: &str, selected: u32, comments: u32) -> Route {
        route(
            &RouteInput {
                text,
                selected,
                comments,
                ..Default::default()
            },
            &Routing::default(),
        )
    }

    #[test]
    fn timeline_comments_go_to_motion() {
        let got = route(
            &RouteInput {
                text: "",
                comments: 2,
                motion_comments: 1,
                ..Default::default()
            },
            &Routing::default(),
        );
        assert_eq!(got.role, AgentRole::Motion);
        assert_eq!(got.reason, "1 timeline comment");
    }

    #[test]
    fn rules() {
        let one = r("Make this bold", 1, 0);
        assert_eq!(
            (one.role, one.reason.as_str()),
            (AgentRole::Editor, "1 selected element")
        );
        assert_eq!(
            r("fix these", 2, 3).reason,
            "2 selected elements + 3 comments"
        );
        assert_eq!(r("fix these", 4, 3).role, AgentRole::Lead);
        assert_eq!(r("fix these", 4, 3).reason, "more than 5 elements");
        let re = r("Redesign the hero", 1, 0);
        assert_eq!(
            (re.role, re.reason.as_str()),
            (AgentRole::Lead, "page-wide change")
        );
        assert_eq!(
            r("Stagger the cards in on scroll", 1, 0).role,
            AgentRole::Motion
        );
        assert_eq!(r("Add a Journal link", 0, 0).reason, "open-ended request");
        // "transitional" isn't a motion request.
        assert_eq!(r("A transitional paragraph", 0, 0).role, AgentRole::Lead);
        let brief = route(
            &RouteInput {
                text: "A landing page for a roaster",
                first_message: true,
                ..Default::default()
            },
            &Routing::default(),
        );
        assert_eq!(brief.reason, "new brief");
        let first_comments = route(
            &RouteInput {
                text: "Address these comments.",
                first_message: true,
                comments: 3,
                ..Default::default()
            },
            &Routing::default(),
        );
        assert_eq!(first_comments.role, AgentRole::Editor);
        let pinned = route(
            &RouteInput {
                text: "Redesign it",
                pinned: Some(AgentRole::Editor),
                ..Default::default()
            },
            &Routing::default(),
        );
        assert_eq!((pinned.role, pinned.auto), (AgentRole::Editor, false));
    }

    #[test]
    fn routing_settings_fill_defaults() {
        let r: Routing = serde_json::from_str(r#"{"editorMaxTargets":3}"#).unwrap();
        assert_eq!(r.editor_max_targets, 3);
        assert!(r.escalate && r.vision_prepass);
    }
}
