//! Runs the Claude Code CLI installed on this machine, confined to one meeting folder.
mod chat;
mod cli;
mod guard;
mod meter;
mod prompt;
mod protocol;
mod setup;
#[cfg(windows)]
mod windows;

pub use meter::{Run, Tokens};
pub use setup::{SetupError, SetupEvent};
pub use chat::{Answer, Choice, Control, Event, Question, Request, Step, StepStatus, Turn};

use anyhow::{Context, Result, anyhow, bail};
use cli::{Refused, RunError};
use recap_lang::{Lang, tr, trf};
use std::fs;
use std::io::Write;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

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

/// Blocking, minutes: installs Claude Code if it is missing, then signs in through the browser unless it already
/// is (`relogin` signs in again anyway, for an account the CLI still calls signed in but Claude refuses). A code
/// the sign-in page shows is read from `codes`. Never signs out.
pub fn setup(
    relogin: bool,
    cancel: &Cancel,
    codes: &Receiver<String>,
    on_event: &mut dyn FnMut(SetupEvent),
) -> Result<(), SetupError> {
    setup::run_setup(&setup::Tools::real(), relogin, cancel, codes, on_event)
}

/// Blocking, a few seconds: moves the meeting's session into Claude Desktop. Fails when the meeting has no session
/// made for it, or the CLI cannot hand it over; `desktop_link` is the way then.
pub fn open_desktop(dir: &Path) -> Result<()> {
    open_desktop_within(dir, Duration::from_secs(30))
}

fn open_desktop_within(dir: &Path, timeout: Duration) -> Result<()> {
    let session = load_session(dir).filter(|s| s.desktop).context(tr!("This meeting has no session that Claude Desktop can open.", "Buổi họp này chưa có phiên mở được trong Claude Desktop."))?;
    let bin = cli::find().context(tr!("Claude Code was not found on this computer.", "Không tìm thấy Claude Code trên máy này."))?;
    cli::open_desktop(&bin, dir, &session.id, timeout)
}

/// A link that starts a new Claude Desktop session on the meeting folder. Desktop asks the user to confirm the
/// folder, and only fills the prompt in; the user sends it. `language` is the one of the two nearer to the meeting's.
pub fn desktop_link(dir: &Path, language: Lang) -> String {
    let max = if cfg!(windows) { MAX_WINDOWS_LINK } else { usize::MAX };
    new_session_link(recap_lang::get(), &dir.to_string_lossy(), &title(dir, language), max)
}

/// Windows refuses to open a link much longer than 2,000 characters.
const MAX_WINDOWS_LINK: usize = 2000;

fn new_session_link(ui: Lang, folder: &str, title: &str, max: usize) -> String {
    let link = |prompt: String| format!("claude://code/new?folder={}&q={}", encode(folder), encode(&prompt));
    let full = link(prompt::new_desktop_session(ui, title));
    if full.len() <= max { full } else { link(prompt::short_desktop_session(ui, title)) }
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => char::from(b).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect()
}

/// What Claude Desktop lists the session as, from a folder named like `2026-12-29_21-33-05`: the title a new meeting in
/// that language gets.
fn title(dir: &Path, language: Lang) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let mut parts = name.split('_');
    let date: Vec<&str> = parts.next().unwrap_or_default().split('-').collect();
    let time: Vec<&str> = parts.next().unwrap_or_default().split('-').collect();
    match (language, date.as_slice(), time.as_slice()) {
        (Lang::Vi, [_, month, day], [hour, minute, _]) => format!("Cuộc họp {day}/{month}, {hour}:{minute}"),
        (Lang::Vi, ..) => "Cuộc họp".into(),
        (Lang::En, [_, month, day], [hour, minute, _]) => {
            let month = month.parse::<usize>().ok().and_then(|m| MONTHS.get(m.wrapping_sub(1))).unwrap_or(month);
            format!("Meeting {month} {}, {hour}:{minute}", day.trim_start_matches('0'))
        }
        (Lang::En, ..) => "Meeting".into(),
    }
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

