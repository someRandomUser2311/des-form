//! Kiln desktop app: thin Tauri glue over the `kiln-*` crates.

mod commands;

use tauri_specta::{Builder, collect_commands};
use tracing_subscriber::EnvFilter;

/// Where the generated TypeScript bindings live (relative to `src-tauri/`).
const BINDINGS_PATH: &str = "../src/lib/ipc/bindings.ts";

fn specta_builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new().commands(collect_commands![commands::app::app_info])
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
