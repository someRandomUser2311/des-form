//! motion.json spec, validation and compilation to plain CSS + Web Animations API code.
//!
//! - [`spec`]: the v1 format, [`parse`] and [`validate`].
//! - [`ease`]: presets, cubic-bezier and springs (sampled into CSS `linear()`).
//! - [`compile`]: motion.css / motion.js in marked, hashed blocks; hand-edited
//!   blocks are kept as custom code.
//! - [`plan`]: the playback plan for the timeline and the performance report.

pub mod compile;
pub mod ease;
pub mod plan;
pub mod spec;

pub use compile::{Compiled, compile, custom_tracks, link_page};
pub use plan::{PerfClass, PerfReport, PlaybackPlan, perf, playback_plan, stagger_index};
pub use spec::{MotionSpec, from_value, parse, to_text, validate};

pub const SPEC_FILE: &str = "motion.json";
pub const CSS_FILE: &str = "motion.css";
pub const JS_FILE: &str = "motion.js";

/// The generated files and the spec.
pub fn is_motion_file(path: &str) -> bool {
    matches!(path, SPEC_FILE | CSS_FILE | JS_FILE)
}

/// The format, for the agent (read_motion and the Motion role's prompt).
pub const GUIDE: &str = r#"motion.json (version 1) describes every animation in the project. Kiln compiles it into motion.css and motion.js (plain CSS and the Web Animations API) and links them from every page. Times are in seconds.

{
  "version": 1,
  "scenes": [
    {
      "id": "reveal",                       // letters, digits, - or _
      "name": "Scroll: .features",          // optional label
      "trigger": { "type": "scroll", "target": ".features", "threshold": 0.2, "once": true },
      "tracks": [
        {
          "id": "cards",                     // unique across all scenes
          "selector": ".features",           // CSS selector of the element
          "stagger": { "children": ".card", "step": 0.08, "order": "first" },  // optional: animate its direct children one after another
          "delay": 0, "duration": 0.5,
          "easing": "smooth",
          "keyframes": [ { "offset": 0, "opacity": 0, "y": 24 }, { "offset": 1, "opacity": 1, "y": 0 } ]
        }
      ]
    }
  ]
}

Triggers ("target" defaults to each track's selector):
- {"type": "load"}: once on page load.
- {"type": "scroll", "target", "threshold": 0–1, "once": true}: when the target scrolls into view.
- {"type": "hover", "target"} and {"type": "focus", "target"}: CSS transitions from the first to the last keyframe; they reverse on leave.
- {"type": "press", "target"}: plays on pointer down (all keyframes).
- {"type": "state", "target": ".menu", "class": "is-open"}: a transition while the target has the class (your own script toggles it).
- {"type": "loop"}: repeats forever.

Keyframe values (all optional except offset 0–1; the first is 0, the last is 1): opacity 0–1, x and y (px), scale, rotate (deg), blur (px), clip (percent hidden from the bottom: 100 → 0 is a mask reveal), shadow, color, background (CSS values), width, height (layout: slow, avoid).

Track options: delay, duration, iterations (a number or "infinite"), direction (normal, reverse, alternate, alternate-reverse), fill (both, none, forwards, backwards), reducedMotion ("opacity" = a short fade, the default; "none"; "keep" only for essential motion).

Easing: "linear", "ease", "ease-in", "ease-out", "ease-in-out", "smooth", "emphasized", "overshoot", {"cubicBezier": [x1, y1, x2, y2]} or {"spring": {"stiffness": 260, "damping": 22, "mass": 1}}.

Guidelines: UI motion is short (150–600 ms; staggered reveals finish within about a second), animates transform and opacity, and has a purpose. Stagger steps of 0.04–0.1 s read well."#;
