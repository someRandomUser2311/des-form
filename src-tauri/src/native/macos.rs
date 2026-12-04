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
