//! PDF and PNG export (requirements EX-3, EX-4).
//!
//! The built-in engine loads the page in a hidden window of its own (served by
//! the preview scheme in timeline mode, so motion code is left out and the page
//! shows its final state), measures it with a script, and asks WebKit for a PDF
//! of each region: the whole page, each slide, each paper page or one element.
//! PNGs are those PDFs rasterised. The Chromium engine prints a single-file
//! export of the page with a Chrome or Edge the user has installed.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use kiln_export::print::{Paper, PrintLayout, add_style, page_ranges, print_css};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::native::{self, SnapRect};

/// What a PDF holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum PdfLayout {
    /// One page per `.slide` (decks).
    Slides,
    /// The whole page as one tall page.
    Page,
    A4,
    Letter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum PdfEngine {
    /// The system webview (WebKit on macOS).
    Builtin,
    /// An installed Chrome or Edge, headless.
    Chromium,
}

/// What a PNG shows.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, Type)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum PngTarget {
    /// The whole page.
    Page,
    /// The first screen (the viewport height).
    Viewport,
    /// One element, by its preview id.
    Element { id: String },
    /// One slide of a deck, from 0.
    Slide { index: u32 },
}

/// Where the page is and how wide to lay it out.
pub struct Source {
    pub project_id: String,
    pub root: PathBuf,
    pub entry: String,
    /// CSS pixels.
    pub width: u32,
    /// Viewport height, CSS pixels.
    pub height: u32,
}

/// What the measuring script reports, in document CSS pixels.
#[derive(Debug, Deserialize)]
struct Measure {
    width: f64,
    height: f64,
    slides: Vec<Rect>,
    target: Option<Rect>,
    breaks: Vec<f64>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl From<Rect> for SnapRect {
    fn from(r: Rect) -> Self {
        SnapRect {
            x: r.x,
            y: r.y,
            w: r.w,
            h: r.h,
        }
    }
}

/// Waits for fonts and images, settles animations, then measures the page.
const MEASURE_JS: &str = r#"
const opts = __OPTS__;
try { if (document.fonts) await document.fonts.ready; } catch {}
await Promise.all([...document.images].map((i) => i.complete ? null : new Promise((r) => {
  i.addEventListener('load', r, { once: true });
  i.addEventListener('error', r, { once: true });
  setTimeout(r, 4000);
})));
for (const a of (document.getAnimations ? document.getAnimations() : [])) { try { a.finish(); } catch {} }
// Timers, not requestAnimationFrame: a hidden window never paints frames.
await new Promise((r) => setTimeout(r, 200));
const de = document.documentElement;
const rect = (el) => { const b = el.getBoundingClientRect(); return { x: b.left + scrollX, y: b.top + scrollY, w: b.width, h: b.height }; };
const height = Math.max(de.scrollHeight, document.body ? document.body.scrollHeight : 0, innerHeight);
const slides = [...document.querySelectorAll('.slide')].slice(0, 300).map(rect).filter((r) => r.w > 1 && r.h > 1);
let target = null;
if (opts.element) {
  const el = document.querySelector('[data-od-id="' + CSS.escape(opts.element) + '"]');
  if (el) target = rect(el);
}
const breaks = [];
if (opts.breaks && document.body) {
  const seen = new Set();
  let n = 0;
  for (const el of document.body.querySelectorAll('*')) {
    if (++n > 20000) break;
    const cs = getComputedStyle(el);
    if (cs.display === 'inline' || cs.display === 'contents' || cs.position === 'fixed') continue;
    const b = el.getBoundingClientRect();
    if (b.height > 0) seen.add(Math.round(b.bottom + scrollY));
  }
  breaks.push(...seen);
  breaks.sort((a, b) => a - b);
}
return JSON.stringify({ width: innerWidth, height, slides, target, breaks });
"#;

static NEXT: AtomicU32 = AtomicU32::new(1);

/// A hidden window showing the page, closed when dropped.
struct Capture {
    window: tauri::WebviewWindow,
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.window.destroy();
    }
}

