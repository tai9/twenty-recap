//! Finding the CLI, starting it with a clean environment and reading its stream-json output.
use crate::Cancel;
use crate::meter::{Meter, Run};
use anyhow::anyhow;
use recap_lang::{tr, trf};
use serde_json::Value;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

/// The permissions the CLI runs with. The transcript is other people's words, so do not widen them: the only
/// tools are Read, Edit and Write, inside the meeting folder.
const FLAGS: &[&str] = &[
    "--safe-mode",
    "--setting-sources",
    "",
    "--tools",
    "Read,Edit,Write",
    "--allowedTools",
    "Read(./**)",
    "Edit(./recap.md)",
    "Write(./recap.md)",
    // Claude Desktop takes over the mode of the last headless turn, and `dontAsk` there refuses everything.
    // Under `-p` this still denies reading and writing outside the meeting folder.
    "--permission-mode",
    "acceptEdits",
    // Lets Claude Desktop build its own full system prompt instead of reusing the safe-mode one.
    "--system-prompt-snapshot",
    "off",
    "--output-format",
    "stream-json",
    "--verbose",
    "--include-partial-messages",
];

/// The folders a CLI may be installed in.
#[derive(Default)]
struct Places {
    path: Vec<PathBuf>,
    home: Option<PathBuf>,
    appdata: Option<PathBuf>,
    localappdata: Option<PathBuf>,
}

/// Where to look, best first.
fn candidates(windows: bool, places: &Places) -> Vec<PathBuf> {
    let Places { path, home, appdata, localappdata } = places;
    let home_dir = |name: &str| home.as_ref().map(|h| h.join(name));
    if !windows {
        let usual = ["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from);
        let dirs = path.iter().cloned().chain(home_dir(".local/bin")).chain(usual).chain(home_dir(".claude/local"));
        return dirs.map(|dir| dir.join("claude")).collect();
    }
    // Claude Desktop puts a `Claude.exe` of its own in WindowsApps.
    let on_path = path.iter().filter(|dir| !dir.to_string_lossy().contains("WindowsApps")).cloned();
    let dirs: Vec<PathBuf> = home_dir(".local/bin")
        .into_iter()
        .chain(on_path)
        .chain(appdata.as_ref().map(|d| d.join("npm")))
        .chain(localappdata.as_ref().map(|d| d.join("Programs/claude")))
        .chain(home_dir(".claude/local"))
        .collect();
    // Real executables first, also the one inside an npm install: a batch file needs cmd.exe to run.
    let executables = dirs.iter().flat_map(|dir| {
        [dir.join("claude.exe"), dir.join("node_modules/@anthropic-ai/claude-code/bin/claude.exe")]
    });
    executables.chain(dirs.iter().map(|dir| dir.join("claude.cmd"))).collect()
}

/// Variables the CLI must not inherit; names are compared without case, as Windows does.
fn is_inherited(name: &str, windows: bool) -> bool {
    let name = name.to_uppercase();
    // Where the user says Git Bash is; Claude Code on Windows needs it to use Bash.
    let settings = name == "CLAUDE_CONFIG_DIR" || (windows && name == "CLAUDE_CODE_GIT_BASH_PATH");
    (name.starts_with("CLAUDE") && !settings) || name == "ANTHROPIC_API_KEY" || name == "ANTHROPIC_AUTH_TOKEN"
}

pub fn find() -> Option<PathBuf> {
    if let Some(bin) = std::env::var_os("CLAUDE_BIN").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(bin)).filter(|p| p.is_file());
    }
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let places = Places {
        path: std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default(),
        home: var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }),
        appdata: var("APPDATA"),
        localappdata: var("LOCALAPPDATA"),
    };
    candidates(cfg!(windows), &places).into_iter().find(|p| p.is_file())
}

/// The app may have been opened from inside Claude Code, and an API key would bypass the user's subscription.
/// No console window appears on Windows. A `.cmd` file is run by std, which escapes the arguments for cmd.exe.
pub fn command(bin: &Path) -> Command {
    let mut command = Command::new(bin);
    clean_env(&mut command, bin, cfg!(windows));
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // CREATE_NO_WINDOW
    command
}

