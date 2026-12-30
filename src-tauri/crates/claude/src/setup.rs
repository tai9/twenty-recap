//! Installs Claude Code and signs in, for someone who never opens a terminal.
use crate::Cancel;
use crate::cli::{self, Running};
use recap_lang::tr;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// Only these are opened in the browser.
const LOGIN_PAGES: [&str; 3] = ["https://claude.ai/", "https://claude.com/", "https://platform.claude.com/"];

/// What the CLI prints is only looked at; this much of its end is plenty.
const KEPT_OUTPUT: usize = 16 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetupEvent {
    Installing,
    SigningIn,
    /// The sign-in page, to open again. Never logged.
    LoginPage(String),
}

#[derive(Debug, PartialEq, Eq)]
pub enum SetupError {
    Cancelled,
    /// `message` is for the user; `detail` is safe to log.
    Failed { message: String, detail: String },
}

fn failed(message: impl Into<String>, detail: impl Into<String>) -> SetupError {
    SetupError::Failed { message: message.into(), detail: detail.into() }
}

pub(crate) struct Tools {
    pub find: fn() -> Option<PathBuf>,
    pub installer: fn() -> Command,
    pub install_timeout: Duration,
    pub login_timeout: Duration,
    /// Where the CLI runs while signing in.
    pub cwd: PathBuf,
}

impl Tools {
    pub fn real() -> Tools {
        Tools {
            find: cli::find,
            installer,
            install_timeout: Duration::from_secs(15 * 60),
            login_timeout: Duration::from_secs(10 * 60),
            cwd: std::env::temp_dir(),
        }
    }
}

pub(crate) fn run_setup(
    tools: &Tools,
    relogin: bool,
    cancel: &Cancel,
    codes: &Receiver<String>,
    on_event: &mut dyn FnMut(SetupEvent),
) -> Result<(), SetupError> {
    let bin = match (tools.find)().filter(|bin| cli::runs(bin, &tools.cwd)) {
        Some(bin) => bin,
        None => {
            on_event(SetupEvent::Installing);
            install(tools, cancel)?
        }
    };
    if !relogin && cli::logged_in(&bin, &tools.cwd) {
        return Ok(());
    }
    on_event(SetupEvent::SigningIn);
    sign_in(tools, &bin, cancel, codes, on_event)
}

/// The official installer of this system. A constant: nothing from outside goes into the command.
pub(crate) fn installer() -> Command {
    #[cfg(windows)]
    {
        let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let mut command = cli::command(&Path::new(&windows).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"));
        command.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command"]);
        command.arg("irm https://claude.ai/install.ps1 | iex");
        // Set by PowerShell 7 for itself; Windows PowerShell cannot load those modules.
        command.env_remove("PSModulePath");
        command
    }
    #[cfg(not(windows))]
    {
        let mut command = cli::command(Path::new("/bin/bash"));
        command.args(["-c", "set -o pipefail; curl -fsSL https://claude.ai/install.sh | bash"]);
        // A group of its own, so that cancelling also stops `curl` and the script.
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        command
    }
}

/// A child with all it prints, chunk by chunk: a prompt does not end its line.
fn start(mut command: Command, group: bool, tree: bool) -> Result<(Running, Option<ChildStdin>, Receiver<Vec<u8>>), SetupError> {
    let child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| failed(tr!("Could not run the installer on this computer.", "Không chạy được trình cài đặt trên máy này."), format!("spawn: {e}")))?;
    let mut child = Running::new(child, group, tree);
    let (send, output) = mpsc::channel();
    let stdout = child.child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>);
    let stderr = child.child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>);
    for mut pipe in [stdout, stderr].into_iter().flatten() {
        let send = send.clone();
        std::thread::spawn(move || {
            let mut chunk = [0; 4096];
            while let Ok(read @ 1..) = pipe.read(&mut chunk) {
                if send.send(chunk[..read].to_vec()).is_err() {
                    break;
                }
            }
        });
    }
    let stdin = child.child.stdin.take();
    Ok((child, stdin, output))
}

