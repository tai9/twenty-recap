//! Finding the CLI, starting it with a clean environment and reading its stream-json output.
use crate::Cancel;
use anyhow::anyhow;
use serde_json::Value;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

/// The permissions the CLI runs with. The transcript is other people's words, so do not widen them: Claude can
/// read inside the meeting folder and write recap.md, nothing else.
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
    "--permission-mode",
    "dontAsk",
    "--output-format",
    "stream-json",
    "--verbose",
    "--include-partial-messages",
];

pub fn find() -> Option<PathBuf> {
    if let Some(bin) = std::env::var_os("CLAUDE_BIN").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(bin)).filter(|p| p.is_file());
    }
    let names: &[&str] = if cfg!(windows) { &["claude.exe", "claude.cmd"] } else { &["claude"] };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let home = var(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    if let Some(home) = &home {
        dirs.push(home.join(".local/bin"));
    }
    if cfg!(windows) {
        dirs.extend(var("APPDATA").map(|d| d.join("npm")));
        dirs.extend(var("LOCALAPPDATA").map(|d| d.join("Programs/claude")));
    } else {
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    }
    dirs.extend(home.map(|h| h.join(".claude/local")));
    dirs.iter().flat_map(|dir| names.iter().map(move |name| dir.join(name))).find(|p| p.is_file())
}

/// The app may have been opened from inside Claude Code, and an API key would bypass the user's subscription.
pub fn command(bin: &Path) -> Command {
    let mut command = Command::new(bin);
    for (key, _) in std::env::vars_os() {
        let name = key.to_string_lossy().to_uppercase();
        let inherited = name.starts_with("CLAUDE") && name != "CLAUDE_CONFIG_DIR";
        if inherited || name == "ANTHROPIC_API_KEY" || name == "ANTHROPIC_AUTH_TOKEN" {
            command.env_remove(key);
        }
    }
    // An npm-installed CLI needs `node`, which usually sits next to it and not on a Finder app's PATH.
    let path = std::env::var_os("PATH").unwrap_or_default();
    let beside = bin.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf);
    let dirs = beside.into_iter().chain(std::env::split_paths(&path));
    command.env("PATH", std::env::join_paths(dirs).unwrap_or_else(|_| OsString::from(&path)));
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // CREATE_NO_WINDOW
    command
}

pub struct Done {
    pub text: String,
    pub session_id: Option<String>,
}

pub enum RunError {
    Cancelled,
    Failed { message: String, session_lost: bool },
}

impl RunError {
    pub fn into_user_error(self) -> anyhow::Error {
        match self {
            RunError::Cancelled => anyhow!("Đã dừng"),
            RunError::Failed { message, .. } => anyhow!(message),
        }
    }
}

fn failed(message: impl Into<String>) -> RunError {
    RunError::Failed { message: message.into(), session_lost: false }
}

/// Kills the CLI however the run ends, so an early return or a panic in `on_text` leaves nothing behind.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(Some(_))) {
            return;
        }
        // claude.cmd starts node as a child of its own.
        #[cfg(windows)]
        let _ = command(Path::new("taskkill")).args(["/T", "/F", "/PID", &self.0.id().to_string()]).output();
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[derive(Default)]
struct Stream {
    text: String,
    new_block: bool,
    result: Option<Value>,
}

impl Stream {
    /// Lines we do not understand are skipped.
    fn read(&mut self, line: &[u8], on_text: &mut dyn FnMut(&str)) {
        let Ok(mut value) = serde_json::from_slice::<Value>(line) else { return };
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
            _ => {}
        }
    }
}

/// Runs one prompt in `dir`. The prompt goes through stdin: a message starting with `-` is then not read as a
/// flag, and Windows batch files cannot take multi-line arguments.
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
    let bin = find().ok_or_else(|| failed("Không tìm thấy Claude Code trên máy này. Hãy cài Claude Code rồi thử lại."))?;
    let child = command(&bin)
        .arg("-p")
        .args(FLAGS)
        .args(session)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| failed(format!("Không chạy được Claude Code ({e}).")))?;
    let mut child = Running(child);

    if let Some(mut stdin) = child.0.stdin.take() {
        let prompt = prompt.to_owned();
        std::thread::spawn(move || stdin.write_all(prompt.as_bytes()));
    }
    let (lines_tx, lines) = mpsc::channel();
    if let Some(stdout) = child.0.stdout.take() {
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
    if let Some(mut stderr) = child.0.stderr.take() {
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

    let mut stream = Stream::default();
    // Set once the answer is in or the process is gone: something may still hold the pipe open.
    let mut deadline: Option<Instant> = None;
    loop {
        if cancel.is_cancelled() {
            return Err(RunError::Cancelled);
        }
        match lines.recv_timeout(Duration::from_millis(100)) {
            Ok(line) => stream.read(&line, on_text),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if deadline.is_none() {
            if stream.result.is_some() {
                deadline = Some(Instant::now() + Duration::from_secs(10));
            } else if matches!(child.0.try_wait(), Ok(Some(_))) {
                deadline = Some(Instant::now() + Duration::from_secs(2));
            }
        }
        if deadline.is_some_and(|d| Instant::now() >= d) {
            break;
        }
    }
    let _ = errors_closed.recv_timeout(Duration::from_secs(1));
    if cancel.is_cancelled() {
        return Err(RunError::Cancelled);
    }

    let result = stream.result.unwrap_or_default();
    if result["is_error"].as_bool() == Some(false) {
        if stream.text.is_empty() {
            stream.text = result["result"].as_str().unwrap_or_default().to_owned();
            on_text(&stream.text);
        }
        return Ok(Done { text: stream.text, session_id: result["session_id"].as_str().map(str::to_owned) });
    }
    let stderr = String::from_utf8_lossy(&errors.lock().unwrap_or_else(|e| e.into_inner())).into_owned();
    let reason = result["result"]
        .as_str()
        .or_else(|| result["errors"][0].as_str())
        .or_else(|| stderr.lines().rev().find(|l| !l.trim().is_empty()))
        .or_else(|| result["subtype"].as_str())
        .unwrap_or("Claude thoát mà không trả kết quả");
    let session_lost = stream.text.is_empty()
        && (result["startup_failure_reason"] == "resume_target_not_found"
            || reason.contains("No conversation found")
            || stderr.contains("No conversation found"));
    Err(RunError::Failed { message: explain(reason), session_lost })
}

/// A Vietnamese sentence for the common failures, followed by the CLI's own reason.
fn explain(reason: &str) -> String {
    let lower = reason.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
    let summary = if has(&["/login", "not logged in", "authentication", "invalid api key", "oauth", "401"]) {
        "Claude chưa đăng nhập. Mở Claude Code và đăng nhập lại."
    } else if has(&["usage limit", "rate limit", "rate_limit", "session limit", "weekly limit", "limit reached", "hit your", "429"]) {
        "Claude đã hết hạn mức. Đợi hạn mức làm mới rồi thử lại."
    } else if has(&["enotfound", "econn", "etimedout", "eai_again", "network", "fetch failed", "connection", "unable to connect", "timed out"]) {
        "Không kết nối được tới Claude. Kiểm tra mạng rồi thử lại."
    } else if has(&["overloaded", "529"]) {
        "Máy chủ Claude đang quá tải. Thử lại sau ít phút."
    } else {
        "Claude báo lỗi."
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
