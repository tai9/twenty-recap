//! Starting, stopping and discarding the one recording that can run at a time.
use crate::applog::report;
use crate::{export, jobs};
use crate::logic::level;
use crate::state::{self, App, Slot, emit, lock};
use crate::stopwatch::Stopwatch;
use anyhow::{Context, Result, anyhow, bail};
use recap_capture::{Event, Options, Recorder, Track};
use recap_core::asr::Transcriber;
use recap_core::languages::{self, Language};
use recap_core::model::{Meeting, MeetingStatus, Speaker};
use recap_lang::tr;
use serde_json::json;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::AppHandle;

/// What the capture threads and the ticker share.
#[derive(Default)]
struct Live {
    /// Taken out when the recording ends.
    transcriber: Mutex<Option<Transcriber>>,
    /// Peak level since the last tick, as f32 bits: mic, system.
    levels: [AtomicU32; 2],
    ended: AtomicBool,
    discarded: AtomicBool,
}

pub struct Active {
    pub id: String,
    recorder: Recorder,
    live: Arc<Live>,
    started: Instant,
    awake: Option<KeepAwake>,
}

/// Keeps the Mac from sleeping while it lives. On Windows the recorder does that itself,
/// and an import asks for it on its own thread.
#[cfg(target_os = "macos")]
pub struct KeepAwake(std::process::Child);

#[cfg(target_os = "macos")]
impl KeepAwake {
    pub fn new() -> Option<Self> {
        std::process::Command::new("/usr/bin/caffeinate")
            .args(["-i", "-w", &std::process::id().to_string()])
            .spawn()
            .map_err(|e| report("caffeinate", e))
            .ok()
            .map(KeepAwake)
    }
}

#[cfg(target_os = "macos")]
impl Drop for KeepAwake {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(not(target_os = "macos"))]
pub struct KeepAwake;

#[cfg(not(target_os = "macos"))]
impl KeepAwake {
    pub fn new() -> Option<Self> {
        None
    }
}

pub fn active_id(state: &App) -> Option<String> {
    match &*lock(&state.recording) {
        Slot::Active(a) => Some(a.id.clone()),
        _ => None,
    }
}

fn set_slot(state: &App, slot: Slot) {
    *lock(&state.recording) = slot;
    state.changed.notify_all();
}

/// A recording that never started leaves its folder behind for no one; the reason it did not is kept.
fn drop_unstarted(meeting_dir: &Path, data_dir: &Path) {
    let logs = data_dir.join("logs");
    let log = meeting_dir.join("capture.log");
    if log.is_file()
        && let Err(e) = std::fs::create_dir_all(&logs).and_then(|()| std::fs::copy(&log, logs.join("capture-last.log")))
    {
        report("keep the capture log", e);
    }
    let _ = std::fs::remove_dir_all(meeting_dir);
}

pub fn start(app: &AppHandle, display_id: Option<u32>, language: &str) -> Result<Meeting> {
    let state = state::get(app);
    let language = languages::find(language)?;
    state.models.require(language)?;
    {
        let _open = state.begin_work()?;
        let mut slot = lock(&state.recording);
        if !matches!(*slot, Slot::Idle) {
            bail!(tr!("Another recording is already running.", "Đang có một buổi ghi khác."));
        }
        *slot = Slot::Starting;
    }
    let meeting = match state.store.create(language).context(tr!("Could not create the meeting", "Không tạo được buổi họp")) {
        Ok(m) => m,
        Err(e) => {
            set_slot(&state, Slot::Idle);
            return Err(e);
        }
    };
    if let Err(e) = state.store.update_settings(|s| s.meeting_language = Some(language.code.into())) {
        report("remember the meeting language", e);
    }
    match capture(app, &meeting, language, display_id) {
        Ok(active) => {
            spawn_ticker(app.clone(), meeting.id.clone(), active.live.clone(), active.started);
            set_slot(&state, Slot::Active(Box::new(active)));
            emit(app, "meeting:updated", &meeting);
            Ok(meeting)
        }
        Err(e) => {
            // Nothing was recorded; do not leave an empty meeting behind.
            if let Ok(dir) = state.store.dir(&meeting.id) {
                drop_unstarted(&dir, &state.data_dir);
            }
            set_slot(&state, Slot::Idle);
            Err(e)
        }
    }
}

fn capture(app: &AppHandle, meeting: &Meeting, language: &Language, display_id: Option<u32>) -> Result<Active> {
    let state = state::get(app);
    let id = meeting.id.as_str();
    let dir = state.store.dir(id)?;
    let shots_dir = dir.join("shots");
    std::fs::create_dir_all(&shots_dir).context(tr!("Could not create the screenshots folder", "Không tạo được thư mục ảnh chụp"))?;

    let live = Arc::new(Live::default());
    let transcriber = {
        let (app, id, live) = (app.clone(), id.to_string(), live.clone());
        let store = state.store.clone();
        Transcriber::start(&state.models, language, &state.store.settings().glossary, move |segment| {
            if live.discarded.load(Ordering::SeqCst) {
                return;
            }
            if let Err(e) = store.append_segment(&id, &segment) {
                report("append segment", e);
            }
            emit(&app, "transcript:segment", json!({ "meetingId": id, "segment": segment }));
        })
        .context(tr!("Could not start transcribing", "Không khởi động được bộ chép lời"))?
    };
    *lock(&live.transcriber) = Some(transcriber);

    let options = Options { display_id, video_path: dir.join("video.mp4"), shots_dir };
    let recorder = {
        let (app, id, live) = (app.clone(), id.to_string(), live.clone());
        Recorder::start(options, move |event| match event {
            Event::Audio { track, pcm } => {
                let (i, speaker) = match track {
                    Track::Mic => (0, Speaker::Me),
                    Track::System => (1, Speaker::Others),
                };
                // Positive floats order the same as their bits.
                live.levels[i].fetch_max(level(pcm).to_bits(), Ordering::Relaxed);
                if let Some(t) = lock(&live.transcriber).as_ref() {
                    t.push(speaker, pcm);
                }
            }
            Event::Interrupted(message) => {
                report("recording interrupted", &message);
                emit(&app, "recording:interrupted", json!({ "meetingId": id, "message": message }));
                // Stopping from a capture thread would deadlock the recorder.
                let (app, id) = (app.clone(), id.clone());
                thread::spawn(move || {
                    if let Err(e) = stop(&app, Some(&id)) {
                        report("stop after interruption", e);
                    }
                });
            }
        })
        .context(tr!("Could not start recording", "Không bắt đầu ghi được"))?
    };

    Ok(Active { id: id.to_string(), recorder, live, started: Instant::now(), awake: KeepAwake::new() })
}

