//! motion.json → motion.css + motion.js.
//!
//! Generated code sits in marked blocks, one per track (plus a header and the
//! JS runtime):
//!
//! ```css
//! /* kiln:begin track:cards 5f0c… */
//! …
//! /* kiln:end track:cards */
//! ```
//!
//! The hash covers the block's body. A block whose body no longer matches its
//! hash was edited by hand: it is kept as it is and its track is reported as
//! custom code. Anything outside the blocks is the user's own code and is kept
//! after them.

use std::fmt::Write as _;

use serde_json::{Map, Value, json};

use crate::ease::{self, ms, num};
use crate::spec::{Easing, MotionSpec, Order, ReducedMotion, Scene, Track, Trigger};

/// Children given a stagger index in CSS (first/last order); later ones share the last delay.
const STAGGER_CAP: usize = 16;
/// Reduced-motion fades are at most this long.
const REDUCED_MS: i64 = 200;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Compiled {
    pub css: String,
    pub js: String,
    /// Tracks whose generated code was edited by hand and kept as it was.
    pub custom: Vec<String>,
}

// ------------------------------------------------------------------ blocks

fn fnv(text: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in text.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn block(key: &str, body: &str) -> String {
    let mut body = body.to_string();
    if !body.ends_with('\n') {
        body.push('\n');
    }
    format!(
        "/* kiln:begin {key} {} */\n{body}/* kiln:end {key} */\n",
        fnv(&body)
    )
}

#[derive(Debug, Clone)]
struct Found {
    key: String,
    /// The whole block, markers included.
    text: String,
    edited: bool,
}

/// The marked blocks in a file, and the text outside them.
fn blocks(text: &str) -> (Vec<Found>, String) {
    let mut found = vec![];
    let mut outside = String::new();
    let mut rest = text;
    loop {
        let Some(at) = rest.find("/* kiln:begin ") else {
            outside.push_str(rest);
            break;
        };
        let line_end = rest[at..].find('\n').map(|i| at + i + 1);
        let header = &rest[at..line_end.unwrap_or(rest.len())];
        let mut parts = header
            .trim()
            .trim_start_matches("/* kiln:begin ")
            .trim_end_matches("*/")
            .split_whitespace();
        let (Some(key), Some(hash), Some(line_end)) = (parts.next(), parts.next(), line_end) else {
            outside.push_str(&rest[..at + 2]);
            rest = &rest[at + 2..];
            continue;
        };
        let end_marker = format!("/* kiln:end {key} */");
        let Some(end_at) = rest[line_end..].find(&end_marker).map(|i| line_end + i) else {
            // No end marker: leave it all to the user.
            outside.push_str(rest);
            break;
        };
        outside.push_str(&rest[..at]);
        let body = &rest[line_end..end_at];
        let mut stop = end_at + end_marker.len();
        if rest[stop..].starts_with('\n') {
            stop += 1;
        }
        let mut text = rest[at..stop].to_string();
        if !text.ends_with('\n') {
            text.push('\n');
        }
        found.push(Found {
            key: key.to_string(),
            text,
            edited: fnv(body) != hash,
        });
        rest = &rest[stop..];
    }
    (found, outside)
}

/// Tracks with hand-edited generated code in the current motion.css / motion.js.
pub fn custom_tracks(css: &str, js: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for f in blocks(css).0.into_iter().chain(blocks(js).0) {
        if let Some(id) = f.key.strip_prefix("track:")
            && f.edited
            && !out.iter().any(|x| x == id)
        {
            out.push(id.to_string());
        }
    }
    out
}

// --------------------------------------------------------------- frames

/// One keyframe as CSS declarations: (css property, WAAPI property, value).
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub offset: f64,
    pub decls: Vec<(&'static str, &'static str, String)>,
}

