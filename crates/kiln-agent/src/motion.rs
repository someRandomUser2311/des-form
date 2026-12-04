//! Motion files: read_motion / write_motion, and applying a spec to the
//! project (motion.json, the generated motion.css and motion.js, and links
//! from every page). The app uses [`apply`] too, when motion.json is saved
//! from the code view.

use kiln_motion::{CSS_FILE, JS_FILE, MotionSpec, PerfReport, PlaybackPlan, SPEC_FILE};
use kiln_providers::ToolDef;
use serde::Serialize;
use serde_json::{Value, json};

use crate::fs::ProjectFs;
use crate::tools::{ToolOutput, diffstat};

pub const READ_MOTION: &str = "read_motion";
pub const WRITE_MOTION: &str = "write_motion";

pub fn definitions(write: bool) -> Vec<ToolDef> {
    let mut d = vec![ToolDef::function(
        READ_MOTION,
        "Read the project's animations (motion.json), the format, and performance notes. Call this before changing animations.",
        json!({ "type": "object", "properties": {}, "additionalProperties": false }),
    )];
    if write {
        d.push(ToolDef::function(
            WRITE_MOTION,
            "Replace motion.json with a complete spec (every scene, including ones you keep). Kiln validates it, regenerates motion.css and motion.js and links them from every page. Don't write those files yourself.",
            json!({
                "type": "object",
                "properties": {
                    "spec": { "type": "object", "description": "The whole motion.json: {\"version\": 1, \"scenes\": [...]}, as read_motion describes" },
                    "regenerate": { "type": "array", "items": { "type": "string" }, "description": "Track ids whose hand-edited code (custom code) should be replaced; only when the user asks" }
                },
                "required": ["spec"],
                "additionalProperties": false
            }),
        ));
    }
    d
}

/// Everything the Animate timeline needs. A missing motion.json is an empty spec.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MotionState {
    pub spec: MotionSpec,
    /// motion.json doesn't parse or validate (then `spec` is empty and the
    /// timeline is read-only until it's fixed in the code view).
    pub errors: Vec<String>,
    pub plan: PlaybackPlan,
    pub perf: PerfReport,
    /// Tracks whose generated code was edited by hand (read-only on the timeline).
    pub custom: Vec<String>,
    /// The generated code, for the Code tab.
    pub css: String,
    pub js: String,
}

pub fn state(fs: &dyn ProjectFs) -> MotionState {
    let read = |p: &str| fs.read(p).ok().flatten().unwrap_or_default();
    let (spec, errors) = match kiln_motion::parse(&read(SPEC_FILE)) {
        Ok(s) => (s, vec![]),
        Err(e) => (MotionSpec::default(), e),
    };
    let css = read(CSS_FILE);
    let js = read(JS_FILE);
    MotionState {
        plan: kiln_motion::playback_plan(&spec),
        perf: kiln_motion::perf(&spec),
        custom: kiln_motion::custom_tracks(&css, &js),
        spec,
        errors,
        css,
        js,
    }
}

