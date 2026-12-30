//! Shared state of the app and the small operations every part of it needs.
use crate::applog::report;
use anyhow::{Context, Result, anyhow, bail};
use recap_claude::Cancel;
use crate::languages::Downloads;
use recap_core::languages::ModelFolders;
use recap_core::model::{Meeting, MeetingStatus};
use recap_core::store::Store;
use recap_lang::tr;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// Marker file: the user chose the title, so a recap must not replace it.
const RENAMED: &str = ".renamed";

pub struct App {
    pub store: Store,
    pub data_dir: PathBuf,
    pub models: ModelFolders,
    pub languages: Downloads,
    pub recording: Mutex<Slot>,
    /// The one import of a file that can run at a time.
    pub import: Mutex<Option<crate::import::Import>>,
    pub import_ended: Condvar,
    /// Signalled whenever `recording` or `transcribing` changes.
    pub changed: Condvar,
    /// Transcripts being finished and copies being made in the background: quitting waits for them.
    pub transcribing: Mutex<usize>,
    /// One Claude run per meeting.
    claude: Mutex<HashMap<String, Run>>,
    /// The chat turn running for a meeting.
    pub live: Mutex<HashMap<String, crate::chat::Live>>,
    /// "Always allow" choices of each meeting's chat, for as long as the app runs.
    pub allowed: Mutex<HashMap<String, Arc<Mutex<HashSet<String>>>>>,
    /// Titles typed while Claude was running: putting the app's files back after the run would lose them.
    renames: Mutex<HashMap<String, String>>,
    /// Copies saved to a folder of the user's choice.
    pub saves: Mutex<HashMap<String, crate::export::Saved>>,
    /// Installing and signing in to Claude Code.
    pub setup: Mutex<crate::setup::Setup>,
    /// The meeting last opened and what its recap.md held.
    pub watched: Mutex<Option<(String, Option<crate::watch::Content>)>>,
    /// Serializes read-modify-write of meeting.json.
    edits: Mutex<()>,
    pub updates: crate::update::Updates,
    /// True once the app is being replaced by a new version. Locked before any other lock here.
    updating: Mutex<bool>,
}

struct Run {
    cancel: Cancel,
    /// The user pressed stop (quitting cancels without setting this).
    stopped: bool,
}

pub enum Slot {
    Idle,
    Starting,
    Active(Box<crate::recording::Active>),
    Stopping,
}