/// Keeps cmd.exe, which runs claude.cmd and Claude's own commands, from starting a program found in the meeting
/// folder.
const NO_CWD_SEARCH: (&str, &str) = ("NoDefaultCurrentDirectoryInExePath", "1");

/// The environment of the hidden console.
#[cfg_attr(not(windows), allow(dead_code))]
fn console_env(vars: impl Iterator<Item = (OsString, OsString)>) -> impl Iterator<Item = (OsString, OsString)> {
    let ours = (NO_CWD_SEARCH.0.into(), NO_CWD_SEARCH.1.into());
    vars.filter(|(key, _)| !is_inherited(&key.to_string_lossy(), true)).chain([ours])
}

fn clean_env(command: &mut Command, bin: &Path, windows: bool) {
    if windows {
        command.env(NO_CWD_SEARCH.0, NO_CWD_SEARCH.1);
    }
    for (key, _) in std::env::vars_os() {
        if is_inherited(&key.to_string_lossy(), cfg!(windows)) {
            command.env_remove(key);
        }
    }
    // An npm-installed CLI needs `node`, which usually sits next to it and not on a Finder app's PATH.
    let path = std::env::var_os("PATH").unwrap_or_default();
    let beside = bin.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf);
    let usual = if cfg!(unix) { &["/opt/homebrew/bin", "/usr/local/bin"][..] } else { &[] };
    let dirs = beside.into_iter().chain(std::env::split_paths(&path)).chain(usual.iter().map(PathBuf::from));
    command.env("PATH", std::env::join_paths(dirs).unwrap_or_else(|_| OsString::from(&path)));
}

/// `--desktop` insists on a terminal, so it gets a console of its own that stays hidden.
#[cfg(windows)]
pub fn open_desktop(bin: &Path, dir: &Path, session: &str, timeout: Duration) -> anyhow::Result<()> {
    // A batch file cannot be started without cmd.exe; the link is the way then.
    if !bin.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        return Err(anyhow!(tr!("This version of Claude Code cannot open the session in Claude Desktop.", "Claude Code bản này không mở được phiên trong Claude Desktop.")));
    }
    let env = console_env(std::env::vars_os());
    let resume = format!("--resume={session}");
    match crate::windows::run_in_hidden_console(bin, &["--desktop", &resume], dir, env, timeout) {
        Ok(Some(true)) => Ok(()),
        Ok(Some(false)) => Err(anyhow!(tr!("Claude Code could not open the session in Claude Desktop.", "Claude Code không mở được phiên trong Claude Desktop."))),
        Ok(None) => Err(anyhow!(tr!("Claude Desktop did not respond.", "Claude Desktop không phản hồi."))),
        Err(e) => Err(anyhow!(trf!("Could not run Claude Code ({e}).", "Không chạy được Claude Code ({e})."))),
    }
}

/// `--desktop` insists on a terminal, so it runs under `script`, which provides one.
#[cfg(not(windows))]
pub fn open_desktop(bin: &Path, dir: &Path, session: &str, timeout: Duration) -> anyhow::Result<()> {
    let mut script = Command::new("/usr/bin/script");
    clean_env(&mut script, bin, cfg!(windows));
    let child = script
        .args(["-q", "/dev/null"])
        .arg(bin)
        .args(["--desktop", &format!("--resume={session}")])
        .current_dir(dir)
        .env("TERM", "xterm-256color")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| anyhow!(trf!("Could not run Claude Code ({e}).", "Không chạy được Claude Code ({e}).")))?;
    let mut child = Running::new(child, false, true);
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        match child.child.try_wait()? {
            Some(status) if status.success() => return Ok(()),
            Some(_) => return Err(anyhow!(tr!("Claude Code could not open the session in Claude Desktop.", "Claude Code không mở được phiên trong Claude Desktop."))),
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    Err(anyhow!(tr!("Claude Desktop did not respond.", "Claude Desktop không phản hồi.")))
}