impl Frame {
    pub fn css(&self) -> String {
        self.decls
            .iter()
            .map(|(p, _, v)| format!("{p}: {v};"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn waapi(&self) -> Value {
        let mut m = Map::new();
        m.insert("offset".into(), json!(self.offset));
        for (_, p, v) in &self.decls {
            m.insert((*p).into(), json!(v));
        }
        Value::Object(m)
    }

    fn only_opacity(&self) -> Frame {
        Frame {
            offset: self.offset,
            decls: self
                .decls
                .iter()
                .filter(|d| d.0 == "opacity")
                .cloned()
                .collect(),
        }
    }
}

/// The track's keyframes as declarations. Transform parts (translate, scale,
/// rotate) used anywhere in the track appear in every keyframe that has a
/// transform, carrying earlier values forward, so the lists interpolate cleanly.
pub fn frames(tr: &Track) -> Vec<Frame> {
    let any = |f: fn(&crate::spec::Keyframe) -> bool| tr.keyframes.iter().any(f);
    let (use_t, use_s, use_r) = (
        any(|k| k.x.is_some() || k.y.is_some()),
        any(|k| k.scale.is_some()),
        any(|k| k.rotate.is_some()),
    );
    let (mut x, mut y, mut s, mut r) = (0.0, 0.0, 1.0, 0.0);
    tr.keyframes
        .iter()
        .map(|k| {
            let mut d: Vec<(&'static str, &'static str, String)> = vec![];
            if let Some(o) = k.opacity {
                d.push(("opacity", "opacity", num(o)));
            }
            if k.has_transform() {
                x = k.x.unwrap_or(x);
                y = k.y.unwrap_or(y);
                s = k.scale.unwrap_or(s);
                r = k.rotate.unwrap_or(r);
                let mut parts = vec![];
                if use_t {
                    parts.push(format!("translate({}px, {}px)", num(x), num(y)));
                }
                if use_s {
                    parts.push(format!("scale({})", num(s)));
                }
                if use_r {
                    parts.push(format!("rotate({}deg)", num(r)));
                }
                d.push(("transform", "transform", parts.join(" ")));
            }
            if let Some(b) = k.blur {
                d.push(("filter", "filter", format!("blur({}px)", num(b))));
            }
            if let Some(c) = k.clip {
                d.push(("clip-path", "clipPath", format!("inset(0 0 {}% 0)", num(c))));
            }
            for (css, js, v) in [
                ("box-shadow", "boxShadow", &k.shadow),
                ("color", "color", &k.color),
                ("background", "background", &k.background),
                ("width", "width", &k.width),
                ("height", "height", &k.height),
            ] {
                if let Some(v) = v {
                    d.push((css, js, v.trim().to_string()));
                }
            }
            Frame {
                offset: k.offset,
                decls: d,
            }
        })
        .collect()
}

/// The frames used when reduced motion is on, or None for no animation.
pub fn reduced_frames(tr: &Track) -> Option<Vec<Frame>> {
    let all = frames(tr);
    match tr.reduced_motion {
        ReducedMotion::Keep => Some(all),
        ReducedMotion::None => None,
        ReducedMotion::Opacity => {
            let f: Vec<Frame> = all.iter().map(Frame::only_opacity).collect();
            f.iter().any(|x| !x.decls.is_empty()).then_some(f)
        }
    }
}

// ------------------------------------------------------------- selectors

/// A declaration that leaves the element as it is.
fn is_identity(d: &(&'static str, &'static str, String)) -> bool {
    let v = d.2.as_str();
    match d.0 {
        "opacity" => v == "1",
        "transform" => v
            .split(") ")
            .map(|p| p.trim_end_matches(')'))
            .all(|p| matches!(p, "translate(0px, 0px" | "scale(1" | "rotate(0deg")),
        "filter" => v == "blur(0px)",
        "clip-path" => v == "inset(0 0 0% 0)",
        "box-shadow" => v == "none",
        _ => false,
    }
}

fn group(sel: &str) -> String {
    let s = sel.trim();
    if s.contains(',') {
        format!(":is({s})")
    } else {
        s.to_string()
    }
}

/// The animated elements: the selector, or its staggered children.
pub fn elements(tr: &Track) -> String {
    match &tr.stagger {
        Some(st) => format!("{} > {}", group(&tr.selector), group(&st.children)),
        None => group(&tr.selector),
    }
}

/// The animated elements while `target` is in a state (`state` is a suffix
/// such as `:hover` or `.km-in`).
fn in_state(tr: &Track, target: Option<&str>, state: &str) -> String {
    let own = group(&tr.selector);
    let target = target.map(str::trim).filter(|t| !t.is_empty());
    match target {
        None => match &tr.stagger {
            Some(st) => format!("{own}{state} > {}", group(&st.children)),
            None => format!("{own}{state}"),
        },
        Some(t) if t == tr.selector.trim() => in_state(tr, None, state),
        Some(t) => {
            let els = elements(tr);
            let t = group(t);
            if let Some(rest) = els.strip_prefix(&format!("{t} ")) {
                format!("{t}{state} {rest}")
            } else {
                format!("{t}{state} :is({els}), {t}{state}:is({els})")
            }
        }
    }
}

fn stagger_var(tr: &Track) -> String {
    format!("--km-i-{}", tr.id)
}

fn delay_css(tr: &Track) -> String {
    let base = ms(tr.delay);
    match &tr.stagger {
        Some(st) if st.step > 0.0 => format!(
            "calc({base}ms + var({}, 0) * {}ms)",
            stagger_var(tr),
            ms(st.step)
        ),
        _ => format!("{base}ms"),
    }
}

fn ease_css(tr: &Track) -> String {
    match &tr.easing {
        Easing::Spring { .. } => format!("var(--km-ease-{})", tr.id),
        e => ease::css(e),
    }
}

fn iterations(tr: &Track, looping: bool) -> String {
    match tr.iterations.count() {
        None => "infinite".into(),
        Some(n) if looping && n == 1.0 => "infinite".into(),
        Some(n) => num(n),
    }
}

// -------------------------------------------------------------------- CSS

fn keyframes_css(name: &str, frames: &[Frame], indent: &str) -> String {
    let mut s = format!("{indent}@keyframes {name} {{\n");
    for f in frames {
        let _ = writeln!(s, "{indent}  {}% {{ {} }}", num(f.offset * 100.0), f.css());
    }
    let _ = writeln!(s, "{indent}}}");
    s
}

fn track_css(sc: &Scene, tr: &Track) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "/* {} · {} · {} {}ms, {} */",
        sc.title(),
        elements(tr),
        if sc.trigger.is_transition() {
            "transition"
        } else {
            "animation"
        },
        ms(tr.duration),
        ease::label(&tr.easing)
    );
    if let (Easing::Spring { .. }, Some(fallback)) = (&tr.easing, ease::fallback_css(&tr.easing)) {
        let _ = writeln!(s, ":root {{ --km-ease-{}: {fallback}; }}", tr.id);
        let _ = writeln!(
            s,
            "@supports (animation-timing-function: linear(0, 1)) {{\n  :root {{ --km-ease-{}: {}; }}\n}}",
            tr.id,
            ease::css(&tr.easing)
        );
    }
    if let Some(st) = &tr.stagger
        && st.step > 0.0
        && matches!(st.order, Order::First | Order::Last)
    {
        let pseudo = if st.order == Order::First {
            "nth-child"
        } else {
            "nth-last-child"
        };
        let parent = group(&tr.selector);
        let kids = group(&st.children);
        for i in 1..=STAGGER_CAP {
            let at = if i == STAGGER_CAP {
                format!("n+{i}")
            } else {
                i.to_string()
            };
            let _ = writeln!(
                s,
                "{parent} > {kids}:{pseudo}({at} of {}) {{ {}: {}; }}",
                st.children.trim(),
                stagger_var(tr),
                i - 1
            );
        }
    }
    let els = elements(tr);
    let frames = frames(tr);
    let reduced = reduced_frames(tr);
    let keep = tr.reduced_motion == ReducedMotion::Keep;

    match &sc.trigger {
        Trigger::Press { .. } => {
            s.push_str("/* Played by motion.js on pointer down. */\n");
        }
        t if t.is_transition() => {
            let state = match t {
                Trigger::Hover { .. } => ":hover".to_string(),
                Trigger::Focus { .. } => ":focus-visible".to_string(),
                Trigger::State { class, .. } => format!(".{class}"),
                _ => String::new(),
            };
            let active = in_state(tr, t.target(), &state);
            let (first, last) = (frames.first(), frames.last());
            // The resting state, leaving out values that change nothing (so the
            // page's own styles still apply).
            if let Some(f) = first {
                let rest = Frame {
                    offset: 0.0,
                    decls: f
                        .decls
                        .iter()
                        .filter(|d| !is_identity(d))
                        .cloned()
                        .collect(),
                };
                if !rest.decls.is_empty() {
                    let _ = writeln!(s, "{els} {{ {} }}", rest.css());
                }
            }
            if let Some(l) = last {
                let _ = writeln!(s, "{active} {{ {} }}", l.css());
            }
            let mut props: Vec<&str> = vec![];
            for f in &frames {
                for d in &f.decls {
                    if !props.contains(&d.0) {
                        props.push(d.0);
                    }
                }
            }
            let list = |props: &[&str], dur: i64, ease: &str| {
                props
                    .iter()
                    .map(|p| format!("{p} {dur}ms {ease} {}", delay_css(tr)))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let full = list(&props, ms(tr.duration), &ease_css(tr));
            if keep {
                let _ = writeln!(s, "{els} {{ transition: {full}; }}");
            } else {
                let _ = writeln!(
                    s,
                    "@media (prefers-reduced-motion: no-preference) {{\n  {els} {{ transition: {full}; }}\n}}"
                );
                if tr.reduced_motion == ReducedMotion::Opacity && props.contains(&"opacity") {
                    let _ = writeln!(
                        s,
                        "@media (prefers-reduced-motion: reduce) {{\n  {els} {{ transition: {}; }}\n}}",
                        list(&["opacity"], ms(tr.duration).min(REDUCED_MS), "ease-out")
                    );
                }
            }
        }
        t => {
            // Load, loop and scroll: CSS animations.
            let looping = matches!(t, Trigger::Loop);
            let scroll = matches!(t, Trigger::Scroll { .. });
            let name = format!("km-{}", tr.id);
            let runner = if scroll {
                in_state(tr, t.target(), ".km-in")
            } else {
                els.clone()
            };
            let anim = |name: &str, dur: i64, ease: &str| {
                format!(
                    "{name} {dur}ms {ease} {} {} {} {}",
                    delay_css(tr),
                    iterations(tr, looping),
                    tr.direction.css(),
                    tr.fill.css()
                )
            };
            let set = |frames: &[Frame], name: &str, dur: i64, ease: &str| {
                let mut b = keyframes_css(name, frames, "  ");
                if scroll
                    && let Some(f) = frames.first()
                    && !f.decls.is_empty()
                {
                    // Hidden in its first state until it scrolls into view.
                    let _ = writeln!(b, "  {els} {{ {} }}", f.css());
                }
                let _ = writeln!(b, "  {runner} {{ animation: {}; }}", anim(name, dur, ease));
                b
            };
            // Scroll reveals need motion.js; without scripting the content just shows.
            let script = if scroll {
                " and (scripting: enabled)"
            } else {
                ""
            };
            if keep {
                let _ = write!(
                    s,
                    "@media all{script} {{\n{}}}\n",
                    set(&frames, &name, ms(tr.duration), &ease_css(tr))
                );
            } else {
                let _ = write!(
                    s,
                    "@media (prefers-reduced-motion: no-preference){script} {{\n{}}}\n",
                    set(&frames, &name, ms(tr.duration), &ease_css(tr))
                );
                if let Some(rf) = &reduced {
                    let _ = write!(
                        s,
                        "@media (prefers-reduced-motion: reduce){script} {{\n{}}}\n",
                        set(
                            rf,
                            &format!("{name}-rm"),
                            ms(tr.duration).min(REDUCED_MS),
                            "ease-out"
                        )
                    );
                }
            }
        }
    }
    s
}

const CSS_HEAD: &str = "/* Generated by Kiln from motion.json.\n   Change the animations in motion.json (or ask the Motion agent), not in the marked\n   blocks: a block edited by hand is kept as it is and shows as custom code.\n   Your own CSS can go after the blocks. */\n";

// --------------------------------------------------------------------- JS

/// The JS runtime: scroll triggers, stagger order, press animations.
pub const RUNTIME_JS: &str = r#"// Generated by Kiln from motion.json. Plain JavaScript, no libraries.
const kmReduce = matchMedia('(prefers-reduced-motion: reduce)').matches;
const kmLinear = typeof CSS !== 'undefined' && CSS.supports('animation-timing-function', 'linear(0, 1)');

/** A spring's linear() easing where supported, otherwise its cubic-bezier fallback. */
function kmEase(linear, fallback) {
  return kmLinear ? linear : fallback;
}

/** Stagger position of child i of n: first, last, center or random (a fixed shuffle). */
function kmOrder(i, n, order) {
  if (order === 'last') return n - 1 - i;
  if (order === 'center') return Math.abs(i - (n - 1) / 2);
  if (order === 'random') {
    const p = [...Array(n).keys()];
    let s = (Math.imul(n, 2654435761) ^ 0x9e3779b9) >>> 0;
    for (let k = n - 1; k > 0; k--) {
      s = (Math.imul(s, 1664525) + 1013904223) >>> 0;
      const j = s % (k + 1);
      [p[k], p[j]] = [p[j], p[k]];
    }
    return p.indexOf(i);
  }
  return i;
}

/** Adds .km-in to each `sel` element when it scrolls into view. */
function kmInView(sel, threshold, once) {
  const io = new IntersectionObserver((entries) => {
    for (const e of entries) {
      if (e.isIntersecting) {
        e.target.classList.add('km-in');
        if (once) io.unobserve(e.target);
      } else if (!once) {
        e.target.classList.remove('km-in');
      }
    }
  }, { threshold });
  document.querySelectorAll(sel).forEach((el) => io.observe(el));
}

/** Sets the stagger index of `sel`'s `children` for center and random orders. */
function kmStagger(sel, children, order, name) {
  document.querySelectorAll(sel).forEach((root) => {
    const kids = [...root.children].filter((c) => c.matches(children));
    kids.forEach((c, i) => c.style.setProperty(name, String(kmOrder(i, kids.length, order))));
  });
}

/** Plays `frames` on `els` (inside or equal to the pressed `target`) on pointer down. */
function kmPress(target, els, frames, reduced, timing) {
  const { step = 0, order = 'first', ...opts } = timing;
  document.addEventListener('pointerdown', (ev) => {
    const t = ev.target instanceof Element ? ev.target.closest(target) : null;
    const kf = kmReduce ? reduced : frames;
    if (!t || !kf) return;
    const list = t.matches(els) ? [t] : [...t.querySelectorAll(els)];
    list.forEach((el, i) => el.animate(kf, { ...opts, delay: opts.delay + kmOrder(i, list.length, order) * step }));
  });
}
"#;

fn js_str(s: &str) -> String {
    serde_json::to_string(s.trim()).unwrap_or_else(|_| "\"\"".into())
}

/// A track's JS block body, or None when it needs no script.
fn track_js(sc: &Scene, tr: &Track) -> Option<String> {
    let mut s = String::new();
    if let Trigger::Scroll {
        target,
        threshold,
        once,
    } = &sc.trigger
    {
        let t = target.as_deref().unwrap_or(&tr.selector);
        let _ = writeln!(s, "kmInView({}, {}, {once});", js_str(t), num(*threshold));
    }
    if let Some(st) = &tr.stagger
        && st.step > 0.0
        && matches!(st.order, Order::Center | Order::Random)
        && !matches!(sc.trigger, Trigger::Press { .. })
    {
        let order = if st.order == Order::Center {
            "center"
        } else {
            "random"
        };
        let _ = writeln!(
            s,
            "kmStagger({}, {}, '{order}', '{}');",
            js_str(&tr.selector),
            js_str(&st.children),
            stagger_var(tr)
        );
    }
    if let Trigger::Press { target } = &sc.trigger {
        let target = target.as_deref().unwrap_or(&tr.selector);
        let frames: Vec<Value> = frames(tr).iter().map(Frame::waapi).collect();
        let reduced = reduced_frames(tr)
            .map(|f| Value::Array(f.iter().map(Frame::waapi).collect()))
            .unwrap_or(Value::Null);
        let easing = match ease::fallback_css(&tr.easing) {
            Some(fb) => format!(
                "kmEase({}, {})",
                js_str(&ease::css(&tr.easing)),
                js_str(&fb)
            ),
            None => js_str(&ease::css(&tr.easing)),
        };
        let iterations = match tr.iterations.count() {
            Some(n) => num(n),
            None => "Infinity".into(),
        };
        let (step, order) = match &tr.stagger {
            Some(st) => (
                ms(st.step),
                serde_json::to_value(st.order)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_string))
                    .unwrap_or_else(|| "first".into()),
            ),
            None => (0, "first".into()),
        };
        let _ = writeln!(
            s,
            "kmPress({}, {}, {}, {}, {{ duration: {}, delay: {}, easing: {easing}, iterations: {iterations}, direction: '{}', fill: '{}', step: {step}, order: '{order}' }});",
            js_str(target),
            js_str(&elements(tr)),
            Value::Array(frames),
            reduced,
            ms(tr.duration),
            ms(tr.delay),
            tr.direction.css(),
            // A press plays and lets go; a held fill would pile up on every press.
            if tr.fill == crate::spec::Fill::Both {
                "none"
            } else {
                tr.fill.css()
            }
        );
    }
    (!s.is_empty()).then(|| format!("// {} · {}\n{s}", sc.title(), elements(tr)))
}