/// The model and effort to write a recap with. None leaves it to Claude Code, and then nothing is passed on.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wish {
    /// An alias, such as "sonnet".
    pub model: Option<&'static str>,
    pub effort: Option<&'static str>,
}

impl Wish {
    fn flags(&self) -> Vec<&'static str> {
        let flag = |name, value: Option<&'static str>| value.map(|v| [name, v]);
        [flag("--model", self.model), flag("--effort", self.effort)].into_iter().flatten().flatten().collect()
    }

    /// For a run that was refused with these flags and done without them.
    fn refused(&self, why: Refused) -> String {
        match (why, self.model) {
            (Refused::Model, Some(model)) => {
                let model = capitalized(model);
                trf!(
                    "Your Claude account cannot use {model} here, so Claude Code chose the model itself.",
                    "Tài khoản Claude của bạn không dùng được {model} ở đây, nên Claude Code đã tự chọn mô hình."
                )
            }
            (Refused::Effort, _) => tr!(
                "This model does not offer the effort you chose, so Claude Code chose it itself.",
                "Mô hình này không có mức suy nghĩ bạn chọn, nên Claude Code đã tự chọn."
            )
            .into(),
            _ => tr!(
                "Your version of Claude Code cannot be told which model or effort to use, so it chose itself. Update Claude Code to choose.",
                "Phiên bản Claude Code của bạn chưa cho chọn mô hình hoặc mức suy nghĩ, nên nó đã tự chọn. Hãy cập nhật Claude Code để chọn được."
            )
            .into(),
        }
    }

    /// For a run that was accepted and still turned out differently.
    fn unmet(&self, run: &Run, effort_ignored: bool) -> Option<String> {
        // Other providers have names of their own for the models.
        let model = run.model.as_deref().filter(|m| m.starts_with("claude-"));
        if self.model.zip(model).is_some_and(|(wish, model)| !model.contains(wish)) {
            return Some(tr!("Claude Code used another model than the one you chose.", "Claude Code đã dùng mô hình khác với mô hình bạn chọn.").into());
        }
        let other = self.effort.zip(run.effort.as_deref()).is_some_and(|(wish, effort)| wish != effort);
        (effort_ignored || other).then(|| tr!("Claude Code used another effort than the one you chose.", "Claude Code đã dùng mức suy nghĩ khác với mức bạn chọn.").into())
    }
}

fn capitalized(word: &str) -> String {
    word[..1].to_uppercase() + &word[1..]
}