/// Runs until the child exits, showing `look` everything it printed so far. Returns its exit code.
fn follow(
    child: &mut Running,
    output: &Receiver<Vec<u8>>,
    cancel: &Cancel,
    timeout: Duration,
    look: &mut dyn FnMut(&str),
) -> Result<(Option<i32>, String), SetupError> {
    let started = Instant::now();
    let mut printed: Vec<u8> = Vec::new();
    // Something the child started may hold the pipes open after it is gone.
    let mut exited: Option<(Instant, Option<i32>)> = None;
    loop {
        if cancel.is_cancelled() {
            return Err(SetupError::Cancelled);
        }
        let closed = match output.recv_timeout(Duration::from_millis(100)) {
            Ok(chunk) => {
                printed.extend_from_slice(&chunk);
                printed.drain(..printed.len().saturating_sub(KEPT_OUTPUT));
                false
            }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => true,
        };
        // On every turn, also while the child is silent: that is when a typed code arrives.
        look(&String::from_utf8_lossy(&printed));
        if exited.is_none()
            && let Ok(Some(status)) = child.child.try_wait()
        {
            exited = Some((Instant::now(), status.code()));
        }
        match exited {
            Some((at, code)) if closed || at.elapsed() > Duration::from_secs(2) => {
                return Ok((code, String::from_utf8_lossy(&printed).into_owned()));
            }
            _ if started.elapsed() > timeout => return Err(failed(tr!("This took too long. Try again.", "Hết thời gian chờ. Hãy thử lại."), "timeout")),
            _ if closed => std::thread::sleep(Duration::from_millis(50)),
            _ => {}
        }
    }
}

fn install(tools: &Tools, cancel: &Cancel) -> Result<PathBuf, SetupError> {
    let (mut child, stdin, output) = start((tools.installer)(), true, true)?;
    drop(stdin);
    let (code, printed) = follow(&mut child, &output, cancel, tools.install_timeout, &mut |_| {})?;
    // Whatever it said, what counts is whether a CLI that runs is there now.
    (tools.find)().filter(|bin| cli::runs(bin, &tools.cwd)).ok_or_else(|| {
        let message = explain(&printed, tr!("Claude was not fully installed. Try again, or see \"Set it up yourself\".", "Cài Claude chưa xong. Hãy thử lại, hoặc xem mục \"Cách khác\"."));
        failed(message, format!("install: exit code {}", code.map_or("none".into(), |c| c.to_string())))
    })
}

fn sign_in(
    tools: &Tools,
    bin: &Path,
    cancel: &Cancel,
    codes: &Receiver<String>,
    on_event: &mut dyn FnMut(SetupEvent),
) -> Result<(), SetupError> {
    let mut command = cli::command(bin);
    command.args(["auth", "login"]).current_dir(&tools.cwd);
    let (mut child, mut stdin, output) = start(command, false, false)?;
    let mut page_shown = false;
    let mut look = |printed: &str| {
        if !page_shown && let Some(page) = login_page(printed) {
            page_shown = true;
            on_event(SetupEvent::LoginPage(page.to_string()));
        }
        // Codes typed so far go to the CLI, which asks for one right after the page.
        while let Ok(code) = codes.try_recv() {
            if let Some(stdin) = &mut stdin {
                let _ = writeln!(stdin, "{code}").and_then(|()| stdin.flush());
            }
        }
    };
    let outcome = follow(&mut child, &output, cancel, tools.login_timeout, &mut look);
    let (_, printed) = outcome.map_err(|e| match e {
        SetupError::Failed { .. } => failed(tr!("Signing in took too long. Try again.", "Hết thời gian đăng nhập. Hãy thử lại."), "login timeout"),
        cancelled => cancelled,
    })?;
    // The CLI's word is checked: it can exit without having signed in.
    if cli::logged_in(bin, &tools.cwd) {
        return Ok(());
    }
    // Its output holds the sign-in address, so none of it is logged.
    let lower = printed.to_lowercase();
    if lower.contains("full code") || lower.contains("invalid code") {
        return Err(failed(tr!("That code is not right. Try again, and copy the whole code from the web page.", "Mã chưa đúng. Hãy thử lại, rồi chép toàn bộ mã trên trang web."), "login: wrong code"));
    }
    Err(failed(explain(&printed, tr!("Signing in did not finish. Try again.", "Đăng nhập chưa xong. Hãy thử lại.")), "login: not signed in"))
}

