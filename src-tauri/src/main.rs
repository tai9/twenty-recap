//! Twenty Recap: the Tauri shell that wires capture, transcription, storage and Claude together.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chat;
mod commands;
mod files;
mod jobs;
mod logic;
mod menu;
mod quit;
mod recording;
mod state;
mod watch;

use recap_core::store::Store;
use std::path::Path;
use tauri::{Manager, RunEvent, WindowEvent};

fn setup(app: &mut tauri::App) -> anyhow::Result<()> {
    let data_dir = app.path().app_data_dir()?;
    std::fs::create_dir_all(data_dir.join("meetings"))?;
    let store = Store::open(&data_dir)?;
    // Before the window asks for the list. A broken meeting must not keep the app from opening.
    if let Err(e) = store.recover() {
        eprintln!("recover: {e:#}");
    }
    let prune = store.clone();
    std::thread::spawn(move || {
        if let Err(e) = prune.prune_videos() {
            eprintln!("prune videos: {e:#}");
        }
    });
    let source = cfg!(debug_assertions).then(|| Path::new(env!("CARGO_MANIFEST_DIR")));
    let models = logic::models_dir(&app.path().resource_dir()?, source);
    app.manage(state::App::new(store, data_dir, models));
    watch::spawn(app.handle().clone());
    Ok(())
}

fn main() {
    let app = tauri::Builder::default()
        // Must be the first plugin.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| Ok(setup(app)?))
        .menu(menu::build)
        .on_menu_event(|app, event| {
            if event.id() == menu::QUIT {
                quit::request(app);
            }
        })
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
            commands::list_meetings,
            commands::get_meeting,
            commands::rename_meeting,
            commands::delete_meeting,
            commands::reveal_meeting,
            commands::run_recap,
            commands::send_chat,
            commands::cancel_claude,
            commands::answer_chat,
            commands::pick_files,
            commands::save_attachment,
            commands::open_file,
            commands::open_in_claude,
            commands::get_settings,
            commands::save_settings,
        ])
        .build(tauri::generate_context!())
        .expect("failed to start Twenty Recap");

    app.run(|app, event| match event {
        // `code` is set when we call `exit` ourselves.
        RunEvent::ExitRequested { code: None, api, .. } if quit::must_wait(app) => {
            api.prevent_exit();
            quit::request(app);
        }
        // Quit from the Dock or at logout cannot be refused; finish while the process is still here.
        RunEvent::Exit => {
            if quit::must_wait(app) {
                quit::finish_work(app);
            }
            // Leave no Claude process behind. An unfinished recap can be written again next time.
            state::get(app).stop_claude();
        }
        _ => {}
    });
}