impl Capture {
    async fn open(app: &AppHandle, src: &Source) -> Result<Self, String> {
        app.state::<crate::preview::PreviewState>()
            .register(src.project_id.clone(), src.root.clone());
        let entry: String = src
            .entry
            .split('/')
            .map(|seg| {
                percent_encoding::utf8_percent_encode(seg, percent_encoding::NON_ALPHANUMERIC)
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join("/");
        let url = format!(
            "{}/p/{}/{}/{}",
            crate::preview::origin(),
            src.project_id,
            "~t",
            entry
        );
        let url = url.parse().map_err(|e| format!("bad preview URL: {e}"))?;
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let tx = std::sync::Mutex::new(Some(tx));
        let label = format!("kiln-export-{}", NEXT.fetch_add(1, Ordering::Relaxed));
        let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::CustomProtocol(url))
            .title("Kiln export")
            .inner_size(f64::from(src.width.clamp(240, 4000)), f64::from(src.height.clamp(240, 4000)))
            .visible(false)
            .focused(false)
            .resizable(false)
            .skip_taskbar(true)
            .on_page_load(move |_, payload| {
                tracing::debug!(target: "kiln::export", url = %payload.url(), event = ?payload.event(), "export page load");
                if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished)
                    && let Some(tx) = tx.lock().ok().and_then(|mut t| t.take())
                {
                    let _ = tx.send(());
                }
            })
            .build()
            .map_err(|e| e.to_string())?;
        let cap = Capture { window };
        match tokio::time::timeout(Duration::from_secs(20), rx).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => return Err("the export window closed before the page loaded".into()),
            Err(_) => return Err("the page didn't finish loading in 20 seconds".into()),
        }
        Ok(cap)
    }

    async fn measure(&self, element: Option<&str>, breaks: bool) -> Result<Measure, String> {
        let opts = serde_json::json!({ "element": element, "breaks": breaks });
        let js = MEASURE_JS.replace("__OPTS__", &opts.to_string());
        let out = native::eval_async(self.window.as_ref(), js).await?;
        serde_json::from_str(&out).map_err(|e| format!("couldn't measure the page: {e}"))
    }

    async fn pdf(&self, rect: Option<Rect>) -> Result<Vec<u8>, String> {
        native::create_pdf(self.window.as_ref(), rect.map(Into::into)).await
    }
}

/// A finished export.
pub struct Written {
    pub bytes: u64,
    pub pages: u32,
    pub warnings: Vec<String>,
}

fn write(out: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = out.with_extension("kiln-part");
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, out).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

/// PDF with the built-in engine.
pub async fn pdf_builtin(
    app: &AppHandle,
    src: &Source,
    layout: PdfLayout,
    out: &Path,
) -> Result<Written, String> {
    let cap = Capture::open(app, src).await?;
    let paper = match layout {
        PdfLayout::A4 => Some(Paper::A4),
        PdfLayout::Letter => Some(Paper::Letter),
        _ => None,
    };
    let m = cap.measure(None, paper.is_some()).await?;
    let mut warnings = Vec::new();
    let rects: Vec<Option<Rect>> = match layout {
        PdfLayout::Slides if !m.slides.is_empty() => m.slides.iter().copied().map(Some).collect(),
        PdfLayout::Slides => {
            warnings
                .push("No slides found (`section.slide`), so the whole page was exported.".into());
            vec![Some(Rect {
                x: 0.0,
                y: 0.0,
                w: m.width,
                h: m.height,
            })]
        }
        PdfLayout::Page => vec![Some(Rect {
            x: 0.0,
            y: 0.0,
            w: m.width,
            h: m.height,
        })],
        PdfLayout::A4 | PdfLayout::Letter => {
            let ratio = paper.map(Paper::ratio).unwrap_or(1.414);
            page_ranges(m.height, m.width * ratio, &m.breaks)
                .into_iter()
                .map(|(a, b)| {
                    Some(Rect {
                        x: 0.0,
                        y: a,
                        w: m.width,
                        h: b - a,
                    })
                })
                .collect()
        }
    };
    let mut parts = Vec::with_capacity(rects.len());
    for r in &rects {
        parts.push(cap.pdf(*r).await?);
    }
    drop(cap);
    let pdf = native::merge_pdfs(&parts, paper.map(Paper::ratio))?;
    write(out, &pdf)?;
    Ok(Written {
        bytes: pdf.len() as u64,
        pages: parts.len() as u32,
        warnings,
    })
}

/// PDF with an installed Chrome or Edge.
pub fn pdf_chromium(src: &Source, layout: PdfLayout, out: &Path) -> Result<Written, String> {
    let browser = kiln_export::chromium::find_browser()
        .ok_or("Chrome or Edge isn't installed, so the Chromium engine isn't available.")?;
    let inlined = kiln_export::inline_html(&src.root, &src.entry).map_err(|e| e.to_string())?;
    let print = match layout {
        PdfLayout::Slides => PrintLayout::Slides {
            w: f64::from(src.width),
            h: (f64::from(src.width) * 9.0 / 16.0).round(),
        },
        PdfLayout::Letter => PrintLayout::Paper(Paper::Letter),
        // Chromium can't print one tall page; A4 is the closest.
        PdfLayout::A4 | PdfLayout::Page => PrintLayout::Paper(Paper::A4),
    };
    let mut warnings = inlined.warnings.clone();
    if layout == PdfLayout::Page {
        warnings.push("Chromium prints paper pages, so the page was split into A4 pages.".into());
    }
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let html = dir.path().join("page.html");
    std::fs::write(&html, add_style(&inlined.html, &print_css(print)))
        .map_err(|e| e.to_string())?;
    kiln_export::chromium::print_pdf(&browser, &html, out, Duration::from_secs(90))
        .map_err(|e| e.to_string())?;
    let bytes = std::fs::metadata(out).map(|m| m.len()).unwrap_or(0);
    let pages = std::fs::read(out)
        .ok()
        .and_then(|b| count_pages(&b))
        .unwrap_or(0);
    Ok(Written {
        bytes,
        pages,
        warnings,
    })
}

