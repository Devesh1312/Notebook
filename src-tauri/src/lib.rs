//! Composition root for the Notebook desktop app.
//!
//! This is the ONLY crate that names concrete adapter types. Everything else
//! depends on traits (ports). Tauri commands are thin controllers: parse
//! input → call one service through a storage actor → map errors.

mod actor;
mod bootstrap;
mod commands;
mod dto;
mod error;
mod journal;
mod notebooks;
mod protocol;
mod state;
mod theme;

use notebook_platform::{folders_from_env, logging, AppPaths};
use tauri::{Manager, WindowEvent};
use tauri_plugin_window_state::StateFlags;
use tracing::{error, info};

pub use error::ApiError;
pub use state::AppState;

pub fn run() {
    // NOTEBOOK_DATA_DIR relocates all data (end-to-end tests) and isolates this instance.
    let (folders, isolated) = folders_from_env();
    let paths = AppPaths::resolve(folders.as_ref());
    if let Err(e) = paths.ensure_dirs() {
        eprintln!("notebook: could not create app directories: {e}");
    }
    let _log_guard = logging::init(&paths.logs, cfg!(debug_assertions));
    info!(version = env!("CARGO_PKG_VERSION"), dev = cfg!(debug_assertions), notebooks = %paths.notebooks.display(), isolated, "Notebook starting");

    let mut builder = tauri::Builder::default();
    if !isolated {
        builder = builder
            // Must be first: a second launch hands its arguments to this instance and exits.
            .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
                info!(count = args.len(), "second instance forwarded its arguments");
                let paths = notebooks::note_args(&args);
                if paths.is_empty() {
                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.unminimize();
                        let _ = w.set_focus();
                    }
                }
                for p in paths {
                    notebooks::handle_external(app, p);
                }
            }))
            .plugin(
                tauri_plugin_window_state::Builder::new()
                    // We show the window ourselves once the themed UI has painted.
                    .with_state_flags(StateFlags::all() & !StateFlags::VISIBLE)
                    .build(),
            );
    }
    let result = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState::new(paths, isolated))
        .register_asynchronous_uri_scheme_protocol(protocol::SCHEME, |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            tauri::async_runtime::spawn(async move {
                responder.respond(protocol::handle(&app, request).await);
            });
        })
        .setup(|app| {
            bootstrap::start(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                if bootstrap::on_close_requested(window.app_handle()) {
                    api.prevent_close();
                }
            }
            WindowEvent::ThemeChanged(t) => theme::on_system_theme_changed(window.app_handle(), *t),
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_state,
            commands::ui_ready,
            commands::ui_flushed,
            commands::set_theme_mode,
            commands::log_frontend,
            commands::open_url,
            commands::open_folder,
            commands::create_notebook,
            commands::open_notebook_dialog,
            commands::open_notebook_path,
            commands::close_notebook,
            commands::rename_notebook,
            commands::get_tree,
            commands::create_section,
            commands::rename_section,
            commands::set_section_color,
            commands::move_section,
            commands::delete_section,
            commands::create_group,
            commands::rename_group,
            commands::move_group,
            commands::delete_group,
            commands::list_pages,
            commands::get_page,
            commands::locate_page,
            commands::create_page,
            commands::create_subpage,
            commands::rename_page,
            commands::delete_page,
            commands::move_page,
            commands::copy_page,
            commands::load_page,
            commands::save_container,
            commands::delete_container,
            commands::journal_write,
            commands::journal_clear,
            commands::recycle_bin,
            commands::restore_page,
            commands::purge_page,
            commands::restore_section,
            commands::purge_section,
            commands::empty_recycle_bin,
            commands::tag_defs,
            commands::create_tag,
            commands::delete_tag,
            commands::tag_summary,
            commands::search,
            commands::import_image,
            commands::save_image_as,
        ])
        .run(tauri::generate_context!());

    if let Err(e) = result {
        error!(error = %e, "tauri runtime failed");
    }
    info!("Notebook exited");
}