/// A panic in one thread must not take the recording down with it.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl App {
    pub fn new(store: Store, data_dir: PathBuf, models: ModelFolders) -> Self {
        App {
            store,
            data_dir,
            models,
            languages: Downloads::default(),
            recording: Mutex::new(Slot::Idle),
            import: Mutex::default(),
            import_ended: Condvar::new(),
            changed: Condvar::new(),
            transcribing: Mutex::new(0),
            claude: Mutex::default(),
            live: Mutex::default(),
            allowed: Mutex::default(),
            renames: Mutex::default(),
            watched: Mutex::default(),
            saves: Mutex::default(),
            setup: Mutex::default(),
            edits: Mutex::default(),
            updates: Default::default(),
            updating: Mutex::default(),
        }
    }

    /// Held while new work is entered in the books, so that an update cannot begin in between. Fails once one has.
    pub fn begin_work(&self) -> Result<MutexGuard<'_, bool>> {
        let updating = lock(&self.updating);
        if *updating {
            bail!(tr!("Twenty Recap is being updated and will open again in a moment.", "Twenty Recap đang cập nhật và sẽ mở lại ngay."));
        }
        Ok(updating)
    }

    /// Lets no new work start, unless some is going on: then it returns what to wait for and changes nothing.
    pub fn close_for_update(&self) -> Option<&'static str> {
        let mut updating = lock(&self.updating);
        let busy = crate::update::busy(self);
        *updating = busy.is_none() || *updating;
        busy
    }

    /// Blocking: until no transcript is being finished and no copy being made.
    pub fn wait_until_saved(&self) {
        let mut running = lock(&self.transcribing);
        while *running > 0 {
            running = self.changed.wait(running).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// The update did not work out.
    pub fn reopen(&self) {
        *lock(&self.updating) = false;
    }

    pub fn claude_running(&self) -> bool {
        !lock(&self.claude).is_empty()
    }

    pub fn busy(&self, id: &str) -> bool {
        lock(&self.claude).contains_key(id)
    }

    pub fn claim(&self, id: &str) -> Result<Cancel> {
        let _open = self.begin_work()?;
        let mut runs = lock(&self.claude);
        if runs.contains_key(id) {
            bail!(tr!("Claude is already working on this meeting. Wait for it to finish, or stop it.", "Claude đang xử lý buổi họp này, hãy đợi hoặc bấm dừng."));
        }
        let cancel = Cancel::default();
        runs.insert(id.to_string(), Run { cancel: cancel.clone(), stopped: false });
        Ok(cancel)
    }

    pub fn stopped(&self, id: &str) -> bool {
        lock(&self.claude).get(id).is_some_and(|r| r.stopped)
    }

    /// Ends a run and tells whether the user had stopped it.
    pub fn release(&self, id: &str) -> bool {
        lock(&self.claude).remove(id).is_some_and(|r| r.stopped)
    }

    pub fn cancel(&self, id: &str) {
        if let Some(run) = lock(&self.claude).get_mut(id) {
            run.stopped = true;
            run.cancel.cancel();
        }
    }

    /// Cancels every Claude run and waits for them to end: `cancel` only raises a flag, and the thread running
    /// the CLI is the one that kills it. Exiting before that would leave the process behind.
    pub fn stop_claude(&self) {
        lock(&self.claude).values().for_each(|r| r.cancel.cancel());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !lock(&self.claude).is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Changes meeting.json and tells the UI.
    pub fn edit(&self, app: &AppHandle, id: &str, change: impl FnOnce(&mut Meeting)) -> Result<Meeting> {
        let meeting = {
            let _guard = lock(&self.edits);
            let mut m = self.store.get(id).context(tr!("Could not read this meeting", "Không đọc được buổi họp"))?;
            change(&mut m);
            self.store.save(&m).context(tr!("Could not save this meeting", "Không lưu được buổi họp"))?;
            m
        };
        emit(app, "meeting:updated", &meeting);
        Ok(meeting)
    }

    pub fn rename(&self, app: &AppHandle, id: &str, title: &str) -> Result<Meeting> {
        let title = title.trim();
        if title.is_empty() {
            return Err(anyhow!(tr!("A meeting needs a name.", "Tên buổi họp không được để trống.")));
        }
        let dir = self.store.dir(id)?;
        std::fs::write(dir.join(RENAMED), b"").context(tr!("Could not rename the meeting", "Không đổi được tên"))?;
        self.keep_rename(id, title);
        self.edit(app, id, |m| m.title = title.to_string())
    }

    fn keep_rename(&self, id: &str, title: &str) {
        if self.busy(id) {
            lock(&self.renames).insert(id.to_string(), title.to_string());
        }
    }

    /// Ends a run: a title typed meanwhile is applied again. Tells whether the user had stopped the run.
    pub fn finish(&self, app: &AppHandle, id: &str) -> bool {
        let stopped = self.release(id);
        let renamed = lock(&self.renames).remove(id);
        if let Some(title) = renamed
            && let Err(e) = self.rename(app, id, &title)
        {
            report("rename after run", e);
        }
        stopped
    }

    /// Catches meeting.json up with a recap.md that Claude wrote outside a recap run. `rewritten` also tells the UI
    /// to fetch it again.
    pub fn refresh(&self, app: &AppHandle, id: &str, rewritten: bool) -> Result<()> {
        let mut m = self.store.get(id).context(tr!("Could not read this meeting", "Không đọc được buổi họp"))?;
        let dir = self.store.dir(id)?;
        let fixed = rewritten && m.status == MeetingStatus::RecapFailed && dir.join("recap.md").is_file();
        let title = m.title.clone();
        self.retitle(&dir, &mut m);
        if rewritten || m.title != title {
            self.edit(app, id, |m| {
                if fixed {
                    m.status = MeetingStatus::Ready;
                    m.error = None;
                }
                self.retitle(&dir, m);
            })?;
        }
        Ok(())
    }

    /// Takes the title from recap.md unless the user named the meeting.
    pub fn retitle(&self, dir: &Path, m: &mut Meeting) {
        if dir.join(RENAMED).exists() {
            return;
        }
        if let Some(title) = self.store.recap_title(&m.id).filter(|t| !t.trim().is_empty()) {
            m.title = title.trim().to_string();
        }
    }
}

pub fn get(app: &AppHandle) -> tauri::State<'_, App> {
    app.state::<App>()
}

pub fn emit<T: serde::Serialize + Clone>(app: &AppHandle, event: &str, payload: T) {
    if let Err(e) = app.emit(event, payload) {
        report("emit", e);
    }
}

/// Moves a meeting folder to the Trash.
pub fn trash(path: &Path) -> Result<()> {
    #[allow(unused_mut)]
    let mut context = trash::TrashContext::default();
    // The default asks Finder through AppleScript, which needs one more permission.
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        context.set_delete_method(DeleteMethod::NsFileManager);
    }
    context.delete(path).context(tr!("Could not move it to the trash", "Không chuyển được vào Thùng rác"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(root: &Path) -> App {
        let models = ModelFolders { bundled: root.into(), downloaded: root.into() };
        App::new(Store::open(root).unwrap(), root.into(), models)
    }

    #[test]
    fn stopping_claude_waits_until_every_run_has_ended() {
        let root = std::env::temp_dir().join(format!("recap-quit-{}", std::process::id()));
        let app = app(&root);
        app.claim("a").unwrap();
        std::thread::scope(|s| {
            // Stands for a job that needs a moment to kill its CLI before it lets go.
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(200));
                app.release("a");
            });
            app.stop_claude();
            assert!(!app.busy("a"));
        });
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn release_tells_whether_the_user_pressed_stop() {
        let root = std::env::temp_dir().join(format!("recap-stop-{}", std::process::id()));
        let app = app(&root);
        app.claim("a").unwrap();
        app.cancel("a");
        assert!(app.release("a"));
        app.claim("a").unwrap();
        assert!(!app.release("a"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_update_waits_for_every_kind_of_work_and_then_lets_none_start() {
        let root = std::env::temp_dir().join(format!("recap-update-{}", std::process::id()));
        let app = app(&root);
        let waits_for = |what: &str| {
            let reason = app.close_for_update().unwrap_or_default();
            assert!(reason.contains(what), "{what}: {reason}");
            // Refused, so the work goes on as if nothing had been asked.
            assert!(app.begin_work().is_ok());
        };
        for slot in [Slot::Starting, Slot::Stopping] {
            *lock(&app.recording) = slot;
            waits_for("recorded");
        }
        *lock(&app.recording) = Slot::Idle;
        *lock(&app.transcribing) = 1;
        waits_for("transcribed");
        *lock(&app.transcribing) = 0;
        app.claim("a").unwrap();
        waits_for("Claude is still writing");
        app.release("a");
        let download = app.languages.begin().unwrap();
        waits_for("language");
        drop(download);

        assert_eq!(app.close_for_update(), None);
        assert!(app.begin_work().is_err());
        assert!(app.claim("a").is_err());
        assert!(!app.busy("a"));
        app.reopen();
        app.claim("a").unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Whoever comes first wins, and never both.
    #[test]
    fn work_and_an_update_never_begin_together() {
        let root = std::env::temp_dir().join(format!("recap-race-{}", std::process::id()));
        let app = app(&root);
        for _ in 0..500 {
            let start = std::sync::Barrier::new(2);
            let (closed, claimed) = std::thread::scope(|s| {
                let work = s.spawn(|| {
                    start.wait();
                    app.claim("a").is_ok()
                });
                start.wait();
                (app.close_for_update().is_none(), work.join().unwrap())
            });
            assert!(closed != claimed);
            app.release("a");
            app.reopen();
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_title_typed_during_a_run_is_kept_for_afterwards() {
        let root = std::env::temp_dir().join(format!("recap-rename-{}", std::process::id()));
        let app = app(&root);
        app.keep_rename("a", "idle");
        assert!(lock(&app.renames).is_empty());
        app.claim("a").unwrap();
        app.keep_rename("a", "mới");
        assert_eq!(lock(&app.renames).get("a").map(String::as_str), Some("mới"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
