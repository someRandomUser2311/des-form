//! Kiln desktop app: thin Tauri glue over the `kiln-*` crates.

mod commands;
mod export;
mod native;
mod preview;
mod projects_rt;
mod state;

use tauri_specta::{Builder, collect_commands, collect_events};
use tracing_subscriber::EnvFilter;

/// Where the generated TypeScript bindings live (relative to `src-tauri/`).
const BINDINGS_PATH: &str = "../src/lib/ipc/bindings.ts";

fn specta_builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .commands(collect_commands![
            commands::app::app_info,
            commands::preview::debug_open_folder,
            commands::preview::preview_origin,
            commands::preview::preview_element_map,
            commands::preview::preview_element_html,
            commands::preview::preview_edit_text,
            commands::preview::preview_style_targets,
            commands::preview::preview_edit_element,
            commands::comments::comments_list,
            commands::preview::preview_snapshot,
            commands::comments::comment_add,
            commands::comments::comment_update,
            commands::comments::comment_delete,
            commands::preview::preview_asset_mode,
            commands::preview::set_preview_asset_mode,
            commands::dev::dev_startup,
            commands::dev::dev_log,
            commands::providers::list_providers,
            commands::providers::save_provider,
            commands::providers::delete_provider,
            commands::providers::test_provider,
            commands::providers::refresh_models,
            commands::providers::list_models,
            commands::providers::add_model,
            commands::providers::update_model,
            commands::providers::delete_model,
            commands::agent::agent_send,
            commands::agent::agent_cancel,
            commands::agent::chat_transcript,
            commands::agent::undo_run,
            commands::agent::continue_prompt,
            commands::roles::role_settings,
            commands::roles::set_role_model,
            commands::roles::set_routing,
            commands::roles::reset_roles,
            commands::roles::project_roles,
            commands::roles::set_project_plan_apply,
            commands::roles::set_chat_pin,
            commands::roles::route_message,
            commands::context::chat_context,
            commands::context::compact_chat,
            commands::context::undo_compaction,
            commands::context::chat_usage,
            commands::context::agent_settings,
            commands::context::set_agent_settings,
            commands::chat::chat_send,
            commands::chat::chat_cancel,
            commands::usage::usage_recent,
            commands::settings::app_settings,
            commands::settings::set_default_model,
            commands::settings::set_secrets_dir,
            commands::settings::set_onboarded,
            commands::projects::list_projects,
            commands::projects::get_project,
            commands::projects::create_project,
            commands::projects::import_project,
            commands::projects::rename_project,
            commands::projects::duplicate_project,
            commands::projects::trash_project,
            commands::projects::reveal_project,
            commands::projects::reveal_path,
            commands::projects::open_project,
            commands::projects::close_project,
            commands::projects::project_files,
            commands::projects::read_project_file,
            commands::projects::write_project_file,
            commands::history::history_list,
            commands::history::history_brief,
            commands::history::history_diff,
            commands::history::history_marks,
            commands::history::history_checkpoint,
            commands::history::history_restore,
            commands::history::history_export,
            commands::library::library_list,
            commands::library::library_skill,
            commands::library::library_template,
            commands::library::library_craft_text,
            commands::library::library_set_craft,
            commands::library::library_check_skill,
            commands::library::library_import_skill,
            commands::library::library_write_skill,
            commands::library::library_delete_skill,
            commands::library::library_reveal,
            commands::library::project_set_skill,
            commands::library::ds_detail,
            commands::library::ds_check,
            commands::library::ds_import,
            commands::library::ds_delete,
            commands::library::ds_draft,
            commands::library::ds_save,
            commands::motion::motion_state,
            commands::motion::motion_write,
            commands::projects::project_history,
            commands::projects::undo_project,
            commands::projects::redo_project,
            commands::projects::list_design_systems,
            commands::projects::set_default_design_system,
            commands::projects::export_project_html,
            commands::projects::export_project_zip,
            commands::export::export_engines,
            commands::usage::usage_entries,
            commands::usage::usage_export_csv,
            commands::usage::usage_clear,
            commands::usage::usage_settings,
            commands::usage::usage_set_settings,
            commands::usage::usage_budget_status,
            commands::storage::storage_report,
            commands::storage::storage_clean,
            commands::storage::storage_reveal,
            commands::export::export_project_pdf,
            commands::export::export_project_png,
        ])
        .events(collect_events![
            projects_rt::ProjectChanged,
            projects_rt::ProjectHistoryChanged,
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
        .plugin(tauri_plugin_opener::init())
        .manage(preview::PreviewState::default())
        .register_asynchronous_uri_scheme_protocol(preview::SCHEME, |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                use tauri::Manager;
                let state = app.state::<preview::PreviewState>();
                let lookup = |id: &str| {
                    let p = app
                        .try_state::<state::AppState>()?
                        .store()
                        .find_project(id)
                        .ok()??;
                    p.trashed_at
                        .is_none()
                        .then(|| std::path::PathBuf::from(p.root))
                };
                let revision_file = |id: &str, rev: &str, rel: &str| {
                    let st = app.try_state::<state::AppState>()?;
                    st.workspace.revision_file(st.db(), id, rev, rel).ok()
                };
                responder.respond(preview::handle(&state, &request, lookup, revision_file));
            });
        })
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            builder.mount_events(app);
            use tauri::Manager;
            let state = state::AppState::open(app.handle())?;
            if let Ok(Some(mode)) = state
                .store()
                .setting(commands::settings::PREVIEW_ASSET_MODE)
            {
                app.state::<preview::PreviewState>().set_asset_mode(mode);
            }
            match state.store().close_interrupted_runs() {
                Ok(0) => {}
                Ok(n) => tracing::info!(runs = n, "closed agent runs interrupted by the last quit"),
                Err(e) => tracing::warn!(error = %e, "couldn't close interrupted runs"),
            }
            match commands::usage::apply_retention(&state.store()) {
                0 => {}
                n => tracing::info!(rows = n, "pruned usage rows past retention"),
            }
            app.manage(state);
            app.manage(projects_rt::ProjectsRuntime::new(app.handle().clone()));
            tracing::info!(version = %app.package_info().version, "Kiln started");
            #[cfg(debug_assertions)]
            if let Ok(spec) = std::env::var("KILN_DEV_EXPORT")
                && let Some((folder, out)) = spec.split_once('|')
            {
                // Headless: no UI needed, so keep the main window out of the way.
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
                let app = app.handle().clone();
                let (folder, out) = (folder.into(), out.into());
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                    export::selftest(app, folder, out).await;
                });
            }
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
