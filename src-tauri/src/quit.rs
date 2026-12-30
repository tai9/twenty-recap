//! Never quit with an open video: close the recording and finish the transcript first. An import is given up instead: it
//! could take long, and the user still has the file.
use crate::applog::report;
use crate::{import, recording};
use crate::state::{self, Slot, lock};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use tauri::{AppHandle, Manager};

static QUITTING: AtomicBool = AtomicBool::new(false);

/// Whether there is a recording, a transcript or an import that quitting now would damage or leave behind.
pub fn must_wait(app: &AppHandle) -> bool {
    let state = state::get(app);
    !matches!(*lock(&state.recording), Slot::Idle) || *lock(&state.transcribing) > 0 || import::running(&state)
}

/// Blocking.
pub fn finish_work(app: &AppHandle) {
    let state = state::get(app);
    import::cancel(&state);
    if let Err(e) = recording::close(app, None, false) {
        report("quit", e);
    }
    state.wait_until_saved();
}

pub fn request(app: &AppHandle) {
    if !must_wait(app) {
        app.exit(0);
        return;
    }
    if QUITTING.swap(true, Ordering::SeqCst) {
        return;
    }
    // Gone from the screen at once; the process stays until the files are closed.
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    let app = app.clone();
    thread::spawn(move || {
        finish_work(&app);
        app.exit(0);
    });
}
