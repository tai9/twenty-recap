//! Runs the Claude Code CLI installed on this machine, confined to one meeting folder.
mod cli;
mod prompt;

use anyhow::{Context, Result, anyhow, bail};
use cli::RunError;
use std::fs;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaudeState {
    Ready,
    Missing,
    LoggedOut,
}

/// Blocking: finds the CLI (apps started from Finder have a bare PATH) and asks for the login state.
pub fn state() -> ClaudeState {
    let Some(bin) = cli::find() else { return ClaudeState::Missing };
    // Logged out exits non-zero but still prints the JSON, so only the output matters.
    let Ok(output) = cli::command(&bin).args(["auth", "status"]).current_dir(std::env::temp_dir()).output() else {
        return ClaudeState::Missing;
    };
    let status: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
    if status["loggedIn"].as_bool() == Some(true) { ClaudeState::Ready } else { ClaudeState::LoggedOut }
}

/// The CLI this crate runs, for starting it elsewhere.
pub fn cli_path() -> Option<std::path::PathBuf> {
    cli::find()
}

/// Handle to stop a run from another thread.
#[derive(Clone, Default)]
pub struct Cancel {
    cancelled: Arc<AtomicBool>,
}
impl Cancel {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

/// Blocking. Reads transcript.md and shots/, writes recap.md. `on_text` gets streamed text.
/// Starts a new Claude session and remembers its id in the folder for `chat`.
pub fn recap(dir: &Path, glossary: &str, cancel: &Cancel, on_text: &mut dyn FnMut(&str)) -> Result<()> {
    if !dir.join("transcript.md").is_file() {
        bail!("Buổi họp này chưa có transcript.md.");
    }
    let path = dir.join("recap.md");
    let before = snapshot(&path);
    let session = new_session_id();
    let run = cli::run(dir, &["--session-id", &session], &prompt::recap(dir, glossary), cancel, on_text);
    let after = snapshot(&path);
    let written = after != before && after.as_ref().is_some_and(|(_, text)| !text.trim_ascii().is_empty());

    let failure = match run {
        Ok(done) if written => return save_session(dir, done.session_id.as_deref().unwrap_or(&session)),
        Ok(done) => anyhow!("Claude chạy xong nhưng không ghi được recap.md. {}", cli::short(&done.text)),
        Err(error) => error.into_user_error(),
    };
    // A half-finished rewrite must not replace the recap the user already had.
    if let Some((_, old)) = before
        && after.is_none_or(|(_, new)| new != old)
    {
        fs::write(&path, old).context("Không khôi phục được biên bản cũ")?;
    }
    Err(failure)
}

/// Blocking. Answers a question or edits recap.md; returns the full answer. Errors are Vietnamese, for the user.
pub fn chat(dir: &Path, text: &str, cancel: &Cancel, on_text: &mut dyn FnMut(&str)) -> Result<String> {
    if let Some(id) = load_session(dir) {
        match cli::run(dir, &["--resume", &id], &prompt::chat(text), cancel, on_text) {
            Err(RunError::Failed { session_lost: true, .. }) => {}
            run => return finish_chat(dir, &id, run),
        }
    }
    let id = new_session_id();
    let run = cli::run(dir, &["--session-id", &id], &prompt::chat_in_new_session(text), cancel, on_text);
    finish_chat(dir, &id, run)
}

fn finish_chat(dir: &Path, id: &str, run: Result<cli::Done, RunError>) -> Result<String> {
    let done = run.map_err(RunError::into_user_error)?;
    save_session(dir, done.session_id.as_deref().unwrap_or(id))?;
    Ok(done.text)
}

fn snapshot(path: &Path) -> Option<(SystemTime, Vec<u8>)> {
    Some((fs::metadata(path).ok()?.modified().ok()?, fs::read(path).ok()?))
}

fn load_session(dir: &Path) -> Option<String> {
    let json: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("claude.json")).ok()?).ok()?;
    json["sessionId"].as_str().map(str::to_owned)
}

fn save_session(dir: &Path, id: &str) -> Result<()> {
    let json = serde_json::json!({ "sessionId": id }).to_string();
    fs::write(dir.join("claude.json"), json).context("Không lưu được claude.json")
}

/// A random UUID v4; `RandomState` is randomly keyed, which is enough for a session name.
fn new_session_id() -> String {
    let random = || RandomState::new().build_hasher().finish();
    let (a, b) = (random(), random());
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xffff,
        a & 0x0fff,
        0x8000 | ((b >> 48) & 0x3fff),
        b & 0xffff_ffff_ffff
    )
}

#[cfg(all(test, unix))]
mod tests;