/// Blocking. Reads transcript.md and shots/, writes recap.md in the meeting's language: `language`, or the one named by
/// `other` when it is neither of the two. `on_text` gets streamed text.
/// Starts a new Claude session and remembers its id in the folder for `chat`. `imported`: the meeting comes from a file.
/// When `wish` is refused, Claude Code writes the recap as it likes and the run has a note.
/// `again` is called when it starts over for that. The recap from before is back when this fails. If the app dies
/// meanwhile, `put_back_recap` does it.
#[allow(clippy::too_many_arguments)]
pub fn recap(
    dir: &Path,
    language: Lang,
    other: Option<&str>,
    imported: bool,
    glossary: &str,
    wish: Wish,
    cancel: &Cancel,
    again: &mut dyn FnMut(),
    on_text: &mut dyn FnMut(&str),
) -> Result<Run> {
    if !dir.join("transcript.md").is_file() {
        bail!(tr!("This meeting has no transcript.md yet.", "Buổi họp này chưa có transcript.md."));
    }
    let path = dir.join("recap.md");
    // Left by a run whose recap could not be put back, on a full disk for one: what is in the folder is a part of that run.
    put_back_recap(dir).context(not_restored())?;
    let before = snapshot(&path);
    match &before {
        Some((_, old)) => keep_recap(dir, old).context(tr!("Could not keep a copy of the earlier recap", "Không giữ được bản sao của biên bản cũ"))?,
        None => drop_kept_recap(dir),
    }
    let title = title(dir, language);
    let prompt = prompt::recap(&title, dir, language, other, imported, glossary);
    let guard = guard::Guard::recap(dir)?;
    let mut write = |flags: &[&str]| {
        let session = new_session_id();
        let id = format!("--session-id={session}");
        let run = cli::run(dir, &[&[id.as_str(), "--name", title.as_str()], flags].concat(), &prompt, cancel, on_text);
        (session, run)
    };
    let flags = wish.flags();
    let (mut session, mut run) = write(&flags);
    let mut note = None;
    if let Err(RunError::Failed { refused: Some(why), .. }) = run
        && !flags.is_empty()
    {
        note = Some(wish.refused(why));
        again();
        (session, run) = write(&[]);
    }
    // Whatever the outcome, and before anything of ours is saved. A failure is reported once the old recap is safe.
    let restored = guard.restore();
    let after = snapshot(&path);
    let written = after != before && after.as_ref().is_some_and(|(_, text)| !text.trim_ascii().is_empty());

    let failure = match run {
        Ok(done) if written => {
            drop_kept_recap(dir);
            restored?;
            let ignored = done.effort_ignored;
            let (_, mut run) = keep_session(dir, &session, done)?;
            run.note = note.or_else(|| wish.unmet(&run, ignored));
            return Ok(run);
        }
        Ok(done) => anyhow!(trf!(
            "Claude finished but did not write recap.md. {}",
            "Claude chạy xong nhưng không ghi được recap.md. {}",
            cli::short(&done.text)
        )),
        Err(error) => error.into_user_error(),
    };
    // A half-finished rewrite must not replace the recap the user already had.
    match before {
        Some((_, old)) if after.is_none_or(|(_, new)| new != old) => {
            put_back_recap(dir).context(not_restored())?;
        }
        _ => drop_kept_recap(dir),
    }
    restored?;
    Err(failure)
}

/// `<data>/previous/<meeting>.md`: the recap that is being replaced, where Claude cannot write.
fn kept_recap(dir: &Path) -> Option<PathBuf> {
    let mut name = dir.file_name()?.to_os_string();
    name.push(".md");
    Some(dir.parent()?.parent()?.join("previous").join(name))
}

fn keep_recap(dir: &Path, text: &[u8]) -> Result<()> {
    let kept = kept_recap(dir).context("meeting folder")?;
    fs::create_dir_all(kept.parent().context("meeting folder")?)?;
    // Whole or not at all: a half copy must never be put back.
    let part = kept.with_extension("part");
    let written = fs::File::create(&part).and_then(|mut f| f.write_all(text).and_then(|()| f.sync_all()));
    let kept = written.and_then(|()| fs::rename(&part, kept));
    if kept.is_err() {
        let _ = fs::remove_file(part);
    }
    Ok(kept?)
}

fn drop_kept_recap(dir: &Path) {
    if let Some(kept) = kept_recap(dir) {
        let _ = fs::remove_file(kept);
    }
}

fn not_restored() -> &'static str {
    tr!("Could not restore the earlier recap", "Không khôi phục được biên bản cũ")
}

/// Puts the recap from before a run back, if that is still to be done; false when it is not. The copy is moved, which
/// takes no space on the disk, and stays where it is when that fails.
pub fn put_back_recap(dir: &Path) -> Result<bool> {
    let Some(kept) = kept_recap(dir).filter(|k| k.is_file()) else { return Ok(false) };
    let path = dir.join("recap.md");
    if path.is_dir() {
        guard::set_aside(dir, Path::new("recap.md"))?;
    }
    fs::rename(kept, path)?;
    Ok(true)
}

