//! Background work after a recording: finishing the transcript, and Claude runs (recap and chat).
use crate::applog::report;
use crate::export;
use crate::logic::{claude_run, is_processing, recap_language, recap_measured, recap_outcome, recap_wish};
use crate::state::{self, emit, lock};
use crate::stopwatch::Stopwatch;
use anyhow::{Context, Result, bail};
use recap_claude::{Cancel, Wish};
use recap_core::asr::Transcriber;
use recap_core::languages;
use recap_core::model::{MeetingStatus, RecapRun};
use recap_lang::tr;
use serde_json::json;
use std::thread;
use tauri::AppHandle;

/// Work that quitting waits for. Lowers the count even if the job panics.
pub struct Counted(AppHandle);

impl Counted {
    pub fn new(app: &AppHandle) -> Self {
        *lock(&state::get(app).transcribing) += 1;
        Counted(app.clone())
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        let state = state::get(&self.0);
        *lock(&state.transcribing) -= 1;
        state.changed.notify_all();
    }
}

/// `seconds`: how long the transcript took, asked once it is finished.
pub fn spawn_transcript(app: AppHandle, id: String, transcriber: Option<Transcriber>, recap: bool, seconds: impl FnOnce() -> f64 + Send + 'static) {
    // Counted before this returns, so that quitting never slips in between.
    let counted = Counted::new(&app);
    thread::spawn(move || {
        let has_text = finish_transcript(&app, &id, transcriber, seconds);
        // Claim the recap before this job stops counting, so the meeting is never left looking idle.
        let claimed = match has_text {
            Ok(true) if recap => Some(begin_recap(&app, &id)),
            Ok(true) => None,
            Ok(false) => Some(state::get(&app).edit(&app, &id, |m| m.status = MeetingStatus::Ready).map(|_| None)),
            Err(e) => Some(fail(&app, &id, format!("{e:#}")).map(|_| None)),
        };
        drop(counted);
        match claimed {
            Some(Ok(Some(cancel))) => run_claimed_recap(&app, &id, None, &cancel),
            Some(Err(e)) => report("after transcript", e),
            _ => {}
        }
        export::complete(&app, &id);
    });
}

/// Returns whether anything was said.
fn finish_transcript(app: &AppHandle, id: &str, transcriber: Option<Transcriber>, seconds: impl FnOnce() -> f64) -> Result<bool> {
    let state = state::get(app);
    // A failure here still leaves the sentences saved while recording.
    let finished = transcriber.map_or(Ok(()), Transcriber::finish);
    state.store.finalize_transcript(id).context(tr!("Could not save the transcript", "Không lưu được lời thoại"))?;
    if finished.is_ok() {
        let seconds = seconds();
        // Not worth losing the recap over.
        if let Err(e) = state.edit(app, id, |m| m.measured.transcript_sec = Some(seconds)) {
            report("transcript time", e);
        }
    }
    let has_text = !state.store.detail(id, false)?.segments.is_empty();
    match finished {
        Err(e) if !has_text => Err(e.context(tr!("Could not transcribe this meeting", "Không chép được lời"))),
        Err(e) => {
            report("transcriber finish", e);
            Ok(true)
        }
        Ok(()) => Ok(has_text),
    }
}

fn fail(app: &AppHandle, id: &str, message: String) -> Result<()> {
    state::get(app).edit(app, id, |m| {
        m.status = MeetingStatus::RecapFailed;
        m.error = Some(message);
    })?;
    Ok(())
}

fn begin_recap(app: &AppHandle, id: &str) -> Result<Option<Cancel>> {
    let state = state::get(app);
    let cancel = state.claim(id)?;
    let saved = state.edit(app, id, |m| {
        m.status = MeetingStatus::Recapping;
        m.error = None;
    });
    if let Err(e) = saved {
        state.release(id);
        return Err(e);
    }
    Ok(Some(cancel))
}

/// Writes the recap again from the transcript, with `wish` or what the settings say. Returns once it has started.
pub fn run_recap(app: &AppHandle, id: &str, wish: Option<Wish>) -> Result<()> {
    let state = state::get(app);
    let detail = state.store.detail(id, false).context(tr!("Could not read this meeting", "Không đọc được buổi họp"))?;
    if is_processing(detail.meeting.status) && detail.meeting.status != MeetingStatus::Recapping {
        bail!(tr!("This meeting is still being recorded or transcribed.", "Buổi họp này đang được ghi hoặc chép lời."));
    }
    if detail.segments.is_empty() {
        bail!(tr!("This meeting has no transcript yet.", "Buổi họp này chưa có lời thoại."));
    }
    if let Some(cancel) = begin_recap(app, id)? {
        let (app, id) = (app.clone(), id.to_string());
        thread::spawn(move || {
            run_claimed_recap(&app, &id, wish, &cancel);
            export::complete(&app, &id);
        });
    }
    Ok(())
}

fn delta(app: &AppHandle, id: &str, text: &str) {
    emit(app, "claude:delta", json!({ "meetingId": id, "kind": "recap", "text": text }));
}

fn done(app: &AppHandle, id: &str, error: Option<&str>) {
    emit(app, "claude:done", json!({ "meetingId": id, "kind": "recap", "error": error }));
}

fn run_claimed_recap(app: &AppHandle, id: &str, wish: Option<Wish>, cancel: &Cancel) {
    let state = state::get(app);
    let settings = state.store.settings();
    let wish = wish.unwrap_or_else(|| recap_wish(settings.recap_model, settings.recap_effort));
    let dir = state.store.dir(id);
    let read = || state.store.dir(id).ok().and_then(|d| std::fs::read(d.join("recap.md")).ok());
    let before = read();
    let mut watch = Stopwatch::start();
    let result = dir.and_then(|dir| {
        let meeting = state.store.get(id)?;
        let language = languages::find(&meeting.language)?;
        let (nearest, other) = recap_language(language);
        let run = recap_claude::recap(&dir, nearest, other.as_deref(), meeting.imported_at.is_some(), &settings.glossary, wish, cancel, &mut || watch = Stopwatch::start(), &mut |text| delta(app, id, text))?;
        let (screenshots, note) = (run.screenshots, run.note.clone());
        Ok((dir, RecapRun { run: claude_run(watch.seconds(), run), screenshots, note }))
    });
    let rewritten = read() != before;
    let stopped = state.finish(app, id);
    let failure = result.as_ref().err().map(|e| format!("{e:#}"));
    if let Some(e) = failure.as_ref().filter(|_| !stopped) {
        report("recap failed", e);
    }
    let (status, error) = recap_outcome(failure, stopped, before.is_some() && !rewritten);
    let saved = state.edit(app, id, |m| {
        m.status = status;
        m.error = error.clone();
        m.measured.recap = recap_measured(m.measured.recap.take(), result.as_ref().ok().map(|(_, run)| run.clone()), rewritten);
        if let Ok((dir, _)) = &result {
            state.retitle(dir, m);
        }
    });
    if let Err(e) = saved {
        report("save recap result", e);
    }
    let stop_note = (stopped && result.is_err()).then_some(tr!("Stopped, as you asked", "Đã dừng theo yêu cầu"));
    done(app, id, error.as_deref().or(stop_note));
}