fn spawn_ticker(app: AppHandle, id: String, live: Arc<Live>, started: Instant) {
    thread::spawn(move || {
        while !live.ended.load(Ordering::SeqCst) {
            let [mic, system] = [0, 1].map(|i| f32::from_bits(live.levels[i].swap(0, Ordering::Relaxed)));
            let elapsed = started.elapsed().as_secs_f64();
            emit(
                &app,
                "recording:tick",
                json!({ "meetingId": id, "elapsedSec": elapsed, "micLevel": mic, "systemLevel": system }),
            );
            thread::sleep(Duration::from_millis(200));
        }
    });
}

/// Takes the running recording, waiting out a start or stop in progress. `only` limits it to that meeting.
/// The slot stays `Stopping` until the caller sets it back to `Idle`.
fn take(state: &App, only: Option<&str>) -> Option<Active> {
    let mut slot = lock(&state.recording);
    while matches!(*slot, Slot::Starting | Slot::Stopping) {
        slot = state.changed.wait(slot).unwrap_or_else(|e| e.into_inner());
    }
    match &*slot {
        Slot::Active(a) if only.is_none_or(|id| id == a.id) => {}
        _ => return None,
    }
    match std::mem::replace(&mut *slot, Slot::Stopping) {
        Slot::Active(a) => Some(*a),
        _ => unreachable!("checked above"),
    }
}

/// Closes the video, then finishes the transcript and writes the recap in the background.
pub fn stop(app: &AppHandle, only: Option<&str>) -> Result<Meeting> {
    close(app, only, true)
}

/// `recap` is false when the app is quitting: only the transcript is finished then.
pub fn close(app: &AppHandle, only: Option<&str>, recap: bool) -> Result<Meeting> {
    let state = state::get(app);
    let active = take(&state, only).ok_or_else(|| anyhow!(tr!("Nothing is being recorded.", "Không có buổi ghi nào đang chạy.")))?;
    let watch = Stopwatch::start();
    let Active { id, recorder, live, started, awake } = active;
    let elapsed = started.elapsed().as_secs_f64();
    let stopped = recorder.stop();
    live.ended.store(true, Ordering::SeqCst);
    drop(awake);

    let transcriber = lock(&live.transcriber).take();
    // Counted from here on: until the slot frees up nobody quits, and until the copy is made nobody deletes the meeting.
    let counted = jobs::Counted::new(app);
    let saved = state.edit(app, &id, |m| {
        m.duration_sec = *stopped.as_ref().unwrap_or(&elapsed);
        m.status = MeetingStatus::Transcribing;
    });
    if let Err(e) = &stopped {
        report("recorder stop", e);
    }
    jobs::spawn_transcript(app.clone(), id.clone(), transcriber, recap, move || watch.seconds());
    let copying = app.clone();
    // On its own: a slow disk must not hold up the recap.
    thread::spawn(move || {
        export::save_recording(&copying, &id);
        drop(counted);
    });
    set_slot(&state, Slot::Idle);
    saved
}

/// Stops and moves the recording to the Trash.
pub fn discard(app: &AppHandle) -> Result<()> {
    let state = state::get(app);
    let active = take(&state, None).ok_or_else(|| anyhow!(tr!("Nothing is being recorded.", "Không có buổi ghi nào đang chạy.")))?;
    let Active { id, recorder, live, awake, .. } = active;
    live.discarded.store(true, Ordering::SeqCst);
    if let Err(e) = recorder.stop() {
        report("recorder stop", e);
    }
    live.ended.store(true, Ordering::SeqCst);
    drop(awake);
    drop(lock(&live.transcriber).take());
    let result = state.store.dir(&id).and_then(|dir| state::trash(&dir));
    set_slot(&state, Slot::Idle);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_that_never_started_keeps_its_capture_log() {
        let data = std::env::temp_dir().join(format!("recap-unstarted-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        for log in [Some("no encoder"), None] {
            let dir = data.join("meetings/a");
            std::fs::create_dir_all(dir.join("shots")).unwrap();
            if let Some(text) = log {
                std::fs::write(dir.join("capture.log"), text).unwrap();
            }
            drop_unstarted(&dir, &data);
            assert!(!dir.exists());
            // A failure without a log leaves the earlier one.
            assert_eq!(std::fs::read_to_string(data.join("logs/capture-last.log")).unwrap(), "no encoder");
        }
        std::fs::remove_dir_all(data).unwrap();
    }
}