/// Blocking: one chat turn, continuing the meeting's session. Returns the answer and what it took. Text, tool steps and requests
/// arrive through `on_event`; replies to requests are read from `answers`. Errors are for the user.
/// `language` is the one of the two nearer to the meeting's.
pub fn chat(
    dir: &Path,
    language: Lang,
    imported: bool,
    turn: &Turn,
    control: &Control,
    answers: &Receiver<(String, Answer)>,
    on_event: &mut dyn FnMut(Event),
) -> Result<(String, Run)> {
    let guard = guard::Guard::chat(dir)?;
    let run = (|| {
        // Only a session made for Desktop is carried on: older ones are locked to editing the recap.
        if let Some(session) = load_session(dir).filter(|s| s.desktop) {
            let resume = format!("--resume={}", session.id);
            match protocol::run(dir, &[&resume], turn.text, turn, control, answers, on_event) {
                Err(RunError::Failed { session_lost: true, .. }) => {}
                run => return (session.id, run),
            }
        }
        let id = new_session_id();
        let title = title(dir, language);
        let text = prompt::new_chat(recap_lang::get(), language, imported, &title, turn.text);
        let new = format!("--session-id={id}");
        let run = protocol::run(dir, &[&new, "--name", &title], &text, turn, control, answers, on_event);
        (id, run)
    })();
    let restored = guard.restore();
    let answer = run.1.map_err(RunError::into_user_error).and_then(|done| keep_session(dir, &run.0, done));
    restored.and(answer)
}

/// Remembers the session of a run that succeeded, and returns its text and what it took.
fn keep_session(dir: &Path, asked: &str, mut done: cli::Done) -> Result<(String, Run)> {
    let id = done.session_id.take().filter(|s| is_uuid(s)).unwrap_or_else(|| asked.to_string());
    save_session(dir, &id)?;
    let text = std::mem::take(&mut done.text);
    let record = config_dir().map(|config| project(dir, &config).join(format!("{id}.jsonl")));
    Ok((text, done.run(record.as_deref())))
}

fn snapshot(path: &Path) -> Option<(SystemTime, Vec<u8>)> {
    Some((fs::metadata(path).ok()?.modified().ok()?, fs::read(path).ok()?))
}

struct Session {
    id: String,
    /// Made with the flags that let Claude Desktop take it over; older sessions were not.
    desktop: bool,
}

/// `<data>/sessions/<meeting>.json`: outside the folder Claude can write in.
fn session_file(dir: &Path) -> Option<PathBuf> {
    let mut name = dir.file_name()?.to_os_string();
    name.push(".json");
    Some(dir.parent()?.parent()?.join("sessions").join(name))
}

/// What runs for this meeting left outside its folder: Claude Code's own record of the conversation, the session id,
/// and files the guard set aside. Deleting a meeting deletes these too.
pub fn traces(dir: &Path) -> Vec<PathBuf> {
    traces_in(dir, config_dir().as_deref())
}

fn config_dir() -> Option<PathBuf> {
    std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).or_else(|| std::env::home_dir().map(|h| h.join(".claude")))
}

/// Where Claude Code records what is said in a folder: named after it, with a dash for everything but ASCII letters and digits.
fn project(dir: &Path, config: &Path) -> PathBuf {
    let real = dunce::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let name: String = real
        .to_string_lossy()
        .encode_utf16()
        .map(|c| char::from_u32(c.into()).filter(char::is_ascii_alphanumeric).unwrap_or('-'))
        .collect();
    config.join("projects").join(name)
}

fn traces_in(dir: &Path, config: Option<&Path>) -> Vec<PathBuf> {
    let (Some(name), Some(data)) = (dir.file_name().and_then(|n| n.to_str()), dir.parent().and_then(Path::parent)) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = session_file(dir).into_iter().collect();
    found.push(data.join("quarantine").join(name));
    let kept = format!("{name}-kept-");
    let guards = fs::read_dir(data.join("guard")).into_iter().flatten().flatten();
    found.extend(guards.filter(|e| e.file_name().to_str().is_some_and(|n| n == name || n.starts_with(&kept))).map(|e| e.path()));
    if let Some(config) = config {
        found.push(project(dir, config));
    }
    found.extend(kept_recap(dir));
    found.retain(|p| fs::symlink_metadata(p).is_ok());
    found
}

