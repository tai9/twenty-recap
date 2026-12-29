//! A fake CLI (a shell script behind `CLAUDE_BIN`) stands in for Claude Code.
use super::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// `CLAUDE_BIN` is process wide, so fake-CLI tests run one at a time.
static LOCK: Mutex<()> = Mutex::new(());

struct Fake {
    root: PathBuf,
    dir: PathBuf,
    _lock: MutexGuard<'static, ()>,
}

impl Fake {
    /// The script runs with the meeting folder as cwd; its arguments go to `../args`, the prompt to `../prompt`.
    fn new(name: &str, body: &str) -> Fake {
        let lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = std::env::temp_dir().join(format!("recap-claude-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dir = root.join("meeting");
        fs::create_dir_all(dir.join("shots")).unwrap();
        fs::write(dir.join("transcript.md"), "[00:01] Tôi: chào\n").unwrap();
        fs::write(dir.join("shots/00-00-05.jpg"), "x").unwrap();
        let bin = root.join("claude");
        let script = format!("#!/bin/sh\necho \"$@\" >> ../args\ncat >> ../prompt\n{body}\n");
        fs::write(&bin, script).unwrap();
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
        // SAFETY: every test that reads or writes the environment holds LOCK.
        unsafe { std::env::set_var("CLAUDE_BIN", &bin) };
        Fake { root, dir, _lock: lock }
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.root.join(file)).unwrap_or_default()
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn delta(text: &str) -> String {
    format!(r#"echo '{{"type":"stream_event","event":{{"type":"content_block_delta","delta":{{"type":"text_delta","text":"{text}"}}}}}}'"#)
}

const OK: &str = r#"echo '{"type":"result","is_error":false,"result":"xong","session_id":"sess-1"}'"#;

fn run_recap(fake: &Fake) -> (Result<()>, String) {
    let mut text = String::new();
    let result = recap(&fake.dir, "Supabase", &Cancel::default(), &mut |t| text.push_str(t));
    (result, text)
}

fn run_chat(fake: &Fake) -> (Result<String>, String) {
    let mut text = String::new();
    let result = chat(&fake.dir, "--help là gì?", &Cancel::default(), &mut |t| text.push_str(t));
    (result, text)
}

#[test]
fn recap_streams_text_writes_the_file_and_remembers_the_session() {
    let body = format!("echo not-json\necho '{{\"type\":\"unknown\"}}'\n{}\n{}\nprintf '# Họp\\n' > recap.md\n{OK}", delta("Đang "), delta("viết"));
    let fake = Fake::new("ok", &body);
    let (result, text) = run_recap(&fake);
    result.unwrap();
    assert_eq!(text, "Đang viết");
    assert!(fake.read("meeting/claude.json").contains("sess-1"));
    let args = fake.read("args");
    for flag in ["-p", "--safe-mode", "--tools Read,Edit,Write", "Edit(./recap.md) Write(./recap.md)", "--permission-mode dontAsk", "--session-id "] {
        assert!(args.contains(flag), "missing {flag} in {args}");
    }
    let prompt = fake.read("prompt");
    assert!(prompt.contains("Supabase") && prompt.contains("shots/00-00-05.jpg"));
}

#[test]
fn recap_without_a_new_file_fails_and_keeps_the_old_one() {
    let fake = Fake::new("nofile", OK);
    fs::write(fake.dir.join("recap.md"), "cũ").unwrap();
    let error = run_recap(&fake).0.unwrap_err().to_string();
    assert!(error.contains("recap.md"), "{error}");
    assert_eq!(fake.read("meeting/recap.md"), "cũ");
}

#[test]
fn failed_rewrite_restores_the_old_recap_and_explains_in_vietnamese() {
    let body = r#"echo hỏng > recap.md
echo '{"type":"result","is_error":true,"result":"Claude AI usage limit reached"}'
exit 1"#;
    let fake = Fake::new("limit", body);
    fs::write(fake.dir.join("recap.md"), "cũ").unwrap();
    let error = run_recap(&fake).0.unwrap_err().to_string();
    assert!(error.contains("hạn mức") && error.contains("usage limit reached"), "{error}");
    assert_eq!(fake.read("meeting/recap.md"), "cũ");
    assert!(!fake.dir.join("claude.json").exists());
}

#[test]
fn a_crash_without_a_result_reports_stderr() {
    let fake = Fake::new("stderr", "head -c 200000 /dev/zero | tr '\\0' 'x' >&2\necho >&2\necho 'getaddrinfo ENOTFOUND api.anthropic.com' >&2\nexit 1");
    let error = run_recap(&fake).0.unwrap_err().to_string();
    assert!(error.contains("mạng") && error.contains("ENOTFOUND"), "{error}");
}

#[test]
fn cancel_kills_the_process() {
    let body = format!("echo $$ > ../pid\n{}\nsleep 30\n{OK}", delta("a"));
    let fake = Fake::new("cancel", &body);
    let cancel = Cancel::default();
    let other = cancel.clone();
    let started = Instant::now();
    let error = recap(&fake.dir, "", &cancel, &mut |_| other.cancel()).unwrap_err().to_string();
    assert_eq!(error, "Đã dừng");
    assert!(started.elapsed() < Duration::from_secs(10));
    let pid = fake.read("pid");
    let alive = std::process::Command::new("kill").args(["-0", pid.trim()]).output().unwrap();
    assert!(!alive.status.success(), "the CLI is still running");
}

#[test]
fn chat_resumes_the_saved_session() {
    let body = format!("{}\n{OK}", delta("Thứ Sáu [00:01]"));
    let fake = Fake::new("resume", &body);
    fs::write(fake.dir.join("claude.json"), r#"{"sessionId":"old-id"}"#).unwrap();
    let (answer, streamed) = run_chat(&fake);
    assert_eq!(answer.unwrap(), "Thứ Sáu [00:01]");
    assert_eq!(streamed, "Thứ Sáu [00:01]");
    assert!(fake.read("args").contains("--resume old-id"));
    assert!(fake.read("prompt").contains("--help là gì?"));
    assert!(!fake.read("args").contains("là gì"), "the question must not be parsed as a flag");
}

#[test]
fn chat_starts_a_new_session_when_resume_fails() {
    let body = format!(
        r#"case "$*" in *--resume*)
echo 'No conversation found with session ID: gone' >&2
echo '{{"type":"result","is_error":true,"session_id":"junk","errors":["No conversation found with session ID: gone"]}}'
exit 1;; esac
{}
{OK}"#,
        delta("Trả lời")
    );
    let fake = Fake::new("lost", &body);
    fs::write(fake.dir.join("claude.json"), r#"{"sessionId":"gone"}"#).unwrap();
    assert_eq!(run_chat(&fake).0.unwrap(), "Trả lời");
    let args = fake.read("args");
    assert!(args.lines().nth(1).unwrap().contains("--session-id "), "{args}");
    assert!(fake.read("prompt").contains("transcript.md"));
    assert!(fake.read("meeting/claude.json").contains("sess-1"));
}

#[test]
fn chat_does_not_retry_other_failures() {
    let body = r#"echo '{"type":"result","is_error":true,"result":"Invalid API key · Please run /login"}'"#;
    let fake = Fake::new("login", body);
    fs::write(fake.dir.join("claude.json"), r#"{"sessionId":"old-id"}"#).unwrap();
    let error = run_chat(&fake).0.unwrap_err().to_string();
    assert!(error.contains("đăng nhập"), "{error}");
    assert_eq!(fake.read("args").lines().count(), 1);
}

#[test]
fn the_child_does_not_inherit_claude_or_api_key_variables() {
    let fake = Fake::new("env", &format!("env > ../env\nprintf x > recap.md\n{OK}"));
    // SAFETY: LOCK is held by `fake`.
    unsafe {
        std::env::set_var("CLAUDECODE", "1");
        std::env::set_var("CLAUDE_CODE_SESSION_ID", "parent");
        std::env::set_var("ANTHROPIC_API_KEY", "sk-test");
    }
    run_recap(&fake).0.unwrap();
    let env = fake.read("env");
    let leaked: Vec<&str> = env
        .lines()
        .filter(|l| (l.starts_with("CLAUDE") && !l.starts_with("CLAUDE_CONFIG_DIR=")) || l.starts_with("ANTHROPIC_API_KEY="))
        .collect();
    assert!(leaked.is_empty(), "{leaked:?}");
}

#[test]
fn state_reads_the_login_status() {
    let fake = Fake::new("state", "echo '{\"loggedIn\": false}'\nexit 1");
    assert_eq!(state(), ClaudeState::LoggedOut);
    drop(fake);
    let fake = Fake::new("state-ok", "echo '{\"loggedIn\": true}'");
    assert_eq!(state(), ClaudeState::Ready);
    drop(fake);
}

#[test]
fn chat_points_to_the_handoff_button_for_work_it_cannot_do() {
    for prompt in [crate::prompt::chat("xuất Google Sheets"), crate::prompt::chat_in_new_session("xuất Google Sheets")] {
        assert!(prompt.contains("Làm tiếp trong Claude"), "{prompt}");
    }
}
