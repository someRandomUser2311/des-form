//! WKWebView snapshots. The only unsafe code in the app: calls into WebKit
//! and AppKit through objc2, each with its reason.
#![allow(unsafe_code)]

use std::sync::Mutex;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage};
use objc2_foundation::{NSDictionary, NSError, NSNumber, NSPoint, NSRect, NSSize};
use objc2_web_kit::{WKSnapshotConfiguration, WKWebView};
use tokio::sync::oneshot;

use super::SnapRect;

/// Widest snapshot taken, in pixels.
const MAX_WIDTH: f64 = 1600.0;

fn png(image: &NSImage) -> Option<Vec<u8>> {
    let tiff = image.TIFFRepresentation()?;
    let rep = NSBitmapImageRep::imageRepWithData(&tiff)?;
    // SAFETY: an empty properties dictionary is valid for PNG.
    let data = unsafe {
        rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }?;
    Some(data.to_vec())
}

pub async fn snapshot(webview: &tauri::Webview, rect: SnapRect) -> Result<Vec<u8>, String> {
    if !(rect.w >= 1.0 && rect.h >= 1.0 && rect.x.is_finite() && rect.y.is_finite()) {
        return Err("nothing to capture".into());
    }
    let (tx, rx) = oneshot::channel::<Result<Vec<u8>, String>>();
    let tx = std::sync::Arc::new(Mutex::new(Some(tx)));
    let fail = tx.clone();
    webview
        .with_webview(move |pv| {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            // SAFETY: on macOS the platform webview is a WKWebView, alive for this call.
            let wk: &WKWebView = unsafe { &*pv.inner().cast::<WKWebView>() };
            // SAFETY: plain property setters on a fresh configuration object.
            let config = unsafe {
                let c = WKSnapshotConfiguration::new(mtm);
                c.setRect(NSRect::new(
                    NSPoint::new(rect.x, rect.y),
                    NSSize::new(rect.w, rect.h),
                ));
                if rect.w > MAX_WIDTH / 2.0 {
                    c.setSnapshotWidth(Some(&NSNumber::new_f64(MAX_WIDTH / 2.0)));
                }
                c.setAfterScreenUpdates(false);
                c
            };
            let handler = RcBlock::new(move |image: *mut NSImage, error: *mut NSError| {
                let out = if image.is_null() {
                    // SAFETY: a non-null error from WebKit is a valid NSError.
                    let msg = unsafe { error.as_ref() }
                        .map(|e| e.localizedDescription().to_string())
                        .unwrap_or_else(|| "snapshot failed".into());
                    Err(msg)
                } else {
                    // SAFETY: a non-null image from WebKit is a valid NSImage for this call.
                    png(unsafe { &*image }).ok_or_else(|| "couldn't encode the snapshot".into())
                };
                if let Some(tx) = tx.lock().ok().and_then(|mut t| t.take()) {
                    let _ = tx.send(out);
                }
            });
            // SAFETY: called on the main thread with a valid configuration and block.
            unsafe { wk.takeSnapshotWithConfiguration_completionHandler(Some(&config), &handler) };
        })
        .map_err(|e| {
            drop(fail);
            e.to_string()
        })?;
    match tokio::time::timeout(std::time::Duration::from_secs(5), rx).await {
        Ok(Ok(r)) => r,
        _ => Err("the snapshot didn't arrive".into()),
    }
}

// ---- Export: scripts, PDFs and rasterising -----------------------------------

type Reply<T> = std::sync::Arc<Mutex<Option<oneshot::Sender<Result<T, String>>>>>;

fn reply<T>(r: &Reply<T>, v: Result<T, String>) {
    if let Some(tx) = r.lock().ok().and_then(|mut t| t.take()) {
        let _ = tx.send(v);
    }
}

/// Run `f` with the WKWebView on the main thread and wait for its reply.
async fn with_wk<T: Send + 'static>(
    webview: &tauri::Webview,
    timeout: std::time::Duration,
    f: impl FnOnce(&WKWebView, MainThreadMarker, Reply<T>) + Send + 'static,
) -> Result<T, String> {
    let (tx, rx) = oneshot::channel::<Result<T, String>>();
    let tx: Reply<T> = std::sync::Arc::new(Mutex::new(Some(tx)));
    webview
        .with_webview(move |pv| {
            let Some(mtm) = MainThreadMarker::new() else {
                reply(&tx, Err("not on the main thread".into()));
                return;
            };
            // SAFETY: on macOS the platform webview is a WKWebView, alive for this call.
            let wk: &WKWebView = unsafe { &*pv.inner().cast::<WKWebView>() };
            f(wk, mtm, tx);
        })
        .map_err(|e| e.to_string())?;
    match tokio::time::timeout(timeout, rx).await {
        Ok(Ok(r)) => r,
        Ok(Err(_)) => Err("the webview dropped the request".into()),
        Err(_) => Err("the webview didn't answer in time".into()),
    }
}

fn ns_error(error: *mut NSError, fallback: &str) -> String {
    // SAFETY: a non-null error from WebKit is a valid NSError.
    unsafe { error.as_ref() }
        .map(|e| e.localizedDescription().to_string())
        .unwrap_or_else(|| fallback.into())
}