/// One file changed by [`apply`]: path, lines added, lines removed.
#[derive(Debug, Clone, PartialEq)]
pub struct Changed {
    pub path: String,
    pub added: u32,
    pub removed: u32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Applied {
    pub changed: Vec<Changed>,
    /// Tracks kept as hand-edited custom code.
    pub custom: Vec<String>,
}

fn put(fs: &dyn ProjectFs, path: &str, text: &str, out: &mut Applied) -> std::io::Result<()> {
    let old = fs.read(path)?.unwrap_or_default();
    if old == text {
        return Ok(());
    }
    fs.write(path, text)?;
    let (added, removed) = diffstat(&old, text);
    out.changed.push(Changed {
        path: path.into(),
        added,
        removed,
    });
    Ok(())
}

/// Write `spec` as motion.json, regenerate motion.css and motion.js (keeping
/// hand-edited blocks unless their track is in `regenerate`) and link them
/// from every HTML page.
pub fn apply(
    fs: &dyn ProjectFs,
    spec: &MotionSpec,
    regenerate: &[String],
) -> std::io::Result<Applied> {
    let mut out = Applied::default();
    put(fs, SPEC_FILE, &kiln_motion::to_text(spec), &mut out)?;
    compile_into(fs, spec, regenerate, &mut out)?;
    Ok(out)
}

/// Regenerate motion.css / motion.js from motion.json as it is on disk (after
/// the user saved it). Errors in the spec are returned and nothing is written.
pub fn recompile(fs: &dyn ProjectFs) -> std::io::Result<Result<Applied, Vec<String>>> {
    let text = fs.read(SPEC_FILE)?.unwrap_or_default();
    let spec = match kiln_motion::parse(&text) {
        Ok(s) => s,
        Err(e) => return Ok(Err(e)),
    };
    let mut out = Applied::default();
    compile_into(fs, &spec, &[], &mut out)?;
    Ok(Ok(out))
}

fn compile_into(
    fs: &dyn ProjectFs,
    spec: &MotionSpec,
    regenerate: &[String],
    out: &mut Applied,
) -> std::io::Result<()> {
    let css = fs.read(CSS_FILE)?.unwrap_or_default();
    let js = fs.read(JS_FILE)?.unwrap_or_default();
    let c = kiln_motion::compile(spec, &css, &js, regenerate);
    put(fs, CSS_FILE, &c.css, out)?;
    put(fs, JS_FILE, &c.js, out)?;
    out.custom = c.custom;
    if spec.scenes.is_empty() {
        return Ok(());
    }
    for f in fs.list()? {
        if !f.path.to_ascii_lowercase().ends_with(".html") {
            continue;
        }
        let depth = f.path.matches('/').count();
        let Some(html) = fs.read(&f.path)? else {
            continue;
        };
        if let Some(linked) = kiln_motion::link_page(&html, &"../".repeat(depth)) {
            put(fs, &f.path, &linked, out)?;
        }
    }
    Ok(())
}

pub fn read(fs: &dyn ProjectFs) -> ToolOutput {
    let text = match fs.read(SPEC_FILE) {
        Ok(t) => t,
        Err(e) => {
            return ToolOutput::err("Couldn't read motion.json", e.to_string(), None);
        }
    };
    let spec = kiln_motion::parse(text.as_deref().unwrap_or(""));
    let mut r = String::new();
    let summary = match (&text, &spec) {
        (None, _) => {
            r.push_str("The project has no motion.json yet: no animations.\n");
            "Read motion.json · no animations yet".to_string()
        }
        (Some(t), Ok(s)) => {
            let tracks: usize = s.scenes.iter().map(|s| s.tracks.len()).sum();
            r.push_str(&format!("motion.json:\n```json\n{}\n```\n", t.trim()));
            format!(
                "Read motion.json · {} scene{}, {tracks} track{}",
                s.scenes.len(),
                if s.scenes.len() == 1 { "" } else { "s" },
                if tracks == 1 { "" } else { "s" }
            )
        }
        (Some(t), Err(errors)) => {
            r.push_str(&format!(
                "motion.json has errors, so its animations aren't generated:\n- {}\n\nCurrent content:\n```json\n{}\n```\n",
                errors.join("\n- "),
                t.trim()
            ));
            "Read motion.json · has errors".to_string()
        }
    };
    let css = fs.read(CSS_FILE).ok().flatten().unwrap_or_default();
    let js = fs.read(JS_FILE).ok().flatten().unwrap_or_default();
    let custom = kiln_motion::custom_tracks(&css, &js);
    if !custom.is_empty() {
        r.push_str(&format!(
            "\nCustom code: the generated code of {} was edited by hand and is kept as it is; changing those tracks in the spec has no effect unless you pass them in `regenerate` (only if the user asks).\n",
            custom.join(", ")
        ));
    }
    if let Ok(s) = &spec {
        let p = kiln_motion::perf(s);
        if !p.warnings.is_empty() {
            r.push_str(&format!("\nPerformance:\n- {}\n", p.warnings.join("\n- ")));
        }
    }
    r.push_str("\n## Format\n\n");
    r.push_str(kiln_motion::GUIDE);
    ToolOutput {
        ok: true,
        result: r,
        summary,
        path: Some(SPEC_FILE.into()),
        ..Default::default()
    }
}

fn report(applied: Applied, spec: &MotionSpec, verb: &str) -> ToolOutput {
    let tracks: usize = spec.scenes.iter().map(|s| s.tracks.len()).sum();
    let mut r = format!(
        "{verb} motion.json ({} scene{}, {tracks} track{}).",
        spec.scenes.len(),
        if spec.scenes.len() == 1 { "" } else { "s" },
        if tracks == 1 { "" } else { "s" }
    );
    let others: Vec<&str> = applied
        .changed
        .iter()
        .map(|c| c.path.as_str())
        .filter(|p| *p != SPEC_FILE)
        .collect();
    if !others.is_empty() {
        r.push_str(&format!(" Updated {}.", others.join(", ")));
    }
    if !applied.custom.is_empty() {
        r.push_str(&format!(
            " Kept hand-edited code for {} (custom code).",
            applied.custom.join(", ")
        ));
    }
    let p = kiln_motion::perf(spec);
    if !p.warnings.is_empty() {
        r.push_str(&format!("\nPerformance:\n- {}", p.warnings.join("\n- ")));
    }
    let (added, removed) = applied
        .changed
        .iter()
        .find(|c| c.path == SPEC_FILE)
        .map(|c| (c.added, c.removed))
        .unwrap_or((0, 0));
    let wrote = !applied.changed.is_empty();
    ToolOutput {
        ok: true,
        result: r,
        summary: if wrote {
            format!(
                "Wrote motion.json · {tracks} track{}",
                if tracks == 1 { "" } else { "s" }
            )
        } else {
            "Wrote motion.json (no change)".into()
        },
        path: Some(SPEC_FILE.into()),
        added,
        removed,
        wrote: applied.changed.iter().any(|c| c.path == SPEC_FILE),
        also: applied
            .changed
            .into_iter()
            .map(|c| c.path)
            .filter(|p| p != SPEC_FILE)
            .collect(),
    }
}

fn fail(errors: &[String]) -> ToolOutput {
    ToolOutput::err(
        "motion.json: not valid",
        format!(
            "the spec isn't valid, so nothing was written. Fix these and send the whole spec again:\n- {}",
            errors.join("\n- ")
        ),
        Some(SPEC_FILE.into()),
    )
}

fn applied_or_err(fs: &dyn ProjectFs, spec: &MotionSpec, regenerate: &[String]) -> ToolOutput {
    match apply(fs, spec, regenerate) {
        Ok(a) => report(a, spec, "Saved"),
        Err(e) => ToolOutput::err(
            "Couldn't write motion.json",
            e.to_string(),
            Some(SPEC_FILE.into()),
        ),
    }
}

pub fn write(fs: &dyn ProjectFs, args: Value) -> ToolOutput {
    let regenerate: Vec<String> = args
        .get("regenerate")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    let spec = match args.get("spec") {
        // Some models send the spec as a JSON string.
        Some(Value::String(s)) => kiln_motion::parse(s),
        Some(v) => kiln_motion::from_value(v.clone()),
        None => Err(vec![
            "`spec` is missing: send {\"spec\": {\"version\": 1, \"scenes\": [...]}}".into(),
        ]),
    };
    match spec {
        Ok(spec) => applied_or_err(fs, &spec, &regenerate),
        Err(e) => fail(&e),
    }
}

/// write_file / edit_file / an artifact on motion.json: validate and apply
/// like write_motion.
pub fn write_spec_text(fs: &dyn ProjectFs, text: &str) -> ToolOutput {
    match kiln_motion::parse(text) {
        Ok(spec) => applied_or_err(fs, &spec, &[]),
        Err(e) => fail(&e),
    }
}

/// Why a write_file / edit_file on a generated file is refused, if it is.
pub fn refuse(fs: &dyn ProjectFs, path: &str) -> Option<String> {
    if path != CSS_FILE && path != JS_FILE {
        return None;
    }
    let now = fs.read(path).ok().flatten().unwrap_or_default();
    now.contains("/* kiln:begin ").then(|| {
        format!(
            "{path} is generated from motion.json. Change the animations with write_motion instead; Kiln regenerates {path}."
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::FolderFs;

    fn fs() -> (tempfile::TempDir, FolderFs) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("index.html"),
            "<!doctype html>\n<html>\n<head>\n  <link rel=\"stylesheet\" href=\"styles.css\">\n</head>\n<body><section class=\"features\"><article class=\"card\">A</article></section></body>\n</html>\n",
        )
        .unwrap();
        std::fs::create_dir(d.path().join("blog")).unwrap();
        std::fs::write(
            d.path().join("blog/post.html"),
            "<html><head></head><body></body></html>",
        )
        .unwrap();
        let f = FolderFs::new(d.path());
        (d, f)
    }

    const SPEC: &str = r#"{ "version": 1, "scenes": [ { "id": "reveal", "trigger": { "type": "scroll", "target": ".features" }, "tracks": [
      { "id": "cards", "selector": ".features", "stagger": { "children": ".card", "step": 0.08 }, "duration": 0.5,
        "keyframes": [ { "offset": 0, "opacity": 0, "y": 24 }, { "offset": 1, "opacity": 1, "y": 0 } ] } ] } ] }"#;

    #[test]
    fn write_motion_generates_and_links() {
        let (d, fs) = fs();
        let r = read(&fs);
        assert!(r.ok && r.result.contains("no motion.json yet") && r.result.contains("## Format"));
        let out = write(
            &fs,
            json!({ "spec": serde_json::from_str::<Value>(SPEC).unwrap() }),
        );
        assert!(out.ok, "{}", out.result);
        assert!(out.wrote && out.summary == "Wrote motion.json · 1 track");
        assert_eq!(
            out.also,
            vec!["motion.css", "motion.js", "blog/post.html", "index.html"]
        );
        let html = std::fs::read_to_string(d.path().join("index.html")).unwrap();
        assert!(html.contains("<link rel=\"stylesheet\" href=\"motion.css\">"));
        let post = std::fs::read_to_string(d.path().join("blog/post.html")).unwrap();
        assert!(post.contains("href=\"../motion.css\""));
        let css = std::fs::read_to_string(d.path().join("motion.css")).unwrap();
        assert!(css.contains(".features.km-in > .card { animation: km-cards 500ms"));
        // Same spec again: nothing changes.
        let again = write(&fs, json!({ "spec": SPEC }));
        assert!(
            again.ok && !again.wrote && again.also.is_empty(),
            "{again:?}"
        );
        assert!(read(&fs).summary.contains("1 scene, 1 track"));

        // Bad specs write nothing and say why.
        let bad = write(
            &fs,
            json!({ "spec": { "version": 1, "scenes": [ { "id": "x", "trigger": { "type": "load" }, "tracks": [ { "id": "t", "selector": ".a", "duration": 99, "keyframes": [] } ] } ] } }),
        );
        assert!(
            !bad.ok
                && bad.result.contains("tracks[0].duration")
                && bad.result.contains("nothing was written")
        );
        // The generated files are refused to write_file / edit_file.
        assert!(refuse(&fs, "motion.css").unwrap().contains("write_motion"));
        assert!(refuse(&fs, "styles.css").is_none());
    }
}
