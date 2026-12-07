//! The "Chromium-accurate" PDF engine: a Chrome or Edge the user has installed,
//! run headless on a single-file export of the page. Chromium is never bundled.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::ExportError;

/// Where Chrome, Edge and Chromium usually live. `KILN_CHROME` overrides.
fn candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(p) = std::env::var("KILN_CHROME")
        && !p.trim().is_empty()
    {
        v.push(PathBuf::from(p));
    }
    let home = std::env::var("HOME").map(PathBuf::from).ok();
    if cfg!(target_os = "macos") {
        for app in [
            "Google Chrome.app/Contents/MacOS/Google Chrome",
            "Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "Chromium.app/Contents/MacOS/Chromium",
            "Google Chrome Canary.app/Contents/MacOS/Google Chrome Canary",
        ] {
            v.push(Path::new("/Applications").join(app));
            if let Some(h) = &home {
                v.push(h.join("Applications").join(app));
            }
        }
    } else if cfg!(windows) {
        for base in ["ProgramFiles", "ProgramFiles(x86)", "LocalAppData"] {
            if let Ok(b) = std::env::var(base) {
                v.push(Path::new(&b).join(r"Google\Chrome\Application\chrome.exe"));
                v.push(Path::new(&b).join(r"Microsoft\Edge\Application\msedge.exe"));
            }
        }
    } else {
        for p in [
            "/usr/bin/google-chrome",
            "/usr/bin/google-chrome-stable",
            "/usr/bin/chromium",
            "/usr/bin/chromium-browser",
            "/usr/bin/microsoft-edge",
        ] {
            v.push(PathBuf::from(p));
        }
    }
    v
}

/// An installed Chrome, Edge or Chromium, if there is one.
pub fn find_browser() -> Option<PathBuf> {
    candidates().into_iter().find(|p| p.is_file())
}

/// A display name for a browser path ("Google Chrome").
pub fn browser_name(path: &Path) -> String {
    let s = path.to_string_lossy().to_lowercase();
    if s.contains("edge") {
        "Microsoft Edge".into()
    } else if s.contains("chromium") {
        "Chromium".into()
    } else {
        "Google Chrome".into()
    }
}

/// Print `html` (a file) to `out` as PDF with the browser at `browser`.
pub fn print_pdf(
    browser: &Path,
    html: &Path,
    out: &Path,
    timeout: Duration,
) -> Result<(), ExportError> {
    let profile = tempfile::tempdir()?;
    let url = format!("file://{}", html.to_string_lossy().replace(' ', "%20"));
    let tmp_out = profile.path().join("out.pdf");
    let mut child = Command::new(browser)
        .args([
            "--headless=new",
            "--disable-gpu",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-extensions",
            "--disable-background-networking",
            "--force-prefers-reduced-motion",
            "--run-all-compositor-stages-before-draw",
            "--virtual-time-budget=5000",
            "--no-pdf-header-footer",
            "--hide-scrollbars",
        ])
        .arg(format!("--user-data-dir={}", profile.path().display()))
        .arg(format!("--print-to-pdf={}", tmp_out.display()))
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(ExportError::Engine(
                "the browser didn't finish in time".into(),
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let bytes = std::fs::read(&tmp_out).unwrap_or_default();
    if !bytes.starts_with(b"%PDF") {
        return Err(ExportError::Engine(format!(
            "the browser didn't write a PDF (exit {})",
            status.code().unwrap_or(-1)
        )));
    }
    crate::write_atomic(out, &bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(
            browser_name(Path::new("/Applications/Microsoft Edge.app/x")),
            "Microsoft Edge"
        );
        assert_eq!(
            browser_name(Path::new("/Applications/Google Chrome.app/x")),
            "Google Chrome"
        );
    }

    /// Runs where a Chromium is available (`KILN_CHROME`, e.g. Playwright's).
    #[test]
    fn prints_a_deck_one_page_per_slide() {
        let Some(browser) = std::env::var("KILN_CHROME")
            .ok()
            .map(PathBuf::from)
            .filter(|p| p.is_file())
        else {
            eprintln!("skipped: set KILN_CHROME to a Chromium binary");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let html = crate::print::add_style(
            "<html><head><style>.slide{aspect-ratio:16/9;background:#123;color:#fff;margin:20px}</style></head><body><main class=\"deck\"><section class=\"slide\"><h1>One</h1></section><section class=\"slide\"><h1>Two</h1></section><section class=\"slide\"><h1>Three</h1></section></main></body></html>",
            &crate::print::print_css(crate::print::PrintLayout::Slides {
                w: 1280.0,
                h: 720.0,
            }),
        );
        let src = dir.path().join("deck.html");
        std::fs::write(&src, html).unwrap();
        let out = dir.path().join("deck.pdf");
        print_pdf(&browser, &src, &out, Duration::from_secs(60)).unwrap();
        let pdf = std::fs::read(&out).unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Count 3"), "expected three pages");
    }
}
