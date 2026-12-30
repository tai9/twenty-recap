//! The one-button setup of Claude Code: one run at a time, kept here so that a reloaded window finds it again.
use crate::applog;
use crate::state::{self, emit, lock};
use crate::os;
use anyhow::{Result, anyhow, bail};
use recap_claude::{Cancel, SetupError, SetupEvent};
use recap_lang::tr;
use serde::Serialize;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};
use tauri::AppHandle;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    #[default]
    Idle,
    /// Looking at what is already there.
    Checking,
    Installing,
    SigningIn,
    Done,
    Error,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    phase: Phase,
    message: Option<String>,
    can_reopen: bool,
}

#[derive(Default)]
pub struct Setup {
    status: Status,
    login_page: Option<String>,
    run: Option<Run>,
    /// Counts the runs, so that a cancelled one can no longer change what is shown.
    current: u64,
    /// Threads still working: quitting waits for them to stop their processes.
    working: usize,
}

struct Run {
    cancel: Cancel,
    codes: Sender<String>,
}

impl Setup {
    /// Claims the one run; None while there is one.
    fn begin(&mut self, cancel: Cancel, codes: Sender<String>) -> Option<u64> {
        if self.run.is_some() {
            return None;
        }
        self.run = Some(Run { cancel, codes });
        self.current += 1;
        self.working += 1;
        self.status = Status { phase: Phase::Checking, ..Status::default() };
        self.login_page = None;
        Some(self.current)
    }

    /// Takes in news of run `id`; returns what to show, or None when that run no longer counts.
    fn on_event(&mut self, id: u64, event: SetupEvent) -> Option<Status> {
        if id != self.current || self.run.is_none() {
            return None;
        }
        match event {
            SetupEvent::Installing => self.status.phase = Phase::Installing,
            SetupEvent::SigningIn => self.status.phase = Phase::SigningIn,
            SetupEvent::LoginPage(page) => {
                self.login_page = Some(page);
                self.status.can_reopen = true;
            }
        }
        Some(self.status.clone())
    }

    fn end(&mut self, id: u64, result: &Result<(), SetupError>) -> Option<Status> {
        self.working = self.working.saturating_sub(1);
        if id != self.current || self.run.take().is_none() {
            return None;
        }
        self.login_page = None;
        self.status = match result {
            Ok(()) => Status { phase: Phase::Done, ..Status::default() },
            Err(SetupError::Cancelled) => Status::default(),
            Err(SetupError::Failed { message, .. }) => {
                Status { phase: Phase::Error, message: Some(message.clone()), can_reopen: false }
            }
        };
        Some(self.status.clone())
    }

    pub fn working(&self) -> bool {
        self.working > 0
    }

    /// An error is a finished sentence: it does not outlive a change of language.
    fn forget_error(&mut self) -> Option<Status> {
        if self.status.phase != Phase::Error {
            return None;
        }
        self.status = Status::default();
        Some(self.status.clone())
    }

    /// Also clears an error or a finished run.
    fn cancel(&mut self) -> Status {
        if let Some(run) = self.run.take() {
            run.cancel.cancel();
        }
        self.login_page = None;
        self.status = Status::default();
        self.status.clone()
    }
}

fn show(app: &AppHandle, status: Status) {
    emit(app, "claude:setup", status);
}

pub fn status(app: &AppHandle) -> Status {
    lock(&state::get(app).setup).status.clone()
}

/// Returns at once; progress arrives as `claude:setup` events. Does nothing while a run is going.
pub fn start(app: &AppHandle, relogin: bool) -> Result<()> {
    let cancel = Cancel::default();
    let (codes, received) = std::sync::mpsc::channel();
    let started = {
        let state = state::get(app);
        let _open = state.begin_work()?;
        let mut setup = lock(&state.setup);
        setup.begin(cancel.clone(), codes).map(|id| (id, setup.status.clone()))
    };
    let Some((id, first)) = started else { return Ok(()) };
    show(app, first);
    let app = app.clone();
    thread::spawn(move || {
        let result = recap_claude::setup(relogin, &cancel, &received, &mut |event| {
            let status = lock(&state::get(&app).setup).on_event(id, event);
            if let Some(status) = status {
                show(&app, status);
            }
        });
        if let Err(SetupError::Failed { detail, .. }) = &result {
            applog::note(&format!("claude setup: {detail}"));
        }
        let status = lock(&state::get(&app).setup).end(id, &result);
        if let Some(status) = status {
            show(&app, status);
        }
    });
    Ok(())
}

