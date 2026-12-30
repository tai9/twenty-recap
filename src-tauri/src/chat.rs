//! The in-app chat: one full Claude Code turn at a time per meeting, with its steps and requests kept for the UI.
use crate::applog::report;
use crate::files;
use crate::logic::{chat_outcome, claude_run, is_processing, model_alias, permission_mode};
use crate::state::{self, App, emit, lock};
use crate::stopwatch::Stopwatch;
use anyhow::{Context, Result, anyhow, bail};
use recap_claude::{Answer, Control, Event, Request, Turn};
use recap_core::model::{ChatMessage, ChatMode, ChatModel, ChatStep, Meeting, Settings, StepStatus};
use recap_lang::{Lang, tr, trf};
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use std::thread;
use tauri::AppHandle;

#[derive(Deserialize)]
pub struct Options {
    model: ChatModel,
    mode: ChatMode,
    #[serde(default)]
    attachments: Vec<PathBuf>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Allow,
    Always,
    Deny,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Reply {
    Permission { decision: Decision },
    Question { answers: BTreeMap<String, String> },
}

/// The running turn of a meeting, so a page opened halfway can show it.
pub struct Live {
    answers: Sender<(String, Answer)>,
    pub requests: Vec<Request>,
    pub steps: Vec<ChatStep>,
    pub text: String,
    /// Paused while Claude waits for the user.
    watch: Stopwatch,
}

fn message(role: &str, text: String) -> ChatMessage {
    ChatMessage { role: role.into(), text, at: chrono::Local::now().to_rfc3339(), ..Default::default() }
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Saves the message and returns; the answer arrives through events.
pub fn send(app: &AppHandle, id: &str, text: String, options: Options) -> Result<()> {
    let state = state::get(app);
    if text.trim().is_empty() && options.attachments.is_empty() {
        bail!(tr!("The message is empty.", "Tin nhắn đang trống."));
    }
    let meeting = state.store.get(id).context(tr!("Could not read this meeting", "Không đọc được buổi họp"))?;
    if is_processing(meeting.status) {
        bail!(tr!("Wait until the recap is written, then ask Claude.", "Hãy đợi biên bản viết xong rồi hỏi Claude."));
    }
    let dir = state.store.dir(id)?;
    let cancel = state.claim(id)?;
    let prepared = (|| {
        let attached: Vec<PathBuf> =
            options.attachments.iter().map(|path| files::stage(&dir, path)).collect::<Result<_>>()?;
        let choices = |s: &mut Settings| (s.chat_model, s.chat_mode) = (options.model, options.mode);
        // Not remembering the choice must not hold up the question.
        if let Err(e) = state.store.update_settings(choices) {
            report("remember the chat options", e);
        }
        let mut asked = message("user", text.clone());
        asked.attachments = attached.iter().map(|p| file_name(p)).collect();
        state.store.append_chat(id, &asked).context(tr!("Could not save the message", "Không lưu được tin nhắn"))?;
        anyhow::Ok(asked.attachments)
    })();
    let attached = match prepared {
        Ok(a) => a,
        Err(e) => {
            state.release(id);
            return Err(e);
        }
    };
    let mut prompt = text;
    if !attached.is_empty() {
        prompt += tr!("\n\nAttached files (paths in the meeting folder):", "\n\nTệp đính kèm (đường dẫn trong thư mục buổi họp):");
        for name in &attached {
            prompt += &format!("\n- attachments/{name}");
        }
    }

    let (sender, answers) = std::sync::mpsc::channel();
    let live = Live { answers: sender, requests: Vec::new(), steps: Vec::new(), text: String::new(), watch: Stopwatch::start() };
    lock(&state.live).insert(id.to_string(), live);
    let control = Control { cancel, allowed: lock(&state.allowed).entry(id.to_string()).or_default().clone() };
    let app = app.clone();
    let (model, mode) = (model_alias(options.model), permission_mode(options.mode));
    thread::spawn(move || {
        let turn = Turn { text: &prompt, model, mode };
        run(&app, &meeting, &dir, &turn, &control, &answers);
    });
    Ok(())
}

fn run(app: &AppHandle, meeting: &Meeting, dir: &Path, turn: &Turn, control: &Control, answers: &Receiver<(String, Answer)>) {
    let (state, id) = (state::get(app), meeting.id.as_str());
    let language = Lang::from_locale(&meeting.language);
    let recap = std::fs::read(dir.join("recap.md")).ok();
    let before = files::snapshot(dir);
    let result = recap_claude::chat(dir, language, meeting.imported_at.is_some(), turn, control, answers, &mut |event| on_event(app, &state, id, event));

    let live = lock(&state.live).remove(id);
    let seconds = live.as_ref().map(|l| l.watch.seconds());
    let (requests, mut steps, mut text) = live.map(|l| (l.requests, l.steps, l.text)).unwrap_or_default();
    for request in requests {
        closed(app, id, request.id());
    }
    // A step still running was cut off.
    for step in steps.iter_mut().filter(|s| s.status == StepStatus::Running) {
        step.status = StepStatus::Error;
        emit(app, "chat:step", json!({ "meetingId": id, "step": step }));
    }
    let (failure, measured) = match result {
        Ok((answer, run)) => {
            text = answer;
            (None, seconds.map(|s| claude_run(s, run)))
        }
        Err(e) => (Some(format!("{e:#}")), None),
    };
    let files = files::changed(&before, dir);
    let answered = !text.trim().is_empty() || !steps.is_empty() || !files.is_empty();
    if let Some(e) = failure.as_ref().filter(|_| !state.stopped(id)) {
        report("chat failed", e);
    }
    // Saved before the run is released, so the next question cannot slip in ahead of this answer.
    let (keep, mut error) = chat_outcome(failure, state.stopped(id), answered);
    if keep {
        let mut reply = message("assistant", text);
        (reply.steps, reply.files, reply.run) = (steps, files, measured);
        if let Err(e) = state.store.append_chat(id, &reply) {
            error = Some(trf!("Could not save the answer: {e:#}", "Không lưu được câu trả lời: {e:#}"));
        }
    }
    let rewritten = std::fs::read(dir.join("recap.md")).ok().is_some_and(|now| recap.as_ref() != Some(&now));
    state.finish(app, id);
    emit(app, "claude:done", json!({ "meetingId": id, "kind": "chat", "error": error }));
    // Claude may have edited the recap, including its title, even when the turn failed halfway.
    if let Err(e) = state.refresh(app, id, rewritten) {
        report("after chat", e);
    }
}

fn closed(app: &AppHandle, id: &str, request_id: &str) {
    emit(app, "chat:request-closed", json!({ "meetingId": id, "requestId": request_id }));
}

fn on_event(app: &AppHandle, state: &App, id: &str, event: Event) {
    let mut chats = lock(&state.live);
    let Some(live) = chats.get_mut(id) else { return };
    match event {
        Event::Text(text) => {
            live.text.push_str(&text);
            drop(chats);
            emit(app, "claude:delta", json!({ "meetingId": id, "kind": "chat", "text": text }));
        }
        Event::Step(step) => {
            let step = ChatStep {
                id: step.id,
                label: step.label,
                detail: step.detail,
                status: match step.status {
                    recap_claude::StepStatus::Running => StepStatus::Running,
                    recap_claude::StepStatus::Ok => StepStatus::Ok,
                    recap_claude::StepStatus::Error => StepStatus::Error,
                },
            };
            match live.steps.iter_mut().find(|s| s.id == step.id) {
                Some(old) => *old = step.clone(),
                None => live.steps.push(step.clone()),
            }
            drop(chats);
            emit(app, "chat:step", json!({ "meetingId": id, "step": step }));
        }
        Event::Ask(request) => {
            live.requests.push(request.clone());
            live.watch.pause();
            drop(chats);
            emit(app, "chat:request", json!({ "meetingId": id, "request": request }));
        }
        Event::Closed(request_id) => {
            live.requests.retain(|r| r.id() != request_id);
            if live.requests.is_empty() {
                live.watch.go_on();
            }
            drop(chats);
            closed(app, id, &request_id);
        }
    }
}

pub fn answer(state: &App, id: &str, request_id: &str, reply: Reply) -> Result<()> {
    let chats = lock(&state.live);
    let gone = || anyhow!(tr!("This request is no longer waiting for an answer.", "Yêu cầu này không còn chờ trả lời."));
    let live = chats.get(id).ok_or_else(gone)?;
    let request = live.requests.iter().find(|r| r.id() == request_id).ok_or_else(gone)?;
    let answer = match (request, reply) {
        (Request::Permission { .. }, Reply::Permission { decision }) => match decision {
            Decision::Allow => Answer::Allow,
            Decision::Always => Answer::Always,
            Decision::Deny => Answer::Deny,
        },
        (Request::Question { .. }, Reply::Question { answers }) => Answer::Questions(answers),
        _ => bail!(tr!("That answer does not fit the request.", "Câu trả lời không khớp với yêu cầu.")),
    };
    live.answers.send((request_id.to_string(), answer)).map_err(|_| gone())
}