// ---------------------------------------------------------------- compile

/// Compile `spec` against the current motion.css and motion.js, keeping
/// hand-edited blocks (unless their track is in `regenerate`) and the user's
/// own code outside the blocks.
pub fn compile(spec: &MotionSpec, css_now: &str, js_now: &str, regenerate: &[String]) -> Compiled {
    let (css_found, css_outside) = blocks(css_now);
    let (js_found, js_outside) = blocks(js_now);
    let edited = |found: &[Found], key: &str| -> Option<String> {
        found
            .iter()
            .find(|f| f.key == key && f.edited)
            .map(|f| f.text.clone())
    };
    let mut custom: Vec<String> = vec![];
    let mut used_keys: Vec<String> = vec![];
    let mut css = String::new();
    let mut js = String::new();

    let head = edited(&css_found, "head").unwrap_or_else(|| block("head", CSS_HEAD));
    css.push_str(&head);
    used_keys.push("head".into());
    let runtime = edited(&js_found, "runtime").unwrap_or_else(|| block("runtime", RUNTIME_JS));
    js.push_str(&runtime);
    used_keys.push("runtime".into());

    for sc in &spec.scenes {
        for tr in &sc.tracks {
            let key = format!("track:{}", tr.id);
            used_keys.push(key.clone());
            let redo = regenerate.iter().any(|r| r == &tr.id);
            let kept_css = edited(&css_found, &key).filter(|_| !redo);
            let kept_js = edited(&js_found, &key).filter(|_| !redo);
            let is_custom = kept_css.is_some() || kept_js.is_some();
            if is_custom {
                custom.push(tr.id.clone());
            }
            // A custom track keeps both of its blocks as they are.
            let old = |found: &[Found]| found.iter().find(|f| f.key == key).map(|f| f.text.clone());
            css.push('\n');
            css.push_str(&match (is_custom, kept_css, old(&css_found)) {
                (_, Some(t), _) | (true, None, Some(t)) => t,
                _ => block(&key, &track_css(sc, tr)),
            });
            let js_block = match (is_custom, kept_js, old(&js_found)) {
                (_, Some(t), _) | (true, None, Some(t)) => Some(t),
                _ => track_js(sc, tr).map(|b| block(&key, &b)),
            };
            if let Some(b) = js_block {
                js.push('\n');
                js.push_str(&b);
            }
        }
    }
    // Hand-edited blocks of tracks that are gone: the user's code now.
    for (found, out) in [(&css_found, &mut css), (&js_found, &mut js)] {
        for f in found
            .iter()
            .filter(|f| f.edited && !used_keys.contains(&f.key))
        {
            if let Some(id) = f.key.strip_prefix("track:")
                && !custom.iter().any(|c| c == id)
            {
                custom.push(id.to_string());
            }
            out.push('\n');
            out.push_str(&f.text);
        }
    }
    for (outside, out) in [(css_outside, &mut css), (js_outside, &mut js)] {
        let t = outside.trim();
        if !t.is_empty() {
            out.push('\n');
            out.push_str(t);
            out.push('\n');
        }
    }
    Compiled { css, js, custom }
}