/// Page count from a PDF's page tree (`/Count n` of the largest tree).
fn count_pages(pdf: &[u8]) -> Option<u32> {
    let text = String::from_utf8_lossy(pdf);
    text.match_indices("/Count ")
        .filter_map(|(i, _)| {
            text[i + 7..]
                .split(|c: char| !c.is_ascii_digit())
                .next()
                .and_then(|n| n.parse::<u32>().ok())
        })
        .max()
}

/// PNG with the built-in engine.
pub async fn png(
    app: &AppHandle,
    src: &Source,
    target: &PngTarget,
    scale: f64,
    out: &Path,
) -> Result<Written, String> {
    let cap = Capture::open(app, src).await?;
    let element = match target {
        PngTarget::Element { id } => Some(id.as_str()),
        _ => None,
    };
    let m = cap.measure(element, false).await?;
    let rect = match target {
        PngTarget::Page => Rect {
            x: 0.0,
            y: 0.0,
            w: m.width,
            h: m.height,
        },
        PngTarget::Viewport => Rect {
            x: 0.0,
            y: 0.0,
            w: m.width,
            h: m.height.min(f64::from(src.height)),
        },
        PngTarget::Element { .. } => m
            .target
            .filter(|r| r.w >= 1.0 && r.h >= 1.0)
            .ok_or("The selected element isn't on the page (or has no size).")?,
        PngTarget::Slide { index } => *m
            .slides
            .get(*index as usize)
            .ok_or("That slide isn't in the deck.")?,
    };
    let pdf = cap.pdf(Some(rect)).await?;
    drop(cap);
    // Very tall pages: keep the image under ~16k pixels high.
    let scale = scale
        .clamp(0.5, 3.0)
        .min(16_000.0 / rect.h.max(1.0))
        .max(0.25);
    let png = native::rasterize(&pdf, scale)?;
    write(out, &png)?;
    Ok(Written {
        bytes: png.len() as u64,
        pages: 1,
        warnings: vec![],
    })
}

/// Debug builds: `KILN_DEV_EXPORT=<folder>|<out dir>` exports the folder's
/// index.html every way at startup and logs what was written (the native
/// engine can't run outside the app). `KILN_DEV_EXPORT_QUIT=1` quits after.
#[cfg(debug_assertions)]
pub async fn selftest(app: AppHandle, folder: PathBuf, out: PathBuf) {
    let src = Source {
        project_id: "devexport".into(),
        root: folder,
        entry: "index.html".into(),
        width: 1280,
        height: 800,
    };
    let log = |name: &str, r: Result<Written, String>| match r {
        Ok(w) => {
            tracing::info!(target: "kiln::export", name, bytes = w.bytes, pages = w.pages, warnings = ?w.warnings, "export selftest ok")
        }
        Err(e) => {
            tracing::warn!(target: "kiln::export", name, error = %e, "export selftest failed")
        }
    };
    for (name, layout) in [
        ("page.pdf", PdfLayout::Page),
        ("a4.pdf", PdfLayout::A4),
        ("slides.pdf", PdfLayout::Slides),
    ] {
        log(name, pdf_builtin(&app, &src, layout, &out.join(name)).await);
    }
    log(
        "viewport.png",
        png(
            &app,
            &src,
            &PngTarget::Viewport,
            1.0,
            &out.join("viewport.png"),
        )
        .await,
    );
    log(
        "page.png",
        png(&app, &src, &PngTarget::Page, 1.0, &out.join("page.png")).await,
    );
    log(
        "slide2.png",
        png(
            &app,
            &src,
            &PngTarget::Slide { index: 1 },
            2.0,
            &out.join("slide2.png"),
        )
        .await,
    );
    // The first heading, by the id the preview gave it.
    let id = match Capture::open(&app, &src).await {
        Ok(cap) => native::eval_async(
            cap.window.as_ref(),
            "const el = document.querySelector('h1,h2'); return el ? el.getAttribute('data-od-id') || '' : '';".into(),
        )
        .await
        .unwrap_or_default(),
        Err(e) => e,
    };
    log(
        "element.png",
        png(
            &app,
            &src,
            &PngTarget::Element { id },
            2.0,
            &out.join("element.png"),
        )
        .await,
    );
    if kiln_export::chromium::find_browser().is_some() {
        let s2 = Source {
            project_id: src.project_id.clone(),
            root: src.root.clone(),
            entry: src.entry.clone(),
            width: 1280,
            height: 800,
        };
        let o = out.join("chromium-slides.pdf");
        log(
            "chromium-slides.pdf",
            tauri::async_runtime::spawn_blocking(move || pdf_chromium(&s2, PdfLayout::Slides, &o))
                .await
                .unwrap_or_else(|e| Err(e.to_string())),
        );
    }
    tracing::info!(target: "kiln::export", "export selftest done");
    if std::env::var("KILN_DEV_EXPORT_QUIT").is_ok_and(|v| v == "1") {
        app.exit(0);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn counts_pages() {
        assert_eq!(
            super::count_pages(b"<< /Type /Pages /Count 3 /Kids [...] >> /Count 1"),
            Some(3)
        );
        assert_eq!(super::count_pages(b"nothing"), None);
    }
}
