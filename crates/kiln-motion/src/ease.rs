//! Easing curves: presets, cubic-bezier, and springs sampled into CSS `linear()`.

use crate::spec::{Easing, Spring};

/// The cubic-bezier behind a preset name (None for unknown names).
pub fn preset(name: &str) -> Option<[f64; 4]> {
    Some(match name {
        "linear" => [0.0, 0.0, 1.0, 1.0],
        "ease" => [0.25, 0.1, 0.25, 1.0],
        "ease-in" => [0.42, 0.0, 1.0, 1.0],
        "ease-out" => [0.0, 0.0, 0.58, 1.0],
        "ease-in-out" => [0.42, 0.0, 0.58, 1.0],
        "smooth" => [0.2, 0.8, 0.2, 1.0],
        "emphasized" => [0.2, 0.0, 0.0, 1.0],
        "overshoot" => [0.34, 1.56, 0.64, 1.0],
        _ => return None,
    })
}

/// A number for CSS: at most 3 decimals, no trailing zeros.
pub fn num(v: f64) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    let r = if r == 0.0 { 0.0 } else { r };
    let s = format!("{r:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_string()
}

/// Seconds to whole milliseconds.
pub fn ms(seconds: f64) -> i64 {
    (seconds * 1000.0).round() as i64
}

fn bezier_css(v: [f64; 4]) -> String {
    format!(
        "cubic-bezier({}, {}, {}, {})",
        num(v[0]),
        num(v[1]),
        num(v[2]),
        num(v[3])
    )
}

/// The spring's position over time, sampled at `SAMPLES + 1` evenly spaced
/// points from 0 to its settle time, and the settle time in seconds.
pub const SAMPLES: usize = 32;

pub fn spring_samples(s: Spring) -> (Vec<f64>, f64) {
    let dt = 1.0 / 1000.0;
    let (mut x, mut v, mut t, mut still) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let mut raw = vec![0.0];
    let mut settle = 0.0;
    while t < 3.0 {
        let a = (-s.stiffness * (x - 1.0) - s.damping * v) / s.mass;
        v += a * dt;
        x += v * dt;
        t += dt;
        raw.push(x);
        if (x - 1.0).abs() < 0.002 && v.abs() < 0.02 {
            still += dt;
            if still > 0.04 {
                settle = t;
                break;
            }
        } else {
            still = 0.0;
        }
    }
    if settle == 0.0 {
        settle = t;
    }
    let last = raw.len() - 1;
    let pts = (0..=SAMPLES)
        .map(|i| match i {
            0 => 0.0,
            i if i == SAMPLES => 1.0,
            i => raw[((i as f64 / SAMPLES as f64) * last as f64).round() as usize],
        })
        .collect();
    (pts, settle)
}

/// A cubic-bezier close to the spring, for browsers without `linear()`.
pub fn spring_fallback(s: Spring) -> [f64; 4] {
    let (pts, _) = spring_samples(s);
    let peak = pts.iter().cloned().fold(0.0, f64::max);
    if peak > 1.08 {
        preset("overshoot").unwrap_or([0.34, 1.56, 0.64, 1.0])
    } else if peak > 1.01 {
        [0.25, 1.2, 0.5, 1.0]
    } else {
        preset("smooth").unwrap_or([0.2, 0.8, 0.2, 1.0])
    }
}

pub fn spring_linear(s: Spring) -> String {
    let (pts, _) = spring_samples(s);
    format!(
        "linear({})",
        pts.iter().map(|p| num(*p)).collect::<Vec<_>>().join(", ")
    )
}

/// The CSS timing function. Springs give `linear(…)`; see [`fallback_css`].
pub fn css(e: &Easing) -> String {
    match e {
        Easing::Named(n) => match n.as_str() {
            "linear" | "ease" | "ease-in" | "ease-out" | "ease-in-out" => n.clone(),
            other => bezier_css(preset(other).unwrap_or([0.2, 0.8, 0.2, 1.0])),
        },
        Easing::Bezier { cubic_bezier } => bezier_css(*cubic_bezier),
        Easing::Spring { spring } => spring_linear(*spring),
    }
}

/// For springs: the cubic-bezier used where `linear()` isn't supported.
pub fn fallback_css(e: &Easing) -> Option<String> {
    match e {
        Easing::Spring { spring } => Some(bezier_css(spring_fallback(*spring))),
        _ => None,
    }
}

/// A short label, e.g. "smooth", "spring 260/22/1", "custom".
pub fn label(e: &Easing) -> String {
    match e {
        Easing::Named(n) => n.clone(),
        Easing::Bezier { cubic_bezier } => {
            for n in crate::spec::NAMED_EASINGS {
                if let Some(p) = preset(n)
                    && p.iter()
                        .zip(cubic_bezier)
                        .all(|(a, b)| (a - b).abs() < 0.005)
                {
                    return n.to_string();
                }
            }
            "custom".into()
        }
        Easing::Spring { spring } => format!(
            "spring {}/{}/{}",
            num(spring.stiffness),
            num(spring.damping),
            num(spring.mass)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn springs_overshoot_and_settle() {
        let bouncy = Spring {
            stiffness: 420.0,
            damping: 14.0,
            mass: 1.0,
        };
        let (pts, settle) = spring_samples(bouncy);
        assert_eq!(pts.len(), SAMPLES + 1);
        assert_eq!((pts[0], pts[SAMPLES]), (0.0, 1.0));
        assert!(
            pts.iter().any(|p| *p > 1.1),
            "underdamped springs overshoot"
        );
        assert!(settle > 0.2 && settle < 3.0, "{settle}");
        assert!(spring_linear(bouncy).starts_with("linear(0, "));
        assert_eq!(spring_fallback(bouncy), preset("overshoot").unwrap());
        let calm = Spring {
            stiffness: 100.0,
            damping: 30.0,
            mass: 1.0,
        };
        assert!(spring_samples(calm).0.iter().all(|p| *p <= 1.0005));
        assert_eq!(spring_fallback(calm), preset("smooth").unwrap());
    }

    #[test]
    fn css_and_labels() {
        assert_eq!(css(&Easing::Named("ease-out".into())), "ease-out");
        assert_eq!(
            css(&Easing::Named("overshoot".into())),
            "cubic-bezier(0.34, 1.56, 0.64, 1)"
        );
        assert_eq!(
            label(&Easing::Bezier {
                cubic_bezier: [0.2, 0.0, 0.0, 1.0]
            }),
            "emphasized"
        );
        assert_eq!(num(0.1 + 0.2), "0.3");
        assert_eq!(num(-0.0), "0");
        assert_eq!(num(12.0), "12");
        assert_eq!(ms(0.555), 555);
    }
}