/// Whether the file is a CLI that starts; a cut off install is not. Blocking.
pub fn runs(bin: &Path, cwd: &Path) -> bool {
    command(bin).arg("--version").current_dir(cwd).output().is_ok_and(|o| o.status.success())
}

/// Asks the CLI. Blocking.
pub fn logged_in(bin: &Path, cwd: &Path) -> bool {
    // Logged out exits non-zero but still prints the JSON, so only the output matters.
    let output = command(bin).args(["auth", "status"]).current_dir(cwd).output();
    let status: Value = output.ok().and_then(|o| serde_json::from_slice(&o.stdout).ok()).unwrap_or_default();
    status["loggedIn"].as_bool() == Some(true)
}

pub struct Done {
    pub text: String,
    pub session_id: Option<String>,
    meter: Meter,
    result: Value,
    /// The CLI said that it does not know the effort, and went on without.
    pub effort_ignored: bool,
}

impl Done {
    /// `record`: Claude Code's own record of the session.
    pub fn run(self, record: Option<&Path>) -> Run {
        self.meter.finish(&self.result, record)
    }
}

pub enum RunError {
    Cancelled,
    Failed { message: String, session_lost: bool, refused: Option<Refused> },
}

/// What stood in the way of the model or effort that was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The CLI is too old for the flag.
    Flag,
    Model,
    Effort,
}

/// Nothing but a plain no to the flags counts: a limit, the network or the sign-in would stop the next run just the same.
fn refused(result: &Value, no_such_model: bool, stderr: &str) -> Option<Refused> {
    if result.is_null() {
        // "error: unknown option '--effort'"
        let flag = |l: &str| l.starts_with("error:") && (l.contains("--model") || l.contains("--effort"));
        return stderr.lines().any(flag).then_some(Refused::Flag);
    }
    let text = result["result"].as_str().unwrap_or_default().to_lowercase();
    let no_access = ["issue with the selected model", "to enable this model"].iter().any(|t| text.contains(t))
        || text.contains("is not available with the") && text.contains("plan");
    if no_such_model || no_access {
        return Some(Refused::Model);
    }
    (result["api_error_status"] == 400 && text.contains("effort")).then_some(Refused::Effort)
}

impl RunError {
    pub fn into_user_error(self) -> anyhow::Error {
        match self {
            RunError::Cancelled => anyhow!(tr!("Stopped", "Đã dừng")),
            RunError::Failed { message, .. } => anyhow!(message),
        }
    }
}

fn failed(message: impl Into<String>) -> RunError {
    RunError::Failed { message: message.into(), session_lost: false, refused: None }
}

/// Kills the CLI however the run ends, so an early return or a panic in a callback leaves nothing behind. What a
/// CLI that ended by itself left open, such as a browser or a spreadsheet, stays open.
pub(crate) struct Running {
    pub(crate) child: Child,
    /// The child leads a process group of its own, which ends with it.
    #[cfg(unix)]
    group: bool,
    /// Everything the CLI starts, such as node behind claude.cmd. It ends them if the app dies mid-run.
    #[cfg(windows)]
    job: Option<crate::windows::Job>,
}