/// The sign-in page in what the CLI printed, once its line is complete.
fn login_page(output: &str) -> Option<&str> {
    output.match_indices("https://").find_map(|(at, _)| {
        let rest = &output[at..];
        let end = rest.find(|c: char| c.is_whitespace() || c.is_control() || c == '"')?;
        Some(&rest[..end]).filter(|url| LOGIN_PAGES.iter().any(|page| url.starts_with(page)))
    })
}

/// What to tell the user about a failure, from what the installer or the CLI printed.
fn explain(output: &str, otherwise: &str) -> String {
    let lower = output.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
    let message = if has(&["no space left", "not enough space", "disk full"]) {
        tr!("The disk is full. Delete some files, then try again.", "Ổ đĩa đã đầy. Xoá bớt file rồi thử lại.")
    } else if has(&["unavailable in region", "not available in your region", "unsupported_country", "<!doctype", "<html"]) {
        tr!("Could not download Claude. It may not be available in your region yet, or your network is blocking claude.ai.", "Không tải được Claude. Có thể Claude chưa hỗ trợ khu vực của bạn, hoặc mạng đang chặn trang claude.ai.")
    } else if has(&[
        "could not resolve", "couldn't resolve", "could not be resolved", "failed to connect", "unable to connect",
        "enotfound", "econn", "etimedout", "eai_again", "network", "timed out", "ssl", "tls",
    ]) {
        tr!("Could not connect to Claude. Check your internet connection, then try again.", "Không kết nối được tới Claude. Kiểm tra mạng rồi thử lại.")
    } else if has(&["download failed", "failed to download", "failed to get", "checksum"]) {
        tr!("Could not download Claude. Check your internet connection, then try again.", "Không tải được Claude. Kiểm tra mạng rồi thử lại.")
    } else {
        otherwise
    };
    message.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_complete_anthropic_address_is_taken_as_the_sign_in_page() {
        for ok in ["https://claude.ai/oauth/authorize?code=true&x=1", "https://claude.com/cai/oauth?a=b", "https://platform.claude.com/oauth/authorize"] {
            assert_eq!(login_page(&format!("Opening browser to sign in…\nIf it did not open, visit: {ok}\nPaste code here if prompted > ")), Some(ok));
        }
        // Cut off in the middle by the pipe: wait for the rest.
        assert_eq!(login_page("visit: https://claude.ai/oauth/auth"), None);
        for bad in ["https://claude.ai.evil.com/x\n", "http://claude.ai/x\n", "https://evil.com/?u=https%3A%2F%2Fclaude.ai\n", "https://claude.ai@evil.com/\n"] {
            assert_eq!(login_page(bad), None, "{bad}");
        }
        assert_eq!(login_page("see https://evil.com/a then https://claude.ai/b\u{1b}]8;;\n"), Some("https://claude.ai/b"));
    }

    #[test]
    fn failures_are_told_in_plain_words() {
        let said = |output: &str| explain(output, "Not done.");
        assert!(said("curl: (6) Could not resolve host: claude.ai").contains("Could not connect"));
        assert!(said("irm : The remote name could not be resolved").contains("Could not connect"));
        assert!(said("App unavailable in region").contains("region"));
        assert!(said("bash: line 1: syntax error near unexpected token `<'\n<!DOCTYPE html>").contains("region"));
        assert!(said("Checksum verification failed").contains("Could not download"));
        assert!(said("write error: No space left on device").contains("disk is full"));
        assert_eq!(said("boom"), "Not done.");
    }

    #[cfg(unix)]
    #[test]
    fn the_installer_is_the_official_one_and_nothing_else() {
        let command = installer();
        let args: Vec<_> = command.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(args, ["-c", "set -o pipefail; curl -fsSL https://claude.ai/install.sh | bash"]);
        assert_eq!(command.get_program(), "/bin/bash");
    }
}