pub fn cancel(app: &AppHandle) {
    let status = lock(&state::get(app).setup).cancel();
    show(app, status);
}

pub fn forget_error(app: &AppHandle) {
    let status = lock(&state::get(app).setup).forget_error();
    if let Some(status) = status {
        show(app, status);
    }
}

/// The code the sign-in page shows, when the browser could not report back by itself.
pub fn submit_code(app: &AppHandle, code: &str) -> Result<()> {
    let code = code.trim();
    if code.is_empty() || code.len() > 2000 || code.chars().any(char::is_control) {
        bail!(tr!("That code is not valid. Copy it from the web page again.", "Mã không hợp lệ. Hãy chép lại mã trên trang web."));
    }
    let state = state::get(app);
    let setup = lock(&state.setup);
    let gone = || anyhow!(tr!("The app is no longer waiting for you to sign in. Try again.", "Không còn đang chờ đăng nhập. Hãy bấm Thử lại."));
    setup.run.as_ref().ok_or_else(gone)?.codes.send(code.to_string()).map_err(|_| gone())
}

pub fn reopen_login(app: &AppHandle) -> Result<()> {
    let page = lock(&state::get(app).setup).login_page.clone();
    os::open_url(&page.ok_or_else(|| anyhow!(tr!("There is no sign-in page to open yet.", "Chưa có trang đăng nhập để mở.")))?)
}

/// Stops a running setup and waits for its processes to end, before the app exits.
pub fn stop(app: &AppHandle) {
    let state = state::get(app);
    lock(&state.setup).cancel();
    let deadline = Instant::now() + Duration::from_secs(5);
    while lock(&state.setup).working > 0 && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn begin(setup: &mut Setup) -> Option<u64> {
        setup.begin(Cancel::default(), std::sync::mpsc::channel().0)
    }

    #[test]
    fn one_run_at_a_time_and_a_cancelled_one_is_ignored() {
        let mut setup = Setup::default();
        let first = begin(&mut setup).unwrap();
        assert_eq!(begin(&mut setup), None);
        assert_eq!(setup.on_event(first, SetupEvent::Installing).unwrap().phase, Phase::Installing);
        assert_eq!(setup.cancel().phase, Phase::Idle);
        // Its thread is still winding down while the next run starts.
        let second = begin(&mut setup).unwrap();
        assert!(setup.on_event(first, SetupEvent::Installing).is_none());
        assert!(setup.end(first, &Err(SetupError::Cancelled)).is_none());
        assert_eq!(setup.status.phase, Phase::Checking);
        assert_eq!(setup.end(second, &Ok(())).unwrap().phase, Phase::Done);
        assert_eq!(setup.working, 0);
    }

    #[test]
    fn the_sign_in_page_can_be_reopened_until_the_run_ends() {
        let mut setup = Setup::default();
        let id = begin(&mut setup).unwrap();
        assert!(setup.on_event(id, SetupEvent::LoginPage("https://claude.ai/x".into())).unwrap().can_reopen);
        let failure = Err(SetupError::Failed { message: "Hết giờ".into(), detail: String::new() });
        let status = setup.end(id, &failure).unwrap();
        assert_eq!((status.phase, status.message.as_deref(), status.can_reopen), (Phase::Error, Some("Hết giờ"), false));
        assert!(setup.login_page.is_none());
        assert_eq!(setup.forget_error().unwrap().message, None);
        // A run in progress goes on.
        begin(&mut setup).unwrap();
        assert!(setup.forget_error().is_none());
        assert_eq!(setup.status.phase, Phase::Checking);
    }
}
