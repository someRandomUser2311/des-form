//! Kiln desktop app: thin Tauri glue over the `kiln-*` crates.

mod commands;
mod preview;

use tauri_specta::{Builder, collect_commands};
use tracing_subscriber::EnvFilter;

/// Where the generated TypeScript bindings live (relative to `src-tauri/`).
const BINDINGS_PATH: &str = "../src/lib/ipc/bindings.ts";

fn specta_builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new().commands(collect_commands![
        commands::app::app_info,
        commands::preview::debug_open_folder,
        commands::preview::preview_origin,
        commands::preview::preview_element_map,
        commands::preview::preview_edit_text,
        commands::preview::preview_asset_mode,
        commands::preview::set_preview_asset_mode,
        commands::dev::dev_startup,
        commands::dev::dev_log,
    ])
}

fn export_bindings(builder: &Builder<tauri::Wry>) {
    builder
        .export(
            specta_typescript::Typescript::default().header("/* eslint-disable */"),
            BINDINGS_PATH,
        )
        .expect("failed to export TypeScript bindings");
}

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,kiln=debug")),
        )
        .init();

    let builder = specta_builder();
    #[cfg(debug_assertions)]
    export_bindings(&builder);

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(preview::PreviewState::default())
        .register_asynchronous_uri_scheme_protocol(preview::SCHEME, |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                use tauri::Manager;
                let state = app.state::<preview::PreviewState>();
                responder.respond(preview::handle(&state, &request));
            });
        })
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            builder.mount_events(app);
            tracing::info!(version = %app.package_info().version, "Kiln started");
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Kiln");
}

#[cfg(test)]
mod tests {
    /// `cargo test` keeps `src/lib/ipc/bindings.ts` in sync with the Rust commands.
    #[test]
    fn export_typescript_bindings() {
        super::export_bindings(&super::specta_builder());
    }
}
