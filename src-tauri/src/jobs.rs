//! Background work after a recording: finishing the transcript, and Claude runs (recap and chat).
use crate::logic::{chat_outcome, is_processing, recap_outcome};
use crate::state::{self, emit, lock};
use anyhow::{Context, Result, bail};
use recap_claude::Cancel;
use recap_core::asr::Transcriber;
use recap_core::model::{ChatMessage, MeetingStatus};
use serde_json::json;
use std::thread;
use tauri::AppHandle;

/// Lowers the count even if the job panics: quitting waits for it.
struct Counted(AppHandle);

impl Drop for Counted {
    fn drop(&mut self) {
        let state = state::get(&self.0);
        *lock(&state.transcribing) -= 1;
        state.changed.notify_all();
    }
}

pub fn spawn_transcript(app: AppHandle, id: String, transcriber: Option<Transcriber>, recap: bool) {
    thread::spawn(move || {
        let counted = Counted(app.clone());
        let has_text = finish_transcript(&app, &id, transcriber);
        // Claim the recap before this job stops counting, so the meeting is never left looking idle.
        let claimed = match has_text {
            Ok(true) if recap => Some(begin_recap(&app, &id)),
            Ok(true) => None,
            Ok(false) => Some(state::get(&app).edit(&app, &id, |m| m.status = MeetingStatus::Ready).map(|_| None)),
            Err(e) => Some(fail(&app, &id, format!("{e:#}")).map(|_| None)),
        };
        drop(counted);
        match claimed {
            Some(Ok(Some(cancel))) => run_claimed_recap(&app, &id, &cancel),
            Some(Err(e)) => eprintln!("after transcript: {e:#}"),
            _ => {}
        }
    });
}

/// Returns whether anything was said.
fn finish_transcript(app: &AppHandle, id: &str, transcriber: Option<Transcriber>) -> Result<bool> {
    let state = state::get(app);
    // A failure here still leaves the sentences saved while recording.
    let finished = transcriber.map_or(Ok(()), Transcriber::finish);
    state.store.finalize_transcript(id).context("Không lưu được lời thoại")?;
    let has_text = !state.store.detail(id, false)?.segments.is_empty();
    match finished {
        Err(e) if !has_text => Err(e.context("Không chép được lời")),
        Err(e) => {
            eprintln!("transcriber finish: {e:#}");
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

/// Writes the recap again from the transcript. Returns once it has started.
pub fn run_recap(app: &AppHandle, id: &str) -> Result<()> {
    let state = state::get(app);
    let detail = state.store.detail(id, false).context("Không đọc được buổi họp")?;
    if is_processing(detail.meeting.status) && detail.meeting.status != MeetingStatus::Recapping {
        bail!("Buổi họp này đang được ghi hoặc chép lời.");
    }
    if detail.segments.is_empty() {
        bail!("Buổi họp này chưa có lời thoại.");
    }
    if let Some(cancel) = begin_recap(app, id)? {
        let (app, id) = (app.clone(), id.to_string());
        thread::spawn(move || run_claimed_recap(&app, &id, &cancel));
    }
    Ok(())
}

fn delta(app: &AppHandle, id: &str, kind: &str, text: &str) {
    emit(app, "claude:delta", json!({ "meetingId": id, "kind": kind, "text": text }));
}

fn done(app: &AppHandle, id: &str, kind: &str, error: Option<&str>) {
    emit(app, "claude:done", json!({ "meetingId": id, "kind": kind, "error": error }));
}

fn run_claimed_recap(app: &AppHandle, id: &str, cancel: &Cancel) {
    let state = state::get(app);
    let glossary = state.store.settings().glossary;
    let dir = state.store.dir(id);
    let had_recap = dir.as_ref().is_ok_and(|d| d.join("recap.md").is_file());
    let result = dir.and_then(|dir| {
        recap_claude::recap(&dir, &glossary, cancel, &mut |text| delta(app, id, "recap", text))?;
        Ok(dir)
    });
    let stopped = state.release(id);
    let failure = result.as_ref().err().map(|e| format!("{e:#}"));
    let (status, error) = recap_outcome(failure, stopped, had_recap);
    let saved = state.edit(app, id, |m| {
        m.status = status;
        m.error = error.clone();
        if let Ok(dir) = &result {
            state.retitle(dir, m);
        }
    });
    if let Err(e) = saved {
        eprintln!("save recap result: {e:#}");
    }
    let stop_note = (stopped && result.is_err()).then_some("Đã dừng theo yêu cầu");
    done(app, id, "recap", error.as_deref().or(stop_note));
}

fn message(role: &str, text: String) -> ChatMessage {
    ChatMessage { role: role.into(), text, at: chrono::Local::now().to_rfc3339() }
}

/// Saves the question and returns; the answer arrives through events.
pub fn send_chat(app: &AppHandle, id: &str, text: String) -> Result<()> {
    let state = state::get(app);
    if text.trim().is_empty() {
        bail!("Tin nhắn đang trống.");
    }
    if is_processing(state.store.get(id).context("Không đọc được buổi họp")?.status) {
        bail!("Hãy đợi biên bản viết xong rồi hỏi Claude.");
    }
    let cancel = state.claim(id)?;
    if let Err(e) = state.store.append_chat(id, &message("user", text.clone())) {
        state.release(id);
        return Err(e.context("Không lưu được tin nhắn"));
    }
    let (app, id) = (app.clone(), id.to_string());
    thread::spawn(move || {
        let state = state::get(&app);
        let mut partial = String::new();
        let result = state.store.dir(&id).and_then(|dir| {
            recap_claude::chat(&dir, &text, &cancel, &mut |piece| {
                partial.push_str(piece);
                delta(&app, &id, "chat", piece);
            })
        });
        // Saved before the run is released, so the next question cannot slip in ahead of this answer.
        let stopped = state.stopped(&id);
        let (answer, mut error) = chat_outcome(result.map_err(|e| format!("{e:#}")), stopped, partial);
        if let Some(answer) = answer
            && let Err(e) = state.store.append_chat(&id, &message("assistant", answer))
        {
            error = Some(format!("Không lưu được câu trả lời: {e:#}"));
        }
        state.release(&id);
        done(&app, &id, "chat", error.as_deref());
        // Claude may have edited the recap, including its title, even when the run failed halfway.
        if let Ok(dir) = state.store.dir(&id) {
            if let Err(e) = state.edit(&app, &id, |m| state.retitle(&dir, m)) {
                eprintln!("after chat: {e:#}");
            }
        }
    });
    Ok(())
}