impl Running {
    /// `tree`: whether stopping the child also stops everything it started.
    pub(crate) fn new(
        child: Child,
        #[cfg_attr(not(unix), allow(unused_variables))] group: bool,
        #[cfg_attr(not(windows), allow(unused_variables))] tree: bool,
    ) -> Running {
        #[cfg(windows)]
        let job = tree.then(|| {
            use std::os::windows::io::AsRawHandle;
            let held = crate::windows::Job::new(true).and_then(|job| job.assign(child.as_raw_handle()).map(|()| job));
            held.map_err(|e| eprintln!("job object: {e}")).ok()
        }).flatten();
        Running {
            child,
            #[cfg(unix)]
            group,
            #[cfg(windows)]
            job,
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(Some(_))) {
            #[cfg(windows)]
            if let Some(job) = &self.job {
                job.release();
            }
            return;
        }
        // Cancelled or out of time.
        #[cfg(windows)]
        if let Some(job) = &self.job {
            job.kill();
        }
        // Asked first, so it can stop the commands its tools started.
        #[cfg(unix)]
        let target = if self.group { format!("-{}", self.child.id()) } else { self.child.id().to_string() };
        #[cfg(unix)]
        if Command::new("/bin/kill").args(["-TERM", "--", &target]).status().is_ok_and(|s| s.success()) {
            let deadline = Instant::now() + Duration::from_secs(2);
            while Instant::now() < deadline {
                if matches!(self.child.try_wait(), Ok(Some(_))) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Default)]
pub struct Stream {
    pub text: String,
    new_block: bool,
    pub result: Option<Value>,
    meter: Meter,
    no_such_model: bool,
}

impl Stream {
    /// Takes in text and the result; other messages of the main thread are handed back. Lines we do not
    /// understand are skipped.
    pub fn read(&mut self, line: &[u8], on_text: &mut dyn FnMut(&str)) -> Option<Value> {
        let Ok(mut value) = serde_json::from_slice::<Value>(line) else { return None };
        // A subagent's work is not part of the answer.
        if !value["parent_tool_use_id"].is_null() {
            return None;
        }
        match value["type"].as_str() {
            Some("stream_event") => {
                let event = &value["event"];
                if event["type"] == "content_block_start" && event["content_block"]["type"] == "text" {
                    self.new_block = true;
                } else if event["delta"]["type"] == "text_delta"
                    && let Some(delta) = event["delta"]["text"].as_str()
                {
                    // Text written before and after a tool call arrives as separate blocks.
                    if std::mem::take(&mut self.new_block) && !self.text.is_empty() {
                        self.text.push_str("\n\n");
                        on_text("\n\n");
                    }
                    self.text.push_str(delta);
                    on_text(delta);
                }
            }
            Some("result") => self.result = Some(value.take()),
            _ => {
                self.meter.message(&value);
                self.no_such_model |= value["error"] == "model_not_found";
                return Some(value);
            }
        }
        None
    }
}

/// A running CLI with its output being drained.
pub struct Process {
    child: Running,
    pub stdin: Option<ChildStdin>,
    lines: mpsc::Receiver<Vec<u8>>,
    errors: Arc<Mutex<Vec<u8>>>,
    errors_closed: mpsc::Receiver<()>,
    /// Set once the answer is in or the process is gone: something may still hold the pipe open.
    deadline: Option<Instant>,
}

impl Process {
    pub fn start(dir: &Path, args: &[&str]) -> Result<Process, RunError> {
        let bin = find().ok_or_else(|| {
            failed(tr!(
                "Claude Code was not found on this computer. Install Claude Code, then try again.",
                "Không tìm thấy Claude Code trên máy này. Hãy cài Claude Code rồi thử lại."
            ))
        })?;
        let child = command(&bin)
            .args(args)
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| failed(trf!("Could not run Claude Code ({e}).", "Không chạy được Claude Code ({e}).")))?;
        let mut child = Running::new(child, false, true);
        let stdin = child.child.stdin.take();
        let (lines_tx, lines) = mpsc::channel();
        if let Some(stdout) = child.child.stdout.take() {
            std::thread::spawn(move || {
                for line in BufReader::new(stdout).split(b'\n').map_while(Result::ok) {
                    if lines_tx.send(line).is_err() {
                        break;
                    }
                }
            });
        }
        // Drained on its own thread so a chatty stderr never blocks the CLI; only the tail is kept.
        let errors = Arc::new(Mutex::new(Vec::new()));
        let (closed_tx, errors_closed) = mpsc::channel::<()>();
        if let Some(mut stderr) = child.child.stderr.take() {
            let errors = errors.clone();
            std::thread::spawn(move || {
                let _closed = closed_tx;
                let mut chunk = [0; 4096];
                while let Ok(read @ 1..) = stderr.read(&mut chunk) {
                    let mut tail = errors.lock().unwrap_or_else(|e| e.into_inner());
                    tail.extend_from_slice(&chunk[..read]);
                    let excess = tail.len().saturating_sub(8192);
                    tail.drain(..excess);
                }
            });
        }
        Ok(Process { child, stdin, lines, errors, errors_closed, deadline: None })
    }

    /// The next line of output, waiting a moment: Ok(None) when there is none yet, Err when the run is over.
    pub fn next(&mut self, answered: bool) -> Result<Option<Vec<u8>>, ()> {
        let line = match self.lines.recv_timeout(Duration::from_millis(100)) {
            Ok(line) => Some(line),
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err(()),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
        };
        if self.deadline.is_none() {
            if answered {
                self.deadline = Some(Instant::now() + Duration::from_secs(10));
            } else if matches!(self.child.child.try_wait(), Ok(Some(_))) {
                self.deadline = Some(Instant::now() + Duration::from_secs(2));
            }
        }
        match self.deadline {
            Some(d) if line.is_none() && Instant::now() >= d => Err(()),
            _ => Ok(line),
        }
    }

    /// The answer, or why there is none.
    pub fn outcome(self, mut stream: Stream, on_text: &mut dyn FnMut(&str)) -> Result<Done, RunError> {
        let _ = self.errors_closed.recv_timeout(Duration::from_secs(1));
        let result = stream.result.unwrap_or_default();
        let stderr = String::from_utf8_lossy(&self.errors.lock().unwrap_or_else(|e| e.into_inner())).into_owned();
        if result["is_error"].as_bool() == Some(false) {
            if stream.text.is_empty() {
                stream.text = result["result"].as_str().unwrap_or_default().to_owned();
                on_text(&stream.text);
            }
            let session_id = result["session_id"].as_str().map(str::to_owned);
            return Ok(Done { text: stream.text, session_id, meter: stream.meter, result, effort_ignored: stderr.contains("Unknown --effort value") });
        }
        let reason = result["result"]
            .as_str()
            .or_else(|| result["errors"][0].as_str())
            .or_else(|| stderr.lines().rev().find(|l| !l.trim().is_empty()))
            .or_else(|| result["subtype"].as_str())
            .unwrap_or_else(|| tr!("Claude exited without returning a result", "Claude thoát mà không trả kết quả"));
        let session_lost = stream.text.is_empty()
            && (result["startup_failure_reason"] == "resume_target_not_found"
                || reason.contains("No conversation found")
                || stderr.contains("No conversation found"));
        let refused = refused(&result, stream.no_such_model, &stderr);
        Err(RunError::Failed { message: explain(reason), session_lost, refused })
    }
}

/// Writes the recap: one prompt in `dir`, locked down by `FLAGS`. The prompt goes through stdin: a message
/// starting with `-` is then not read as a flag, and Windows batch files cannot take multi-line arguments.
pub fn run(
    dir: &Path,
    session: &[&str],
    prompt: &str,
    cancel: &Cancel,
    on_text: &mut dyn FnMut(&str),
) -> Result<Done, RunError> {
    if cancel.is_cancelled() {
        return Err(RunError::Cancelled);
    }
    let args: Vec<&str> = ["-p"].iter().chain(FLAGS).chain(session).copied().collect();
    let mut process = Process::start(dir, &args)?;
    if let Some(mut stdin) = process.stdin.take() {
        let prompt = prompt.to_owned();
        std::thread::spawn(move || stdin.write_all(prompt.as_bytes()));
    }
    let mut stream = Stream::default();
    loop {
        if cancel.is_cancelled() {
            return Err(RunError::Cancelled);
        }
        match process.next(stream.result.is_some()) {
            Ok(Some(line)) => {
                stream.read(&line, on_text);
            }
            Ok(None) => {}
            Err(()) => break,
        }
    }
    let done = process.outcome(stream, on_text);
    if cancel.is_cancelled() { Err(RunError::Cancelled) } else { done }
}

/// A plain sentence for the common failures, followed by the CLI's own reason.
fn explain(reason: &str) -> String {
    let lower = reason.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
    let summary = if has(&["/login", "not logged in", "authentication", "invalid api key", "oauth", "401"]) {
        tr!("Claude is not signed in. Open Claude Code and sign in again.", "Claude chưa đăng nhập. Mở Claude Code và đăng nhập lại.")
    } else if has(&["usage limit", "rate limit", "rate_limit", "session limit", "weekly limit", "limit reached", "hit your", "429"]) {
        tr!("Claude has reached its usage limit. Wait for the limit to reset, then try again.", "Claude đã hết hạn mức. Đợi hạn mức làm mới rồi thử lại.")
    } else if has(&["enotfound", "econn", "etimedout", "eai_again", "network", "fetch failed", "connection", "unable to connect", "timed out"]) {
        tr!("Could not connect to Claude. Check your internet connection, then try again.", "Không kết nối được tới Claude. Kiểm tra mạng rồi thử lại.")
    } else if has(&["overloaded", "529"]) {
        tr!("Claude's servers are overloaded. Try again in a few minutes.", "Máy chủ Claude đang quá tải. Thử lại sau ít phút.")
    } else {
        tr!("Claude reported an error.", "Claude báo lỗi.")
    };
    format!("{summary} ({})", short(reason))
}

/// One line, at most 200 characters.
pub fn short(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(200) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places() -> Places {
        Places {
            path: vec!["sys".into(), "Local/Microsoft/WindowsApps".into(), "tools".into()],
            home: Some("home".into()),
            appdata: Some("Roaming".into()),
            localappdata: Some("Local".into()),
        }
    }

    #[test]
    fn windows_prefers_a_real_executable_over_the_npm_batch_file() {
        let found = candidates(true, &places());
        let at = |p: &str| found.iter().position(|c| c == Path::new(p)).unwrap_or_else(|| panic!("{p} not in {found:?}"));
        assert_eq!(found[0], Path::new("home/.local/bin/claude.exe"));
        assert!(at("tools/claude.exe") < at("sys/claude.cmd"));
        // The npm package ships the native binary; running it needs no cmd.exe.
        assert!(at("Roaming/npm/node_modules/@anthropic-ai/claude-code/bin/claude.exe") < at("Roaming/npm/claude.cmd"));
        // Claude Desktop registers a `Claude.exe` there, which is not the CLI.
        assert!(!found.iter().any(|c| c.to_string_lossy().contains("WindowsApps")), "{found:?}");
    }

    #[test]
    fn unix_keeps_path_first_then_the_usual_folders() {
        let found = candidates(false, &places());
        let expected: Vec<PathBuf> = ["sys", "Local/Microsoft/WindowsApps", "tools", "home/.local/bin", "/opt/homebrew/bin", "/usr/local/bin", "home/.claude/local"]
            .map(|d| Path::new(d).join("claude"))
            .into();
        assert_eq!(found, expected);
    }

    /// cmd.exe would otherwise run a program from the meeting folder, which others' words can fill.
    #[test]
    fn windows_children_never_search_their_folder_for_programs() {
        let set = |windows| {
            let mut command = Command::new("claude");
            clean_env(&mut command, Path::new("claude"), windows);
            command.get_envs().any(|(k, v)| k == "NoDefaultCurrentDirectoryInExePath" && v.is_some_and(|v| v == "1"))
        };
        assert!(set(true) && !set(false));
        let env: Vec<_> = console_env([("ANTHROPIC_API_KEY".into(), "k".into()), ("Path".into(), "p".into())].into_iter()).collect();
        assert_eq!(env, [("Path".into(), "p".into()), ("NoDefaultCurrentDirectoryInExePath".into(), "1".into())]);
    }

    #[test]
    fn claude_and_api_key_variables_are_dropped_whatever_their_case() {
        for name in ["CLAUDECODE", "claude_code_session_id", "Anthropic_Api_Key", "ANTHROPIC_AUTH_TOKEN"] {
            assert!(is_inherited(name, true) && is_inherited(name, false), "{name}");
        }
        for name in ["CLAUDE_CONFIG_DIR", "Path", "ANTHROPIC_MODEL"] {
            assert!(!is_inherited(name, true), "{name}");
        }
        // Set by the user so that Claude Code finds Git Bash on Windows.
        assert!(!is_inherited("CLAUDE_CODE_GIT_BASH_PATH", true));
        assert!(is_inherited("CLAUDE_CODE_GIT_BASH_PATH", false));
    }
}
