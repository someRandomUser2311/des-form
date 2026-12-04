//! motion.json v1: the declarative spec the timeline and the Motion agent edit.
//!
//! ```json
//! { "version": 1, "scenes": [
//!   { "id": "reveal", "name": "Scroll: .features", "trigger": { "type": "scroll", "target": ".features" },
//!     "tracks": [
//!       { "id": "cards", "selector": ".features", "stagger": { "children": ".card", "step": 0.1 },
//!         "duration": 0.55, "easing": "smooth",
//!         "keyframes": [ { "offset": 0, "opacity": 0, "y": 28 }, { "offset": 1, "opacity": 1, "y": 0 } ] } ] } ] }
//! ```
//!
//! Times are in seconds. Selectors are plain CSS selectors for the page.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MotionSpec {
    pub version: u32,
    #[serde(default)]
    pub scenes: Vec<Scene>,
}

impl Default for MotionSpec {
    fn default() -> Self {
        Self {
            version: 1,
            scenes: vec![],
        }
    }
}

/// Animations that share a trigger, shown together on the timeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Scene {
    pub id: String,
    /// Shown on the timeline; defaults to a description of the trigger.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub trigger: Trigger,
    #[serde(default)]
    pub tracks: Vec<Track>,
}

impl Scene {
    pub fn title(&self) -> String {
        if !self.name.trim().is_empty() {
            return self.name.trim().to_string();
        }
        let first = self.tracks.first().map(|t| t.selector.as_str());
        let on = |t: &Option<String>| t.clone().or(first.map(str::to_string)).unwrap_or_default();
        match &self.trigger {
            Trigger::Load => "Page load".into(),
            Trigger::Loop => "Loop".into(),
            Trigger::Scroll { target, .. } => format!("Scroll: {}", on(target)),
            Trigger::Hover { target } => format!("Hover: {}", on(target)),
            Trigger::Press { target } => format!("Press: {}", on(target)),
            Trigger::Focus { target } => format!("Focus: {}", on(target)),
            Trigger::State { target, class } => format!("State: {target}.{class}"),
        }
    }
}

/// When a scene plays. `target` defaults to each track's own element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Trigger {
    /// Once, when the page loads.
    Load,
    /// When `target` scrolls into view (IntersectionObserver).
    Scroll {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<String>,
        /// Fraction of the target that must be visible, 0–1.
        #[serde(default = "default_threshold")]
        threshold: f64,
        /// Play once (default), or again each time it comes back into view.
        #[serde(default = "yes")]
        once: bool,
    },
    /// While the pointer is over `target` (a CSS transition; reverses on leave).
    Hover {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<String>,
    },
    /// On pointer down on `target` (Web Animations API).
    Press {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<String>,
    },
    /// On keyboard focus (`:focus-visible`).
    Focus {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<String>,
    },
    /// While `target` has `class` (a CSS transition; reverses when removed).
    State { target: String, class: String },
    /// Repeats forever from page load.
    Loop,
}

fn default_threshold() -> f64 {
    0.2
}
fn yes() -> bool {
    true
}

impl Trigger {
    pub fn kind(&self) -> &'static str {
        match self {
            Trigger::Load => "load",
            Trigger::Scroll { .. } => "scroll",
            Trigger::Hover { .. } => "hover",
            Trigger::Press { .. } => "press",
            Trigger::Focus { .. } => "focus",
            Trigger::State { .. } => "state",
            Trigger::Loop => "loop",
        }
    }

    /// Hover, focus and state scenes are CSS transitions between the first
    /// and last keyframe.
    pub fn is_transition(&self) -> bool {
        matches!(
            self,
            Trigger::Hover { .. } | Trigger::Focus { .. } | Trigger::State { .. }
        )
    }

    pub fn target(&self) -> Option<&str> {
        match self {
            Trigger::Scroll { target, .. }
            | Trigger::Hover { target }
            | Trigger::Press { target }
            | Trigger::Focus { target } => target.as_deref(),
            Trigger::State { target, .. } => Some(target),
            Trigger::Load | Trigger::Loop => None,
        }
    }
}

