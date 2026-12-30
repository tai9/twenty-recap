//! Twenty Recap: the Tauri shell that wires capture, transcription, storage and Claude together.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod applog;
mod chat;
mod commands;
mod export;
mod files;
mod import;
mod jobs;
mod languages;
mod logic;
#[cfg(target_os = "macos")]
mod menu;
mod os;
mod quit;
mod recording;
mod setup;
mod state;
mod stopwatch;
mod update;
mod watch;

use crate::applog::report;
use recap_core::languages::ModelFolders;
use recap_core::store::Store;
use std::path::Path;
use tauri::{Manager, RunEvent, WindowEvent};

fn setup(app: &mut tauri::App) -> anyhow::Result<()> {
    let data_dir = app.path().app_data_dir()?;
    applog::init(&data_dir);
    std::fs::create_dir_all(data_dir.join("meetings"))?;
    let store = Store::open(&data_dir)?;
    recap_lang::set(logic::ui_language(&store.settings()));
    // Before the window asks for the list. A broken meeting must not keep the app from opening.
    let recovered = store.recover(|dir| {
        recap_claude::put_back_recap(dir).unwrap_or_else(|e| {
            report("put back a recap", e);
            false
        })
    }).unwrap_or_else(|e| {
        report("recover", e);
        Vec::new()
    });
    let cut_short = logic::cut_short_videos(&store, &recovered);
    let prune = store.clone();
    std::thread::spawn(move || {
        for video in cut_short {
            if let Err(e) = recap_capture::repair_video(&video) {
                report("repair video", e);
            }
        }
        if let Err(e) = prune.prune_videos() {
            report("prune videos", e);
        }
    });
    let source = cfg!(debug_assertions).then(|| Path::new(env!("CARGO_MANIFEST_DIR")));
    // The speech library cannot be trusted with a `\\?\` path, which Windows may give here.
    let models = logic::models_dir(dunce::simplified(&app.path().resource_dir()?), source);
    let downloaded = data_dir.join("models");
    recap_core::download::clean(&downloaded);
    app.manage(state::App::new(store, data_dir, ModelFolders { bundled: models, downloaded }));
    watch::spawn(app.handle().clone());
    update::spawn(app.handle().clone());
    Ok(())
}

fn main() {
    let builder = tauri::Builder::default()
        // Must be the first plugin.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| Ok(setup(app).inspect_err(|e| report("start", e))?))
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && quit::must_wait(window.app_handle())
            {
                api.prevent_close();
                quit::request(window.app_handle());
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::request_permission,
            commands::open_privacy_settings,
            commands::start_recording,
            commands::stop_recording,
            commands::discard_recording,
            commands::pick_media_file,
            commands::inspect_file,
            commands::import_file,
            commands::cancel_import,
            commands::list_meetings,
            commands::get_meeting,
            commands::rename_meeting,
            commands::delete_meeting,
            commands::reveal_meeting,
            commands::save_meeting,
            commands::pick_save_folder,
            commands::reveal_saved,
            commands::run_recap,
            commands::rewrite_recap,
            commands::send_chat,
            commands::cancel_claude,
            commands::answer_chat,
            commands::pick_files,
            commands::save_attachment,
            commands::open_file,
            commands::open_in_claude,
            commands::claude_setup_status,
            commands::setup_claude,
            commands::cancel_claude_setup,
            commands::submit_claude_code,
            commands::reopen_claude_login,
            commands::open_desktop_download,
            commands::get_settings,
            commands::save_settings,
            commands::reset_settings,
            commands::get_language,
            commands::list_meeting_languages,
            commands::prepare_language,
            commands::cancel_language_download,
            commands::get_update,
            commands::check_for_update,
            commands::install_update,
            commands::open_download_page,
        ]);
    // Windows apps have no application menu; its close button and Alt+F4 go through `CloseRequested`.
    #[cfg(target_os = "macos")]
    let builder = builder.menu(menu::build).on_menu_event(|app, event| {
        if event.id() == menu::QUIT {
            quit::request(app);
        }
    });
    let app = builder
        .build(tauri::generate_context!())
        .expect("failed to start Twenty Recap");

    app.run(|app, event| match event {
        // `code` is set when we call `exit` ourselves.
        RunEvent::ExitRequested { code: None, api, .. } if quit::must_wait(app) => {
            api.prevent_exit();
            quit::request(app);
        }
        // Quit from the Dock, logout or shutdown cannot be refused; finish while the process is still here.
        RunEvent::Exit => {
            if quit::must_wait(app) {
                quit::finish_work(app);
            }
            setup::stop(app);
            state::get(app).languages.stop();
            // Leave no Claude process behind. An unfinished recap can be written again next time.
            state::get(app).stop_claude();
            #[cfg(target_os = "macos")]
            update::open_new_version(app);
        }
        _ => {}
    });
}
