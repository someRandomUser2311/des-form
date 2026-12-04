//! The playback plan (what the Animate timeline scrubs, so it shows exactly
//! the code that ships) and the performance report.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::compile::{self, Frame};
use crate::ease::{self, ms};
use crate::spec::{MotionSpec, Order, Track, Trigger};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PlaybackPlan {
    pub scenes: Vec<PlanScene>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PlanScene {
    pub id: String,
    pub title: String,
    /// load, scroll, hover, press, focus, state or loop.
    pub trigger: String,
    pub target: Option<String>,
    pub tracks: Vec<PlanTrack>,
}

/// One track, ready for `Element.animate()`: delays for staggered children
/// come from [`stagger_index`] (kmOrder in motion.js).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PlanTrack {
    pub id: String,
    pub selector: String,
    /// Selector for the animated elements (the selector or its staggered children).
    pub elements: String,
    pub children: Option<String>,
    pub order: Order,
    pub step_ms: u32,
    pub delay_ms: u32,
    pub duration_ms: u32,
    /// None: infinite.
    pub iterations: Option<f64>,
    pub direction: String,
    pub fill: String,
    pub easing: String,
    /// For springs where `linear()` isn't supported.
    pub easing_fallback: Option<String>,
    pub easing_label: String,
    pub keyframes: Vec<PlanFrame>,
    /// With reduced motion; None for no animation.
    pub reduced: Option<Vec<PlanFrame>>,
    pub perf: PerfClass,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PlanFrame {
    pub offset: f64,
    /// WAAPI property names (opacity, transform, clipPath…) to values.
    pub props: BTreeMap<String, String>,
}

impl From<&Frame> for PlanFrame {
    fn from(f: &Frame) -> Self {
        PlanFrame {
            offset: f.offset,
            props: f
                .decls
                .iter()
                .map(|(_, p, v)| ((*p).to_string(), v.clone()))
                .collect(),
        }
    }
}

fn to_ms(seconds: f64) -> u32 {
    ms(seconds).max(0) as u32
}

pub fn playback_plan(spec: &MotionSpec) -> PlaybackPlan {
    PlaybackPlan {
        scenes: spec
            .scenes
            .iter()
            .map(|sc| PlanScene {
                id: sc.id.clone(),
                title: sc.title(),
                trigger: sc.trigger.kind().into(),
                target: sc.trigger.target().map(str::to_string),
                tracks: sc
                    .tracks
                    .iter()
                    .map(|tr| PlanTrack {
                        id: tr.id.clone(),
                        selector: tr.selector.clone(),
                        elements: compile::elements(tr),
                        children: tr.stagger.as_ref().map(|s| s.children.clone()),
                        order: tr.stagger.as_ref().map(|s| s.order).unwrap_or_default(),
                        step_ms: tr.stagger.as_ref().map(|s| to_ms(s.step)).unwrap_or(0),
                        delay_ms: to_ms(tr.delay),
                        duration_ms: to_ms(tr.duration),
                        iterations: match (&sc.trigger, tr.iterations.count()) {
                            (Trigger::Loop, Some(1.0)) => None,
                            (_, n) => n,
                        },
                        direction: tr.direction.css().into(),
                        fill: tr.fill.css().into(),
                        easing: ease::css(&tr.easing),
                        easing_fallback: ease::fallback_css(&tr.easing),
                        easing_label: ease::label(&tr.easing),
                        keyframes: compile::frames(tr).iter().map(PlanFrame::from).collect(),
                        reduced: compile::reduced_frames(tr)
                            .map(|f| f.iter().map(PlanFrame::from).collect()),
                        perf: classify(tr).0,
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// Stagger position of child `i` of `n`; the same as `kmOrder` in motion.js.
pub fn stagger_index(i: usize, n: usize, order: Order) -> f64 {
    match order {
        Order::First => i as f64,
        Order::Last => (n - 1 - i.min(n.saturating_sub(1))) as f64,
        Order::Center => (i as f64 - (n as f64 - 1.0) / 2.0).abs(),
        Order::Random => {
            let mut p: Vec<usize> = (0..n).collect();
            let mut s = (n as u32).wrapping_mul(2654435761) ^ 0x9e37_79b9;
            for k in (1..n).rev() {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                let j = (s % (k as u32 + 1)) as usize;
                p.swap(k, j);
            }
            p.iter().position(|&x| x == i).unwrap_or(i) as f64
        }
    }
}

/// When the track's last element finishes, in ms, for `n` animated elements
/// (one iteration).
pub fn track_end_ms(tr: &Track, n: usize) -> f64 {
    let n = n.max(1);
    let step = tr.stagger.as_ref().map(|s| s.step).unwrap_or(0.0);
    let order = tr.stagger.as_ref().map(|s| s.order).unwrap_or_default();
    let last = (0..n)
        .map(|i| stagger_index(i, n, order))
        .fold(0.0, f64::max);
    (tr.delay + last * step + tr.duration) * 1000.0
}

// -------------------------------------------------------------------- perf

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum PerfClass {
    /// Only transform and opacity.
    Compositor,
    /// Repaints every frame (filter, clip-path, shadow, colours).
    Paint,
    /// Recalculates layout every frame (width, height).
    Layout,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TrackPerf {
    pub id: String,
    pub class: PerfClass,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PerfReport {
    pub tracks: Vec<TrackPerf>,
    pub warnings: Vec<String>,
}

fn classify(tr: &Track) -> (PerfClass, String) {
    let has = |f: fn(&crate::spec::Keyframe) -> bool| tr.keyframes.iter().any(f);
    if has(|k| k.width.is_some() || k.height.is_some()) {
        return (
            PerfClass::Layout,
            "Animates width or height: the layout is recalculated every frame, which can stutter on slower machines. Prefer scale or clip.".into(),
        );
    }
    let mut paint = vec![];
    if has(|k| k.blur.is_some()) {
        paint.push("blur");
    }
    if has(|k| k.clip.is_some()) {
        paint.push("clip-path");
    }
    if has(|k| k.shadow.is_some()) {
        paint.push("box-shadow");
    }
    if has(|k| k.color.is_some() || k.background.is_some()) {
        paint.push("colour");
    }
    if !paint.is_empty() {
        return (
            PerfClass::Paint,
            format!(
                "Repaints every frame ({}). Fine for a few elements; avoid it on long lists.",
                paint.join(", ")
            ),
        );
    }
    (
        PerfClass::Compositor,
        "Compositor-friendly: only transform and opacity, so it stays smooth.".into(),
    )
}

pub fn perf(spec: &MotionSpec) -> PerfReport {
    let mut r = PerfReport::default();
    let mut on_load = 0;
    let mut groups = 0;
    for sc in &spec.scenes {
        for tr in &sc.tracks {
            let (class, note) = classify(tr);
            r.tracks.push(TrackPerf {
                id: tr.id.clone(),
                class,
                note,
            });
            if class == PerfClass::Layout {
                r.warnings.push(format!(
                    "{} animates width or height, which recalculates layout every frame.",
                    tr.id
                ));
            }
            if class == PerfClass::Paint && tr.stagger.is_some() {
                r.warnings.push(format!(
                    "{} repaints every frame on each staggered child; keep the list short or use transform and opacity.",
                    tr.id
                ));
            }
            let entrance = matches!(sc.trigger, Trigger::Load | Trigger::Scroll { .. });
            if entrance && tr.iterations.count() == Some(1.0) && tr.delay + tr.duration > 2.0 {
                r.warnings.push(format!(
                    "{} takes {:.1}s to finish; entrances longer than about a second feel slow.",
                    tr.id,
                    tr.delay + tr.duration
                ));
            }
            if matches!(sc.trigger, Trigger::Load) {
                on_load += 1;
                if tr.stagger.is_some() {
                    groups += 1;
                }
            }
        }
    }
    if on_load > 6 || (on_load > 3 && groups > 1) {
        r.warnings.push(format!(
            "{on_load} animations{} start on page load. That much motion at once is distracting and can drop frames; move some to scroll or trim them.",
            if groups > 0 {
                format!(" ({groups} of them staggered groups)")
            } else {
                String::new()
            }
        ));
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::parse;

    #[test]
    fn stagger_orders() {
        let n = 5;
        let idx = |o| (0..n).map(|i| stagger_index(i, n, o)).collect::<Vec<_>>();
        assert_eq!(idx(Order::First), vec![0.0, 1.0, 2.0, 3.0, 4.0]);
        assert_eq!(idx(Order::Last), vec![4.0, 3.0, 2.0, 1.0, 0.0]);
        assert_eq!(idx(Order::Center), vec![2.0, 1.0, 0.0, 1.0, 2.0]);
        let mut r = idx(Order::Random);
        assert_ne!(r, idx(Order::First));
        // Pinned: kmOrder in motion.js gives the same (checked against node).
        assert_eq!(r, vec![2.0, 4.0, 3.0, 1.0, 0.0]);
        r.sort_by(f64::total_cmp);
        assert_eq!(r, idx(Order::First), "random is a permutation");
    }

    #[test]
    fn plan_and_perf() {
        let spec = parse(
            r#"{ "version": 1, "scenes": [ { "id": "s", "trigger": { "type": "scroll" }, "tracks": [
              { "id": "cards", "selector": ".features", "stagger": { "children": ".card", "step": 0.1 }, "duration": 0.5,
                "keyframes": [ { "offset": 0, "opacity": 0, "y": 20, "blur": 4 }, { "offset": 1, "opacity": 1, "y": 0, "blur": 0 } ] },
              { "id": "grow", "selector": ".bar", "duration": 3, "keyframes": [ { "offset": 0, "width": "0%" }, { "offset": 1, "width": "100%" } ] } ] } ] }"#,
        )
        .unwrap();
        let p = playback_plan(&spec);
        let t = &p.scenes[0].tracks[0];
        assert_eq!(
            (t.elements.as_str(), t.step_ms, t.duration_ms),
            (".features > .card", 100, 500)
        );
        assert_eq!(t.keyframes[0].props["transform"], "translate(0px, 20px)");
        assert_eq!(t.keyframes[0].props["filter"], "blur(4px)");
        assert_eq!(t.reduced.as_ref().unwrap()[1].props.len(), 1);
        assert_eq!(track_end_ms(&spec.scenes[0].tracks[0], 3), 700.0);
        let r = perf(&spec);
        assert_eq!(r.tracks[0].class, PerfClass::Paint);
        assert_eq!(r.tracks[1].class, PerfClass::Layout);
        assert_eq!(r.warnings.len(), 3, "{:?}", r.warnings);
    }
}