/// Run an async function body in the page (its own content world) and return
/// the string it resolves to.
pub async fn eval_async(webview: &tauri::Webview, body: String) -> Result<String, String> {
    use objc2::runtime::AnyObject;
    use objc2_foundation::NSString;
    use objc2_web_kit::WKContentWorld;
    with_wk(
        webview,
        std::time::Duration::from_secs(20),
        move |wk, mtm, tx| {
            let handler = RcBlock::new(move |value: *mut AnyObject, error: *mut NSError| {
                // SAFETY: a non-null result is a valid object for this call.
                let out = match unsafe { value.as_ref() } {
                    Some(v) => v
                        .downcast_ref::<NSString>()
                        .map(|s| s.to_string())
                        .ok_or_else(|| "the script didn't return a string".to_string()),
                    None if error.is_null() => Ok(String::new()),
                    None => Err(ns_error(error, "the script failed")),
                };
                reply(&tx, out);
            });
            // SAFETY: main thread; the body, world and block are valid for the call.
            unsafe {
                let world = WKContentWorld::defaultClientWorld(mtm);
                wk.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                    &NSString::from_str(&body),
                    None,
                    None,
                    &world,
                    Some(&handler),
                );
            }
        },
    )
    .await
}

/// A PDF of part of the page (None: the whole page), drawn by WebKit.
pub async fn create_pdf(
    webview: &tauri::Webview,
    rect: Option<SnapRect>,
) -> Result<Vec<u8>, String> {
    use objc2::MainThreadOnly as _;
    use objc2_foundation::NSData;
    use objc2_web_kit::WKPDFConfiguration;
    with_wk(
        webview,
        std::time::Duration::from_secs(30),
        move |wk, mtm, tx| {
            // SAFETY: a fresh configuration object; plain property setters.
            let config = unsafe {
                let c = WKPDFConfiguration::init(WKPDFConfiguration::alloc(mtm));
                if let Some(r) = rect {
                    c.setRect(NSRect::new(NSPoint::new(r.x, r.y), NSSize::new(r.w, r.h)));
                }
                c
            };
            let handler = RcBlock::new(move |data: *mut NSData, error: *mut NSError| {
                // SAFETY: non-null data from WebKit is valid for this call.
                let out = match unsafe { data.as_ref() } {
                    Some(d) => Ok(d.to_vec()),
                    None => Err(ns_error(error, "the PDF wasn't created")),
                };
                reply(&tx, out);
            });
            // SAFETY: main thread; valid configuration and block.
            unsafe { wk.createPDFWithConfiguration_completionHandler(Some(&config), &handler) };
        },
    )
    .await
}

fn pdf_doc(bytes: &[u8]) -> Result<objc2::rc::Retained<objc2_pdf_kit::PDFDocument>, String> {
    use objc2::AllocAnyThread as _;
    use objc2_foundation::NSData;
    use objc2_pdf_kit::PDFDocument;
    let data = NSData::with_bytes(bytes);
    // SAFETY: initWithData returns None for data that isn't a PDF.
    unsafe { PDFDocument::initWithData(PDFDocument::alloc(), &data) }
        .ok_or_else(|| "not a PDF".into())
}

/// One PDF with every page of `parts`, in order. With `ratio` (height ÷ width),
/// shorter pages get blank space below so every page has that shape.
pub fn merge_pdfs(parts: &[Vec<u8>], ratio: Option<f64>) -> Result<Vec<u8>, String> {
    use objc2_pdf_kit::{PDFDisplayBox, PDFDocument};
    let docs = parts
        .iter()
        .map(|p| pdf_doc(p))
        .collect::<Result<Vec<_>, _>>()?;
    // SAFETY: PDFKit documents and pages are used on one thread, kept alive
    // until the output is written.
    unsafe {
        let out = PDFDocument::new();
        for d in &docs {
            for i in 0..d.pageCount() {
                if let Some(page) = d.pageAtIndex(i) {
                    if let Some(r) = ratio {
                        let b = page.boundsForBox(PDFDisplayBox::MediaBox);
                        let tall = b.size.width * r;
                        if tall > b.size.height + 0.5 {
                            let padded = NSRect::new(
                                NSPoint::new(b.origin.x, b.origin.y + b.size.height - tall),
                                NSSize::new(b.size.width, tall),
                            );
                            page.setBounds_forBox(padded, PDFDisplayBox::MediaBox);
                            page.setBounds_forBox(padded, PDFDisplayBox::CropBox);
                        }
                    }
                    out.insertPage_atIndex(&page, out.pageCount());
                }
            }
        }
        out.dataRepresentation()
            .map(|d| d.to_vec())
            .ok_or_else(|| "couldn't write the PDF".into())
    }
}

/// PNG of a PDF's first page at `scale` pixels per point.
pub fn rasterize(pdf: &[u8], scale: f64) -> Result<Vec<u8>, String> {
    use objc2_pdf_kit::PDFDisplayBox;
    let doc = pdf_doc(pdf)?;
    // SAFETY: as above.
    unsafe {
        let page = doc.pageAtIndex(0).ok_or("the PDF is empty")?;
        let b = page.boundsForBox(PDFDisplayBox::MediaBox);
        let size = NSSize::new(
            (b.size.width * scale).round(),
            (b.size.height * scale).round(),
        );
        let image = page.thumbnailOfSize_forBox(size, PDFDisplayBox::MediaBox);
        png(&image).ok_or_else(|| "couldn't encode the PNG".into())
    }
}