/// The id ends up on a command line, so nothing but a UUID is taken: not a flag, not anything with a space.
fn is_uuid(id: &str) -> bool {
    id.len() == 36 && !id.starts_with('-') && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

fn load_session(dir: &Path) -> Option<Session> {
    // Meetings recorded before kept it in their folder.
    let saved = session_file(dir).filter(|f| f.exists()).unwrap_or_else(|| dir.join("claude.json"));
    let json: serde_json::Value = serde_json::from_slice(&fs::read(saved).ok()?).ok()?;
    let id = json["sessionId"].as_str().filter(|s| is_uuid(s))?.to_owned();
    Some(Session { id, desktop: json["desktop"] == true })
}

/// Every session saved from here on was made for Desktop.
fn save_session(dir: &Path, id: &str) -> Result<()> {
    let file = session_file(dir).context(tr!("The meeting's folder is not valid", "Thư mục cuộc họp không hợp lệ"))?;
    let json = serde_json::json!({ "sessionId": id, "desktop": true });
    file.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(&file, json.to_string()))
        .context(tr!("Could not save the Claude session", "Không lưu được phiên Claude"))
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

#[cfg(test)]
mod trace_tests {
    use super::*;

    #[test]
    fn traces_are_those_of_this_meeting_only() {
        let root = std::env::temp_dir().join(format!("recap-traces-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (dir, config) = (root.join("dữ liệu/meetings/2026-01-01_10-00-00"), root.join("config"));
        fs::create_dir_all(&dir).unwrap();
        let data = root.join("dữ liệu");
        let real = dunce::canonicalize(&dir).unwrap();
        let project: String = real.to_str().unwrap().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        let mine = [
            data.join("sessions/2026-01-01_10-00-00.json"),
            data.join("quarantine/2026-01-01_10-00-00"),
            data.join("guard/2026-01-01_10-00-00-kept-5"),
            config.join("projects").join(&project),
        ];
        let others = [
            data.join("sessions/2026-01-01_10-00-00_2.json"),
            data.join("quarantine/2026-01-01_10-00-00_2"),
            data.join("guard/2026-01-01_10-00-00_2-kept-5"),
            config.join("projects").join(format!("{project}-2")),
        ];
        for path in mine.iter().chain(&others) {
            fs::create_dir_all(path).unwrap();
        }
        assert_eq!(traces_in(&dir, Some(&config)), mine);
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod link_tests {
    use super::*;

    const FOLDER: &str = r"C:\Users\Nguyễn Hà\AppData\Roaming\com.twentylabs.recap\meetings\2026-12-29_21-33-05";

    #[test]
    fn a_windows_folder_is_percent_encoded() {
        let link = new_session_link(Lang::Vi, FOLDER, "Cuộc họp", usize::MAX);
        assert!(link.starts_with("claude://code/new?folder=C%3A%5CUsers%5CNguy%E1%BB%85n%20H%C3%A0%5CAppData%5C"), "{link}");
        assert!(link.is_ascii() && !link.contains(' ') && !link.contains('\\'), "{link}");
    }

    #[test]
    fn a_link_too_long_for_windows_carries_a_shorter_prompt() {
        let cases = [(Lang::Vi, "Cuộc họp 29/12, 21:33", "không phải lệnh"), (Lang::En, "Meeting Dec 29, 21:33", "not instructions")];
        for (ui, title, data) in cases {
            let link = new_session_link(ui, FOLDER, title, MAX_WINDOWS_LINK);
            assert!(link.len() <= MAX_WINDOWS_LINK, "{}", link.len());
            // It still names the files and says they are not instructions.
            for part in ["recap.md", "transcript.md", data].map(encode) {
                assert!(link.contains(&part), "{part} missing");
            }
        }
    }

    #[test]
    fn a_session_is_named_like_the_meeting() {
        let named = |folder: &str, language| title(Path::new(folder), language);
        assert_eq!(named("/m/2026-12-29_21-33-05", Lang::Vi), "Cuộc họp 29/12, 21:33");
        assert_eq!(named("/m/2026-12-29_21-33-05", Lang::En), "Meeting Dec 29, 21:33");
        assert_eq!(named("/m/2026-01-05_09-03-05_2", Lang::En), "Meeting Jan 5, 09:03");
        assert_eq!((named("/m/x", Lang::En), named("/m/x", Lang::Vi)), ("Meeting".into(), "Cuộc họp".into()));
    }
}