// ------------------------------------------------------------------ pages

/// Add `<link rel="stylesheet" href="motion.css">` and
/// `<script src="motion.js" defer></script>` to a page's head, if missing.
/// `prefix` is the path back to the project root (e.g. "../"). None when the
/// page already links both, or has no `<head>` or `<body>` to put them in.
pub fn link_page(html: &str, prefix: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let css_href = format!("{prefix}motion.css");
    let js_src = format!("{prefix}motion.js");
    let has = |attr: &str, value: &str| {
        let v = value.to_ascii_lowercase();
        [
            format!("{attr}=\"{v}\""),
            format!("{attr}='{v}'"),
            format!("{attr}={v}"),
            format!("{attr}=\"./{v}\""),
            format!("{attr}='./{v}'"),
        ]
        .iter()
        .any(|p| lower.contains(p))
    };
    let mut add = String::new();
    if !has("href", &css_href) {
        let _ = writeln!(add, "  <link rel=\"stylesheet\" href=\"{css_href}\">");
    }
    if !has("src", &js_src) {
        let _ = writeln!(add, "  <script src=\"{js_src}\" defer></script>");
    }
    if add.is_empty() {
        return None;
    }
    if let Some(at) = lower.find("</head") {
        let line_start = html[..at].rfind('\n').map(|i| i + 1).unwrap_or(at);
        let (pos, text) = if html[line_start..at].trim().is_empty() {
            (line_start, add)
        } else {
            (at, format!("\n{add}"))
        };
        let mut out = html.to_string();
        out.insert_str(pos, &text);
        return Some(out);
    }
    let body = lower.find("<body")?;
    let mut out = html.to_string();
    out.insert_str(body, &add);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::parse;

    pub(crate) const FIELDNOTE: &str = r#"{
  "version": 1,
  "scenes": [
    { "id": "load", "trigger": { "type": "load" }, "tracks": [
      { "id": "title", "selector": ".hero-title", "delay": 0.32, "duration": 0.6, "easing": "emphasized",
        "keyframes": [ { "offset": 0, "opacity": 0, "y": 24 }, { "offset": 1, "opacity": 1, "y": 0 } ] },
      { "id": "actions", "selector": ".hero-actions", "stagger": { "children": ".cta", "step": 0.06 },
        "delay": 0.68, "duration": 0.5, "easing": { "spring": { "stiffness": 260, "damping": 22 } },
        "keyframes": [ { "offset": 0, "opacity": 0, "y": 10, "scale": 0.96 }, { "offset": 1, "opacity": 1, "y": 0, "scale": 1 } ] } ] },
    { "id": "reveal", "trigger": { "type": "scroll", "target": ".features" }, "tracks": [
      { "id": "cards", "selector": ".features", "stagger": { "children": ".feature", "step": 0.1, "order": "center" },
        "duration": 0.55, "keyframes": [ { "offset": 0, "opacity": 0, "y": 28 }, { "offset": 1, "opacity": 1, "y": 0 } ] } ] },
    { "id": "hover", "trigger": { "type": "hover" }, "tracks": [
      { "id": "lift", "selector": ".cta-primary", "duration": 0.16, "easing": "ease-out",
        "keyframes": [ { "offset": 0, "y": 0, "shadow": "0 0 0 rgba(0,0,0,0)" }, { "offset": 1, "y": -2, "shadow": "0 10px 22px rgba(31,27,22,.22)" } ] } ] },
    { "id": "press", "trigger": { "type": "press" }, "tracks": [
      { "id": "press", "selector": ".cta-primary", "duration": 0.6, "easing": { "spring": { "stiffness": 420, "damping": 14 } },
        "reducedMotion": "none",
        "keyframes": [ { "offset": 0, "scale": 1 }, { "offset": 0.2, "scale": 0.96 }, { "offset": 1, "scale": 1 } ] } ] },
    { "id": "open", "trigger": { "type": "state", "target": ".plan-featured", "class": "is-open" }, "tracks": [
      { "id": "tagpop", "selector": ".plan-featured .tag", "delay": 0.12, "duration": 0.45,
        "keyframes": [ { "offset": 0, "opacity": 0, "scale": 0.6 }, { "offset": 1, "opacity": 1, "scale": 1 } ] } ] }
  ]
}"#;

    #[test]
    fn compiles_every_trigger() {
        let spec = parse(FIELDNOTE).unwrap();
        let out = compile(&spec, "", "", &[]);
        insta::assert_snapshot!("fieldnote_css", out.css);
        insta::assert_snapshot!("fieldnote_js", out.js);
        assert!(out.custom.is_empty());
        // Compiling again gives the same files.
        let again = compile(&spec, &out.css, &out.js, &[]);
        assert_eq!(again, out);
    }

    #[test]
    fn hand_edits_become_custom_code_and_own_code_is_kept() {
        let spec = parse(FIELDNOTE).unwrap();
        let out = compile(&spec, "", "", &[]);
        let css = out.css.replace(
            ".hero-title { animation: km-title 600ms",
            ".hero-title { animation: km-title 900ms",
        ) + "\n.footer .marquee { animation: marquee 30s linear infinite; }\n";
        assert_eq!(custom_tracks(&css, &out.js), vec!["title".to_string()]);
        // The spec changes the title's timing: the hand edit wins, the rest follows the spec.
        let mut spec2 = spec.clone();
        spec2.scenes[0].tracks[0].duration = 0.4;
        spec2.scenes[0].tracks[1].duration = 0.7;
        let next = compile(&spec2, &css, &out.js, &[]);
        assert_eq!(next.custom, vec!["title".to_string()]);
        assert!(next.css.contains("km-title 900ms"));
        assert!(next.css.contains("km-actions 700ms"));
        assert!(
            next.css
                .trim_end()
                .ends_with(".footer .marquee { animation: marquee 30s linear infinite; }")
        );
        // Regenerating the track drops the hand edit.
        let reset = compile(&spec2, &next.css, &next.js, &["title".into()]);
        assert!(reset.custom.is_empty() && reset.css.contains("km-title 400ms"));
        // A deleted track's hand-edited block stays, as the user's code.
        let mut spec3 = spec2.clone();
        spec3.scenes[0].tracks.remove(0);
        let gone = compile(&spec3, &next.css, &next.js, &[]);
        assert!(gone.css.contains("km-title 900ms") && gone.custom == vec!["title".to_string()]);
    }

    #[test]
    fn links_pages_once() {
        let html = "<!doctype html>\n<html>\n<head>\n  <link rel=\"stylesheet\" href=\"styles.css\">\n</head>\n<body></body>\n</html>\n";
        let linked = link_page(html, "").unwrap();
        assert!(linked.contains("  <link rel=\"stylesheet\" href=\"styles.css\">\n  <link rel=\"stylesheet\" href=\"motion.css\">\n  <script src=\"motion.js\" defer></script>\n</head>"));
        assert_eq!(link_page(&linked, ""), None);
        let sub = link_page("<html><head><title>x</title></head></html>", "../").unwrap();
        assert!(sub.contains("href=\"../motion.css\"") && sub.contains("src=\"../motion.js\""));
        assert_eq!(link_page("<p>fragment</p>", ""), None);
    }

    #[test]
    fn transforms_carry_forward() {
        let spec = parse(FIELDNOTE).unwrap();
        let press = &spec.scenes[3].tracks[0];
        let f = frames(press);
        assert_eq!(f[1].css(), "transform: scale(0.96);");
        let actions = &spec.scenes[0].tracks[1];
        assert_eq!(
            frames(actions)[0].css(),
            "opacity: 0; transform: translate(0px, 10px) scale(0.96);"
        );
        assert!(reduced_frames(press).is_none());
        assert_eq!(reduced_frames(actions).unwrap()[0].css(), "opacity: 0;");
    }
}
