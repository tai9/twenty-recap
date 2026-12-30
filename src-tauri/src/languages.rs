//! The languages meetings can be in, as the UI lists them, and getting one ready.
use crate::state::{self, emit, lock};
use anyhow::{Result, bail};
use recap_core::download;
use recap_core::languages::{LANGUAGES, ModelFolders, find};
use recap_lang::tr;
use serde::Serialize;
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use tauri::AppHandle;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    code: &'static str,
    name: &'static str,
    native_name: &'static str,
    installed: bool,
    download_bytes: u64,
}

pub fn list(models: &ModelFolders) -> Vec<Row> {
    let row = |l: &'static recap_core::languages::Language| Row {
        code: l.code,
        name: l.name,
        native_name: l.native_name,
        installed: models.path(l).is_some(),
        download_bytes: l.model().gz_bytes,
    };
    LANGUAGES.iter().map(row).collect()
}

/// The one download that can run at a time.
#[derive(Default)]
pub struct Downloads {
    /// Raised to cancel it.
    running: Mutex<Option<Arc<AtomicBool>>>,
    ended: Condvar,
}

/// Held for as long as the download runs.
pub struct Turn<'a>(&'a Downloads, Arc<AtomicBool>);
impl Drop for Turn<'_> {
    fn drop(&mut self) {
        *lock(&self.0.running) = None;
        self.0.ended.notify_all();
    }
}

impl Downloads {
    pub fn begin(&self) -> Result<Turn<'_>> {
        let mut running = lock(&self.running);
        if running.is_some() {
            bail!(tr!("Another language is being downloaded. Wait for it to finish, or cancel it.", "Đang tải một ngôn ngữ khác. Hãy đợi xong hoặc huỷ."));
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *running = Some(cancel.clone());
        Ok(Turn(self, cancel))
    }

    pub fn running(&self) -> bool {
        lock(&self.running).is_some()
    }

    /// Cancels the download and waits, a few seconds at most, until it has cleaned up after itself.
    pub fn stop(&self) {
        let running = lock(&self.running);
        if let Some(cancel) = running.as_ref() {
            cancel.store(true, Ordering::SeqCst);
            let _ = self.ended.wait_timeout_while(running, Duration::from_secs(5), |r| r.is_some());
        }
    }
}

/// Blocking. Does nothing when the language is there already.
pub fn prepare(app: &AppHandle, code: &str) -> Result<()> {
    let state = state::get(app);
    let language = find(code)?;
    if state.models.require(language).is_ok() {
        return Ok(());
    }
    let turn = {
        let _open = state.begin_work()?;
        state.languages.begin()?
    };
    let model = language.model();
    let mut progress = |received| emit(app, "language:progress", json!({ "code": code, "received": received, "total": model.gz_bytes }));
    download::fetch(download::SOURCE, model, &state.models.downloaded, &turn.1, &mut progress)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_download_runs_at_a_time_and_stopping_waits_for_its_end() {
        let downloads = Downloads::default();
        // Nothing to stop.
        downloads.stop();
        let turn = downloads.begin().unwrap();
        assert!(downloads.begin().is_err());
        let ended = AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| {
                while !turn.1.load(Ordering::SeqCst) {
                    std::thread::yield_now();
                }
                std::thread::sleep(Duration::from_millis(100));
                ended.store(true, Ordering::SeqCst);
                drop(turn);
            });
            downloads.stop();
            assert!(ended.load(Ordering::SeqCst));
        });
        // A new one is not cancelled by the old request.
        assert!(!downloads.begin().unwrap().1.load(Ordering::SeqCst));
    }

    #[test]
    fn the_list_has_the_names_the_ui_reads() {
        let folders = ModelFolders { bundled: "/nonexistent".into(), downloaded: "/nonexistent".into() };
        let rows = serde_json::to_value(list(&folders)).unwrap();
        assert_eq!(rows[1], json!({ "code": "vi", "name": "Vietnamese", "nativeName": "Tiếng Việt", "installed": false, "downloadBytes": 36_794_081 }));
        assert_eq!(rows.as_array().unwrap().len(), LANGUAGES.len());
    }
}