/// One animation on one element, or on a staggered group of its children.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Track {
    pub id: String,
    pub selector: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stagger: Option<Stagger>,
    #[serde(default)]
    pub delay: f64,
    pub duration: f64,
    #[serde(default, skip_serializing_if = "Iterations::is_once")]
    pub iterations: Iterations,
    #[serde(default, skip_serializing_if = "is_default")]
    pub direction: Direction,
    #[serde(default, skip_serializing_if = "is_default")]
    pub fill: Fill,
    #[serde(default)]
    pub easing: Easing,
    #[serde(default, skip_serializing_if = "is_default")]
    pub reduced_motion: ReducedMotion,
    pub keyframes: Vec<Keyframe>,
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// Play the animation on the selector's matching children, one after another.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Stagger {
    /// Selector for the direct children to animate, e.g. ".card".
    pub children: String,
    /// Seconds between one child and the next.
    pub step: f64,
    #[serde(default, skip_serializing_if = "is_default")]
    pub order: Order,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Order {
    #[default]
    First,
    Last,
    Center,
    Random,
}

/// A count, or `"infinite"`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Iterations {
    Count(f64),
    Word(String),
}

impl Default for Iterations {
    fn default() -> Self {
        Iterations::Count(1.0)
    }
}

impl Iterations {
    fn is_once(&self) -> bool {
        *self == Iterations::Count(1.0)
    }
    /// None means infinite.
    pub fn count(&self) -> Option<f64> {
        match self {
            Iterations::Count(n) => Some(*n),
            Iterations::Word(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Direction {
    #[default]
    Normal,
    Reverse,
    Alternate,
    AlternateReverse,
}

impl Direction {
    pub fn css(self) -> &'static str {
        match self {
            Direction::Normal => "normal",
            Direction::Reverse => "reverse",
            Direction::Alternate => "alternate",
            Direction::AlternateReverse => "alternate-reverse",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Fill {
    #[default]
    Both,
    None,
    Forwards,
    Backwards,
}

impl Fill {
    pub fn css(self) -> &'static str {
        match self {
            Fill::Both => "both",
            Fill::None => "none",
            Fill::Forwards => "forwards",
            Fill::Backwards => "backwards",
        }
    }
}

/// What the animation does when the user asks for reduced motion.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum ReducedMotion {
    /// A short fade: only the opacity changes (default).
    #[default]
    Opacity,
    /// No animation at all.
    None,
    /// Keep the full animation (for essential motion only).
    Keep,
}

/// A preset name, a cubic-bezier curve, or a spring.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Easing {
    /// linear, ease, ease-in, ease-out, ease-in-out, smooth, emphasized, overshoot.
    Named(String),
    Bezier {
        #[serde(rename = "cubicBezier")]
        cubic_bezier: [f64; 4],
    },
    Spring {
        spring: Spring,
    },
}

impl Default for Easing {
    fn default() -> Self {
        Easing::Named("smooth".into())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Spring {
    pub stiffness: f64,
    pub damping: f64,
    #[serde(default = "one")]
    pub mass: f64,
}

fn one() -> f64 {
    1.0
}

/// Values at one point of the animation. Missing values are interpolated
/// from the neighbouring keyframes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Keyframe {
    /// 0 to 1.
    #[serde(alias = "o")]
    pub offset: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    /// Translate in px.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
    /// Degrees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotate: Option<f64>,
    /// Blur radius in px.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blur: Option<f64>,
    /// Percent hidden from the bottom (a clip-path inset reveal), 0–100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<f64>,
    /// A CSS box-shadow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    /// Layout properties: allowed, but flagged as a performance risk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<String>,
}

impl Keyframe {
    pub fn has_transform(&self) -> bool {
        self.x.is_some() || self.y.is_some() || self.scale.is_some() || self.rotate.is_some()
    }
}

// ------------------------------------------------------------------ parsing

/// Parse and validate motion.json. Errors are short lines with a path, e.g.
/// `scenes[0].tracks[1].duration: must be between 0.01 and 20 seconds`.
pub fn parse(text: &str) -> Result<MotionSpec, Vec<String>> {
    if text.trim().is_empty() {
        return Ok(MotionSpec::default());
    }
    let spec: MotionSpec = serde_json::from_str(text).map_err(|e| vec![e.to_string()])?;
    let errors = validate(&spec);
    if errors.is_empty() {
        Ok(spec)
    } else {
        Err(errors)
    }
}

/// Parse a spec given as a JSON value (the agent's write_motion argument).
pub fn from_value(v: serde_json::Value) -> Result<MotionSpec, Vec<String>> {
    let spec: MotionSpec = serde_json::from_value(v).map_err(|e| vec![e.to_string()])?;
    let errors = validate(&spec);
    if errors.is_empty() {
        Ok(spec)
    } else {
        Err(errors)
    }
}

/// Pretty JSON for motion.json, with a trailing newline.
pub fn to_text(spec: &MotionSpec) -> String {
    let mut s = serde_json::to_string_pretty(spec).unwrap_or_else(|_| "{}".into());
    s.push('\n');
    s
}

pub const NAMED_EASINGS: [&str; 8] = [
    "linear",
    "ease",
    "ease-in",
    "ease-out",
    "ease-in-out",
    "smooth",
    "emphasized",
    "overshoot",
];

fn ok_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 40
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Selectors go into generated CSS and comments: no braces, semicolons,
/// comment markers or tags.
fn ok_selector(s: &str) -> bool {
    let t = s.trim();
    !t.is_empty()
        && t.len() <= 200
        && !t.contains(['{', '}', ';', '<', '@'].as_slice())
        && !t.contains("/*")
        && !t.contains("*/")
        && !t.contains('\\')
        && !t.contains('\n')
}

/// Free CSS values (shadow, colour, size): no breaking out of the declaration.
fn ok_value(s: &str) -> bool {
    let t = s.trim();
    !t.is_empty()
        && t.len() <= 200
        && !t.contains(['{', '}', ';', '<', '>', '\\', '\n', '!'].as_slice())
        && !t.contains("/*")
        && !t.contains("*/")
        && !t.contains("url(")
}

fn in_range(v: f64, lo: f64, hi: f64) -> bool {
    v.is_finite() && v >= lo && v <= hi
}

pub fn validate(spec: &MotionSpec) -> Vec<String> {
    let mut e = vec![];
    if spec.version != 1 {
        e.push(format!("version: must be 1, not {}", spec.version));
    }
    let mut scene_ids: Vec<&str> = vec![];
    let mut track_ids: Vec<&str> = vec![];
    for (si, sc) in spec.scenes.iter().enumerate() {
        let at = format!("scenes[{si}]");
        if !ok_id(&sc.id) {
            e.push(format!(
                "{at}.id: use 1–40 letters, digits, - or _ (got {:?})",
                sc.id
            ));
        } else if scene_ids.contains(&sc.id.as_str()) {
            e.push(format!("{at}.id: {:?} is used by another scene", sc.id));
        }
        scene_ids.push(&sc.id);
        if sc.name.contains("*/") || sc.name.len() > 120 {
            e.push(format!("{at}.name: at most 120 characters, without */"));
        }
        match &sc.trigger {
            Trigger::Scroll {
                target, threshold, ..
            } => {
                if !in_range(*threshold, 0.0, 1.0) {
                    e.push(format!("{at}.trigger.threshold: must be between 0 and 1"));
                }
                if let Some(t) = target
                    && !ok_selector(t)
                {
                    e.push(format!("{at}.trigger.target: not a usable CSS selector"));
                }
            }
            Trigger::Hover { target } | Trigger::Press { target } | Trigger::Focus { target } => {
                if let Some(t) = target
                    && !ok_selector(t)
                {
                    e.push(format!("{at}.trigger.target: not a usable CSS selector"));
                }
            }
            Trigger::State { target, class } => {
                if !ok_selector(target) {
                    e.push(format!("{at}.trigger.target: not a usable CSS selector"));
                }
                if !ok_id(class) {
                    e.push(format!(
                        "{at}.trigger.class: a class name without the dot, e.g. \"is-open\""
                    ));
                }
            }
            Trigger::Load | Trigger::Loop => {}
        }
        for (ti, tr) in sc.tracks.iter().enumerate() {
            let at = format!("{at}.tracks[{ti}]");
            if !ok_id(&tr.id) {
                e.push(format!(
                    "{at}.id: use 1–40 letters, digits, - or _ (got {:?})",
                    tr.id
                ));
            } else if track_ids.contains(&tr.id.as_str()) {
                e.push(format!(
                    "{at}.id: {:?} is used by another track; track ids are unique across scenes",
                    tr.id
                ));
            }
            track_ids.push(&tr.id);
            if !ok_selector(&tr.selector) {
                e.push(format!(
                    "{at}.selector: not a usable CSS selector ({:?})",
                    tr.selector
                ));
            }
            if let Some(s) = &tr.stagger {
                if !ok_selector(&s.children) {
                    e.push(format!("{at}.stagger.children: not a usable CSS selector"));
                }
                if !in_range(s.step, 0.0, 2.0) {
                    e.push(format!(
                        "{at}.stagger.step: must be between 0 and 2 seconds"
                    ));
                }
            }
            if !in_range(tr.delay, 0.0, 20.0) {
                e.push(format!("{at}.delay: must be between 0 and 20 seconds"));
            }
            if !in_range(tr.duration, 0.01, 20.0) {
                e.push(format!(
                    "{at}.duration: must be between 0.01 and 20 seconds"
                ));
            }
            match &tr.iterations {
                Iterations::Count(n) if !in_range(*n, 0.0, 1000.0) => e.push(format!(
                    "{at}.iterations: a count from 0 to 1000, or \"infinite\""
                )),
                Iterations::Word(w) if w != "infinite" => {
                    e.push(format!("{at}.iterations: a count, or \"infinite\""))
                }
                _ => {}
            }
            match &tr.easing {
                Easing::Named(n) if !NAMED_EASINGS.contains(&n.as_str()) => e.push(format!(
                    "{at}.easing: unknown preset {n:?}; use one of {}, {{\"cubicBezier\": [x1, y1, x2, y2]}} or {{\"spring\": {{\"stiffness\", \"damping\", \"mass\"}}}}",
                    NAMED_EASINGS.join(", ")
                )),
                Easing::Bezier { cubic_bezier: [x1, y1, x2, y2] } => {
                    if !in_range(*x1, 0.0, 1.0) || !in_range(*x2, 0.0, 1.0) {
                        e.push(format!("{at}.easing.cubicBezier: x1 and x2 must be between 0 and 1"));
                    }
                    if !in_range(*y1, -5.0, 5.0) || !in_range(*y2, -5.0, 5.0) {
                        e.push(format!("{at}.easing.cubicBezier: y1 and y2 must be between -5 and 5"));
                    }
                }
                Easing::Spring { spring }
                    if !in_range(spring.stiffness, 1.0, 2000.0)
                        || !in_range(spring.damping, 0.5, 300.0)
                        || !in_range(spring.mass, 0.1, 20.0) =>
                {
                    e.push(format!(
                        "{at}.easing.spring: stiffness 1–2000, damping 0.5–300, mass 0.1–20"
                    ));
                }
                _ => {}
            }
            if tr.keyframes.len() < 2 {
                e.push(format!(
                    "{at}.keyframes: at least two (offset 0 and offset 1)"
                ));
            }
            let mut last = -1.0;
            for (ki, k) in tr.keyframes.iter().enumerate() {
                let at = format!("{at}.keyframes[{ki}]");
                if !in_range(k.offset, 0.0, 1.0) || k.offset < last {
                    e.push(format!("{at}.offset: between 0 and 1, in increasing order"));
                }
                last = k.offset;
                for (name, v, lo, hi) in [
                    ("opacity", k.opacity, 0.0, 1.0),
                    ("x", k.x, -5000.0, 5000.0),
                    ("y", k.y, -5000.0, 5000.0),
                    ("scale", k.scale, 0.0, 20.0),
                    ("rotate", k.rotate, -3600.0, 3600.0),
                    ("blur", k.blur, 0.0, 200.0),
                    ("clip", k.clip, 0.0, 100.0),
                ] {
                    if let Some(v) = v
                        && !in_range(v, lo, hi)
                    {
                        e.push(format!("{at}.{name}: must be between {lo} and {hi}"));
                    }
                }
                for (name, v) in [
                    ("shadow", &k.shadow),
                    ("color", &k.color),
                    ("background", &k.background),
                    ("width", &k.width),
                    ("height", &k.height),
                ] {
                    if let Some(v) = v
                        && !ok_value(v)
                    {
                        e.push(format!("{at}.{name}: not a usable CSS value"));
                    }
                }
            }
            if let (Some(f), Some(l)) = (tr.keyframes.first(), tr.keyframes.last()) {
                if f.offset != 0.0 {
                    e.push(format!("{at}.keyframes: the first must have offset 0"));
                }
                if l.offset != 1.0 {
                    e.push(format!("{at}.keyframes: the last must have offset 1"));
                }
            }
        }
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_format_and_reports_mistakes() {
        let s = parse(
            r#"{ "version": 1, "scenes": [ { "id": "reveal", "trigger": { "type": "scroll", "target": ".features" },
              "tracks": [ { "id": "cards", "selector": ".features", "stagger": { "children": ".card", "step": 0.1 },
                "duration": 0.55, "easing": { "spring": { "stiffness": 260, "damping": 22 } },
                "keyframes": [ { "offset": 0, "opacity": 0, "y": 28 }, { "o": 1, "opacity": 1, "y": 0 } ] } ] } ] }"#,
        )
        .unwrap();
        let sc = &s.scenes[0];
        assert_eq!(sc.title(), "Scroll: .features");
        assert!(
            matches!(sc.trigger, Trigger::Scroll { threshold, once: true, .. } if threshold == 0.2)
        );
        assert!(matches!(sc.tracks[0].easing, Easing::Spring { spring } if spring.mass == 1.0));
        // Round trip.
        assert_eq!(parse(&to_text(&s)).unwrap(), s);

        let bad = parse(
            r#"{ "version": 1, "scenes": [ { "id": "a b", "trigger": { "type": "load" },
              "tracks": [ { "id": "t", "selector": ".x { color: red }", "duration": 0, "easing": "bouncy",
                "keyframes": [ { "offset": 0.2, "opacity": 3 } ] } ] } ] }"#,
        )
        .unwrap_err();
        let all = bad.join("\n");
        for want in [
            "scenes[0].id",
            "tracks[0].selector",
            "tracks[0].duration",
            "unknown preset \"bouncy\"",
            "at least two",
            "keyframes[0].opacity",
            "first must have offset 0",
        ] {
            assert!(all.contains(want), "missing {want} in {all}");
        }
        // Typos in field names are errors, not silently ignored.
        let typo = parse(r#"{ "version": 1, "scenes": [ { "id": "a", "trigger": { "type": "load" }, "tracks": [ { "id": "t", "selector": ".x", "duraton": 1, "keyframes": [] } ] } ] }"#).unwrap_err();
        assert!(typo[0].contains("duraton"), "{typo:?}");
        assert_eq!(parse("").unwrap(), MotionSpec::default());
    }

    #[test]
    fn selectors_and_values_cannot_break_out() {
        assert!(ok_selector(".features > .card:nth-child(2)"));
        assert!(ok_selector("nav a[href^=\"#\"]"));
        assert!(!ok_selector(".a{}"));
        assert!(!ok_selector(".a */ body"));
        assert!(!ok_selector("</style>"));
        assert!(ok_value("0 10px 22px rgba(31, 27, 22, .22)"));
        assert!(!ok_value("red; background: url(x)"));
        assert!(!ok_value("red !important"));
    }
}
