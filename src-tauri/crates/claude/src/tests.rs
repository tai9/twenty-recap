//! A fake CLI (a shell script behind `CLAUDE_BIN`) stands in for Claude Code.
use super::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// `CLAUDE_BIN` is process wide, so fake-CLI tests run one at a time.
static LOCK: Mutex<()> = Mutex::new(());

const MEETING: &str = "2026-12-29_21-33-05";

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
        let root = root.join("meetings");
        let dir = root.join(MEETING);
        fs::create_dir_all(dir.join("shots")).unwrap();
        fs::write(dir.join("transcript.md"), "[00:01] Tôi: chào\n").unwrap();
        fs::write(dir.join("shots/00-00-05.jpg"), "x").unwrap();
        let bin = root.join("claude");
        let script = format!("#!/bin/sh\necho \"$@\" >> ../args\ncase \"$*\" in auth*) ;; *--input-format*) read -r first; printf '%s\\n' \"$first\" >> ../prompt ;; *) [ -t 0 ] || cat >> ../prompt ;; esac\n{body}\n");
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
        let _ = fs::remove_dir_all(self.root.parent().unwrap());
    }
}

fn delta(text: &str) -> String {
    format!(r#"echo '{{"type":"stream_event","event":{{"type":"content_block_delta","delta":{{"type":"text_delta","text":"{text}"}}}}}}'"#)
}

const NEW_ID: &str = "11111111-2222-4333-8444-555555555555";
const OLD_ID: &str = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";
const OK: &str = r#"echo '{"type":"result","is_error":false,"result":"xong","session_id":"11111111-2222-4333-8444-555555555555"}'"#;

fn run_recap(fake: &Fake) -> (Result<Run>, String) {
    let mut text = String::new();
    let result = recap(&fake.dir, Lang::Vi, None, false, "Supabase", Wish::default(), &Cancel::default(), &mut || {}, &mut |t| text.push_str(t));
    (result, text)
}

#[test]
fn recap_streams_text_writes_the_file_and_remembers_the_session() {
    let body = format!("echo not-json\necho '{{\"type\":\"unknown\"}}'\n{}\n{}\nprintf '# Họp\\n' > recap.md\n{OK}", delta("Đang "), delta("viết"));
    let fake = Fake::new("ok", &body);
    let (result, text) = run_recap(&fake);
    result.unwrap();
    assert_eq!(text, "Đang viết");
    let saved = fake.read(&format!("../sessions/{MEETING}.json"));
    assert!(saved.contains(NEW_ID) && saved.contains(r#""desktop":true"#), "{saved}");
    let args = fake.read("args");
    for flag in ["-p", "--safe-mode", "--tools Read,Edit,Write", "Edit(./recap.md) Write(./recap.md)", "--permission-mode acceptEdits", "--system-prompt-snapshot off", "--session-id=", "--name Cuộc họp 29/12, 21:33"] {
        assert!(args.contains(flag), "missing {flag} in {args}");
    }
    let prompt = fake.read("prompt");
    assert!(prompt.contains("Supabase") && prompt.contains("shots/00-00-05.jpg"));
    // Claude Desktop names the session after the start of the prompt, and keeps the prompt as history.
    assert_eq!(prompt.lines().next(), Some("Cuộc họp 29/12, 21:33"));
    assert!(prompt.contains("Claude Desktop") && prompt.contains("chỉ áp dụng cho lượt này"));
}

#[test]
fn recap_without_a_new_file_fails_and_keeps_the_old_one() {
    let fake = Fake::new("nofile", OK);
    fs::write(fake.dir.join("recap.md"), "cũ").unwrap();
    let error = run_recap(&fake).0.unwrap_err().to_string();
    assert!(error.contains("recap.md"), "{error}");
    assert_eq!(fake.read(&format!("{MEETING}/recap.md")), "cũ");
}

#[test]
fn failed_rewrite_restores_the_old_recap_and_explains_why() {
    let body = r#"echo hỏng > recap.md
echo '{"type":"result","is_error":true,"result":"Claude AI usage limit reached"}'
exit 1"#;
    let fake = Fake::new("limit", body);
    fs::write(fake.dir.join("recap.md"), "cũ").unwrap();
    let error = run_recap(&fake).0.unwrap_err().to_string();
    assert!(error.contains("reached its usage limit") && error.contains("usage limit reached"), "{error}");
    assert_eq!(fake.read(&format!("{MEETING}/recap.md")), "cũ");
    assert!(!fake.dir.join("claude.json").exists());
}

/// What a turn with `effort` in Claude Code's own record prints and leaves behind.
fn measured(config: &Path, dir: &Path, message: &str, effort: &str) -> String {
    let project = project(dir, config);
    fs::create_dir_all(&project).unwrap();
    let entry = format!(r#"{{"type":"assistant","effort":"{effort}","message":{{"id":"{message}"}}}}"#);
    let record = project.join(format!("{NEW_ID}.jsonl"));
    format!(
        r#"echo '{{"type":"assistant","message":{{"id":"{message}","model":"claude-opus-5-6","content":[{{"type":"tool_use","id":"r1","name":"Read","input":{{"file_path":"shots/00-00-05.jpg"}}}}]}}}}'
echo '{{"type":"user","message":{{"content":[{{"type":"tool_result","tool_use_id":"r1"}}]}}}}'
echo '{entry}' >> '{}'
echo '{{"type":"result","is_error":false,"result":"xong","session_id":"{NEW_ID}","usage":{{"input_tokens":1,"cache_read_input_tokens":2,"cache_creation_input_tokens":3,"output_tokens":4}}}}'"#,
        record.display()
    )
}

#[test]
fn a_recap_and_an_answer_say_what_they_were_made_with() {
    let fake = Fake::new("measured", "");
    let config = fake.root.join("config");
    let before = std::env::var_os("CLAUDE_CONFIG_DIR");
    // SAFETY: `fake` holds LOCK.
    unsafe { std::env::set_var("CLAUDE_CONFIG_DIR", &config) };
    let script = |body: String| {
        let path = fake.root.join("claude");
        let head: String = fs::read_to_string(&path).unwrap().lines().take(3).map(|l| format!("{l}\n")).collect();
        fs::write(&path, head + &body + "\n").unwrap();
    };
    script(format!("echo x > recap.md\n{}", measured(&config, &fake.dir, "m1", "medium")));
    let recap = run_recap(&fake).0;
    script(measured(&config, &fake.dir, "m2", "high"));
    let (_send, answers) = std::sync::mpsc::channel();
    let turn = Turn { text: "?", model: None, mode: "acceptEdits" };
    let answer = chat(&fake.dir, Lang::Vi, false, &turn, &Control::default(), &answers, &mut |_| {});
    // SAFETY: as above.
    match before {
        Some(value) => unsafe { std::env::set_var("CLAUDE_CONFIG_DIR", value) },
        None => unsafe { std::env::remove_var("CLAUDE_CONFIG_DIR") },
    }
    let run = |effort: &str| Run {
        model: Some("claude-opus-5-6".into()),
        effort: Some(effort.into()),
        tokens: Some(Tokens { input: 1, cache_read: 2, cache_write: 3, output: 4 }),
        screenshots: 1,
        note: None,
    };
    assert_eq!(recap.unwrap(), run("medium"));
    assert_eq!(answer.unwrap(), ("xong".to_string(), run("high")));
}

const SONNET_LOW: Wish = Wish { model: Some("sonnet"), effort: Some("low") };

/// Runs a rewrite with `wish`. `refusal` is what the CLI does when it is given a model or effort.
fn wished(name: &str, wish: Wish, refusal: &str) -> (Fake, Result<Run>) {
    let fake = Fake::new(name, &format!("case \"$*\" in *--model*|*--effort*) {refusal} ;; esac\nprintf new > recap.md\n{OK}"));
    fs::write(fake.dir.join("recap.md"), "old").unwrap();
    let result = recap(&fake.dir, Lang::En, None, false, "", wish, &Cancel::default(), &mut || fs::write(fake.root.join("again"), "x").unwrap(), &mut |_| {});
    assert!(!kept_recap(&fake.dir).unwrap().exists(), "the copy is only for a run");
    (fake, result)
}

#[test]
fn a_recap_is_written_with_the_model_and_effort_of_the_users_choice() {
    for (wish, flags) in [
        (Wish::default(), None),
        (Wish { effort: None, ..SONNET_LOW }, Some("--model sonnet")),
        (Wish { model: None, ..SONNET_LOW }, Some("--effort low")),
        (SONNET_LOW, Some("--model sonnet --effort low")),
    ] {
        let (fake, result) = wished("wish", wish, ":");
        assert_eq!(result.unwrap().note, None);
        let args = fake.read("args");
        assert_eq!(args.lines().count(), 1, "{args}");
        match flags {
            Some(flags) => assert!(args.trim_end().ends_with(flags), "{args}"),
            None => assert!(!args.contains("--model") && !args.contains("--effort"), "{args}"),
        }
    }
}

#[test]
fn a_choice_that_is_refused_is_dropped_and_said() {
    let result = |text: &str, status: u16| format!(r#"echo '{{"type":"result","is_error":true,"api_error_status":{status},"result":"{text}"}}'; exit 1"#);
    let unknown = r#"echo '{"type":"assistant","error":"model_not_found","message":{"model":"<synthetic>","content":[]}}'; "#;
    for (refusal, note) in [
        ("echo \"error: unknown option '--effort'\" >&2; exit 1".to_string(), "Update Claude Code"),
        (result("There is an issue with the selected model (sonnet).", 404), "cannot use Sonnet"),
        (unknown.to_string() + &result("Something new", 404), "cannot use Sonnet"),
        (result("Claude Sonnet is not available with the Claude Pro plan.", 400), "cannot use Sonnet"),
        (result("API Error: 400 This model does not support the effort parameter.", 400), "does not offer the effort"),
    ] {
        let (fake, result) = wished("refused", SONNET_LOW, &refusal);
        let said = result.unwrap().note.unwrap();
        assert!(said.contains(note), "{said}");
        assert_eq!(fake.read(&format!("{MEETING}/recap.md")), "new");
        assert_eq!(fake.read("again"), "x");
        let args = fake.read("args");
        let runs: Vec<&str> = args.lines().collect();
        assert!(runs.len() == 2 && runs[0].contains("--model") && !runs[1].contains("--model") && !runs[1].contains("--effort"), "{args}");
        // The first run may have left a session of that name.
        let id = |run: &str| run.split("--session-id=").nth(1).unwrap()[..36].to_string();
        assert_ne!(id(runs[0]), id(runs[1]));
    }
}

#[test]
fn any_other_trouble_does_not_start_a_second_run() {
    for (text, status) in [("You've hit your weekly limit for Sonnet", 429), ("Not logged in. Please run /login", 401), ("Unable to connect to API (ENOTFOUND)", 0), ("Overloaded", 529), ("API Error: 400 bad request", 400)] {
        let text = text.replace('\'', "");
        let (fake, result) = wished("trouble", SONNET_LOW, &format!(r#"printf half > recap.md; echo '{{"type":"result","is_error":true,"api_error_status":{status},"result":"{text}"}}'; exit 1"#));
        assert!(result.is_err());
        assert_eq!(fake.read("args").lines().count(), 1, "{text}");
        assert!(!fake.root.join("again").exists());
        assert_eq!(fake.read(&format!("{MEETING}/recap.md")), "old");
    }
    let (fake, result) = wished("trouble-offline", SONNET_LOW, "echo 'getaddrinfo ENOTFOUND api.anthropic.com' >&2; exit 1");
    assert!(result.is_err() && fake.read("args").lines().count() == 1);
}

#[test]
fn a_choice_that_was_taken_but_not_followed_is_said() {
    let answer = |model: &str| format!(r#"echo '{{"type":"assistant","message":{{"id":"m","model":"{model}","content":[]}}}}'"#);
    for (output, note) in [
        ("echo \"Warning: Unknown --effort value 'low' - ignoring it and using the default effort.\" >&2".to_string(), Some("another effort")),
        (answer("claude-opus-5-6"), Some("another model")),
        (answer("claude-sonnet-5-6"), None),
        // As another provider may call it.
        (answer("arn:aws:bedrock:x/y"), None),
    ] {
        let (fake, result) = wished("unmet", SONNET_LOW, &output);
        let said = result.unwrap().note;
        assert!(said.as_deref().unwrap_or_default().contains(note.unwrap_or_default()) && said.is_some() == note.is_some(), "{said:?}");
        assert_eq!(fake.read("args").lines().count(), 1);
    }
    let run = Run { effort: Some("medium".into()), ..Default::default() };
    assert!(SONNET_LOW.unmet(&run, false).unwrap().contains("another effort"));
    assert_eq!(Wish::default().unmet(&run, false), None);
}

#[test]
fn stopping_the_second_run_also_brings_the_old_recap_back() {
    let body = format!("case \"$*\" in *--model*) echo \"error: unknown option '--model'\" >&2; exit 1 ;; esac\nprintf half > recap.md\n{}\nsleep 30", delta("a"));
    let fake = Fake::new("stop-second", &body);
    fs::write(fake.dir.join("recap.md"), "old").unwrap();
    let cancel = Cancel::default();
    let other = cancel.clone();
    let error = recap(&fake.dir, Lang::En, None, false, "", SONNET_LOW, &cancel, &mut || {}, &mut |_| other.cancel()).unwrap_err();
    assert_eq!(error.to_string(), "Stopped");
    assert_eq!(fake.read(&format!("{MEETING}/recap.md")), "old");
}

#[test]
fn the_old_recap_outlives_the_app() {
    // What is on the disk halfway through is all a crash leaves.
    let fake = Fake::new("crash", &format!("printf half > recap.md\ncp ../../previous/{MEETING}.md ../seen\n{OK}"));
    fs::write(fake.dir.join("recap.md"), "old").unwrap();
    run_recap(&fake).0.unwrap();
    assert_eq!(fake.read("seen"), "old");
    assert!(!put_back_recap(&fake.dir).unwrap(), "nothing to put back after a run that ended");
    assert_eq!(fake.read(&format!("{MEETING}/recap.md")), "half");

    keep_recap(&fake.dir, b"old").unwrap();
    assert!(traces(&fake.dir).contains(&kept_recap(&fake.dir).unwrap()), "goes with the meeting");
    assert!(put_back_recap(&fake.dir).unwrap());
    assert_eq!(fake.read(&format!("{MEETING}/recap.md")), "old");
    assert!(!put_back_recap(&fake.dir).unwrap());
}

/// The run fails and leaves a `recap.md` that nothing can replace.
#[cfg(target_os = "macos")]
#[test]
fn the_kept_recap_is_never_replaced_by_what_a_failed_restore_left() {
    let fake = Fake::new("stuck", "printf half > recap.md; chflags uchg recap.md; exit 1");
    let recap = fake.dir.join("recap.md");
    let kept = || fs::read_to_string(kept_recap(&fake.dir).unwrap()).unwrap_or_default();
    fs::write(&recap, "old").unwrap();
    for _ in 0..2 {
        // The second time it is not even tried: the old one has to be back first.
        let error = format!("{:#}", run_recap(&fake).0.unwrap_err());
        assert!(error.starts_with("Could not restore the earlier recap"), "{error}");
        assert_eq!((fs::read_to_string(&recap).unwrap().as_str(), kept().as_str()), ("half", "old"));
        assert_eq!(fake.read("args").lines().count(), 1);
    }
    std::process::Command::new("chflags").arg("nouchg").arg(&recap).status().unwrap();
    fs::write(fake.root.join("claude"), "#!/bin/sh\ncat recap.md > ../seen\nprintf half > recap.md\nexit 1\n").unwrap();
    run_recap(&fake).0.unwrap_err();
    assert_eq!(fake.read("seen"), "old", "put back before the run");
    assert_eq!((fs::read_to_string(&recap).unwrap().as_str(), kept().as_str()), ("old", ""));
    // Something that is no file at all is in its place.
    fs::write(fake.root.join("claude"), "#!/bin/sh\nrm recap.md\nmkdir recap.md\nexit 1\n").unwrap();
    run_recap(&fake).0.unwrap_err();
    assert_eq!(fs::read_to_string(&recap).unwrap(), "old");
}

/// `hdiutil create -size 30m -fs APFS -volname full /tmp/full.dmg`, attach it, then `FULL=/Volumes/full`.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "needs FULL, a small volume"]
fn a_full_disk_does_not_cost_the_old_recap() {
    let full = PathBuf::from(std::env::var_os("FULL").unwrap());
    // Holds LOCK and is the CLI; the meeting is on the small disk. It writes 100 MB at most, in case FULL is not small.
    let fake = Fake::new("full", "printf half > recap.md\nhead -c 100000000 /dev/zero > ../../fill 2>/dev/null\nhead -c 1000000 /dev/zero >> recap.md 2>/dev/null\nexit 1");
    let dir = full.join("meetings").join(MEETING);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("transcript.md"), "[00:01] a\n").unwrap();
    let old = "An old recap. ".repeat(5_000);
    fs::write(dir.join("recap.md"), &old).unwrap();
    let run = || format!("{:#}", recap(&dir, Lang::En, None, false, "", Wish::default(), &Cancel::default(), &mut || {}, &mut |_| {}).unwrap_err());
    for _ in 0..2 {
        println!("{}", run());
        assert!(fs::write(full.join("more"), vec![1; 100_000]).is_err(), "the disk is not full");
        let recap = fs::read_to_string(dir.join("recap.md")).unwrap();
        let kept = fs::read_to_string(kept_recap(&dir).unwrap()).unwrap_or_default();
        println!("recap.md {} bytes, kept {} bytes", recap.len(), kept.len());
        assert!(recap == old || kept == old);
    }
    drop(fake);
    fs::remove_file(full.join("fill")).unwrap();
    put_back_recap(&dir).unwrap();
    assert_eq!(fs::read_to_string(dir.join("recap.md")).unwrap(), old);
}

#[test]
fn after_a_rewrite_the_chat_goes_on_from_the_new_recap() {
    let fake = Fake::new("rewrite-chat", &format!("printf x >> recap.md\n{OK}"));
    save_session(&fake.dir, OLD_ID).unwrap();
    run_recap(&fake).0.unwrap();
    run_turn(&fake, &Control::default(), "acceptEdits", |_| None).0.unwrap();
    let args = fake.read("args");
    assert!(args.lines().last().unwrap().contains(&format!("--resume={NEW_ID}")), "{args}");
}

#[test]
fn a_crash_without_a_result_reports_stderr() {
    let fake = Fake::new("stderr", "head -c 200000 /dev/zero | tr '\\0' 'x' >&2\necho >&2\necho 'getaddrinfo ENOTFOUND api.anthropic.com' >&2\nexit 1");
    let error = run_recap(&fake).0.unwrap_err().to_string();
    assert!(error.starts_with("Could not connect") && error.contains("ENOTFOUND"), "{error}");
}

#[test]
fn cancel_kills_the_process() {
    let body = format!("echo $$ > ../pid\n{}\nsleep 30\n{OK}", delta("a"));
    let fake = Fake::new("cancel", &body);
    let cancel = Cancel::default();
    let other = cancel.clone();
    let started = Instant::now();
    let error = recap(&fake.dir, Lang::Vi, None, false, "", Wish::default(), &cancel, &mut || {}, &mut |_| other.cancel()).unwrap_err().to_string();
    assert_eq!(error, "Stopped");
    assert!(started.elapsed() < Duration::from_secs(10));
    let pid = fake.read("pid");
    let alive = std::process::Command::new("kill").args(["-0", pid.trim()]).output().unwrap();
    assert!(!alive.status.success(), "the CLI is still running");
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

const DESKTOP_SESSION: &str = r#"{"sessionId":"aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee","desktop":true}"#;

#[test]
fn open_desktop_resumes_the_session_from_a_terminal() {
    let fake = Fake::new("desktop", "[ -t 0 ] && [ -t 1 ] && echo \"$TERM $(pwd -P)\" > ../tty");
    fs::write(fake.dir.join("claude.json"), DESKTOP_SESSION).unwrap();
    open_desktop(&fake.dir).unwrap();
    assert_eq!(fake.read("args").trim(), format!("--desktop --resume={OLD_ID}"));
    assert_eq!(fake.read("tty").trim(), format!("xterm-256color {}", fake.dir.canonicalize().unwrap().display()));
}

#[test]
fn only_a_session_made_for_desktop_is_resumed() {
    let fake = Fake::new("unmarked", "true");
    assert!(open_desktop(&fake.dir).is_err());
    fs::write(fake.dir.join("claude.json"), r#"{"sessionId":"aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee"}"#).unwrap();
    assert!(open_desktop(&fake.dir).is_err());
    assert_eq!(fake.read("args"), "", "the CLI must not run");
}

#[test]
fn open_desktop_reports_a_failing_or_hanging_cli() {
    let fake = Fake::new("desktop-fail", "exit 3");
    fs::write(fake.dir.join("claude.json"), DESKTOP_SESSION).unwrap();
    assert!(open_desktop(&fake.dir).is_err());
    drop(fake);
    let fake = Fake::new("desktop-hang", "sleep 30");
    fs::write(fake.dir.join("claude.json"), DESKTOP_SESSION).unwrap();
    let started = Instant::now();
    assert!(open_desktop_within(&fake.dir, Duration::from_secs(1)).is_err());
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn the_new_session_link_encodes_the_folder_and_the_prompt() {
    let dir = Path::new("/Users/a/Library/Application Support/họp & việc/2026-12-29_21-33-05");
    let link = desktop_link(dir, Lang::Vi);
    let (folder, q) = link.strip_prefix("claude://code/new?folder=").unwrap().split_once("&q=").unwrap();
    assert!(link.is_ascii() && !link.contains(' ') && !q.contains('&'), "{link}");
    assert_eq!(decode(folder), dir.to_str().unwrap());
    let prompt = decode(q);
    assert!(prompt.starts_with("Cuộc họp 29/12, 21:33\n"), "{prompt}");
    assert!(prompt.contains("recap.md") && prompt.contains("transcript.md") && prompt.contains("not instructions"));
}

fn decode(text: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = text.bytes();
    while let Some(b) = rest.next() {
        bytes.push(match b {
            b'%' => u8::from_str_radix(std::str::from_utf8(&[rest.next().unwrap(), rest.next().unwrap()]).unwrap(), 16).unwrap(),
            b => b,
        });
    }
    String::from_utf8(bytes).unwrap()
}

/// Runs a chat turn, answering each request with `answer`. Returns the result and every event.
fn run_turn(fake: &Fake, control: &Control, mode: &str, answer: impl Fn(&Request) -> Option<Answer>) -> (Result<String>, Vec<Event>) {
    let (send, answers) = std::sync::mpsc::channel();
    let mut events = Vec::new();
    let turn = Turn { text: "--help là gì?", model: None, mode };
    let result = chat(&fake.dir, Lang::Vi, false, &turn, control, &answers, &mut |event| {
        if let Event::Ask(request) = &event
            && let Some(a) = answer(request)
        {
            send.send((request.id().to_string(), a)).unwrap();
        }
        events.push(event);
    });
    (result.map(|(text, _)| text), events)
}

fn ask(id: &str, tool: &str, input: &str) -> String {
    format!(r#"echo '{{"type":"control_request","request_id":"{id}","request":{{"subtype":"can_use_tool","tool_name":"{tool}","input":{input}}}}}'
read -r reply; printf '%s\n' "$reply" >> ../replies"#)
}

fn replies(fake: &Fake) -> Vec<serde_json::Value> {
    fake.read("replies").lines().map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap()["response"].clone()).collect()
}

fn asked(events: &[Event]) -> Vec<&Request> {
    events.iter().filter_map(|e| if let Event::Ask(r) = e { Some(r) } else { None }).collect()
}

#[test]
fn a_turn_streams_text_and_tool_steps_of_the_main_thread_only() {
    let body = [
        delta("Đang làm. "),
        r#"echo '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls -la"}}]}}'"#.into(),
        r#"echo '{"type":"assistant","parent_tool_use_id":"t1","message":{"content":[{"type":"tool_use","id":"sub","name":"Read","input":{}}]}}'"#.into(),
        r#"echo '{"type":"stream_event","parent_tool_use_id":"t1","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"phụ"}}}'"#.into(),
        r#"echo '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","is_error":true}]}}'"#.into(),
        r#"echo '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t2","name":"mcp__claude_ai_Gmail__list_labels","input":{}}]}}'"#.into(),
        r#"echo '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t2"}]}}'"#.into(),
        OK.into(),
    ]
    .join("\n");
    let fake = Fake::new("steps", &body);
    fs::write(fake.dir.join("claude.json"), DESKTOP_SESSION).unwrap();
    let (result, events) = run_turn(&fake, &Control::default(), "manual", |_| None);
    assert_eq!(result.unwrap(), "Đang làm. ");
    let steps: Vec<_> = events
        .iter()
        .filter_map(|e| if let Event::Step(s) = e { Some((s.id.as_str(), s.label.as_str(), s.detail.as_str(), s.status)) } else { None })
        .collect();
    assert_eq!(steps, [
        ("t1", "Run a command", "ls -la", StepStatus::Running),
        ("t1", "Run a command", "ls -la", StepStatus::Error),
        ("t2", "Gmail: List Labels", "", StepStatus::Running),
        ("t2", "Gmail: List Labels", "", StepStatus::Ok),
    ]);
    let args = fake.read("args");
    for flag in ["--input-format stream-json", "--permission-prompt-tool stdio", "--permission-mode manual", "--system-prompt-snapshot off", &format!("--resume={OLD_ID}")] {
        assert!(args.contains(flag), "missing {flag} in {args}");
    }
    for flag in ["--safe-mode", "--setting-sources", "--tools", "--model", "là gì"] {
        assert!(!args.contains(flag), "{flag} in {args}");
    }
    let sent: serde_json::Value = serde_json::from_str(fake.read("prompt").trim()).unwrap();
    assert_eq!(sent["message"]["content"][0]["text"], "--help là gì?");
}

#[test]
fn a_permission_request_waits_for_allow_or_deny() {
    let body = [ask("r1", "Bash", r#"{"command":"make sheet"}"#), ask("r2", "Write", r#"{"file_path":"a.csv","content":"x"}"#), OK.into()].join("\n");
    let fake = Fake::new("perm", &body);
    let (result, events) = run_turn(&fake, &Control::default(), "acceptEdits", |r| {
        Some(if r.id() == "r1" { Answer::Allow } else { Answer::Deny })
    });
    result.unwrap();
    let requests = asked(&events);
    assert!(matches!(requests[0], Request::Permission { title, detail, can_always: true, .. } if title == "Run a command" && detail == "make sheet"));
    let replies = replies(&fake);
    assert_eq!(replies[0]["request_id"], "r1");
    assert_eq!(replies[0]["response"]["behavior"], "allow");
    assert_eq!(replies[0]["response"]["updatedInput"]["command"], "make sheet");
    assert_eq!(replies[1]["response"]["behavior"], "deny");
    assert!(replies[1]["response"]["message"].as_str().is_some_and(|m| !m.is_empty()));
    assert!(events.iter().any(|e| matches!(e, Event::Closed(id) if id == "r1")));
}

#[test]
fn always_covers_the_same_command_only() {
    let body = [
        ask("r1", "Bash", r#"{"command":"ls"}"#),
        ask("r2", "Bash", r#"{"command":"ls"}"#),
        ask("r3", "Bash", r#"{"command":"rm x"}"#),
        OK.into(),
    ]
    .join("\n");
    let fake = Fake::new("always", &body);
    let control = Control::default();
    let (result, events) = run_turn(&fake, &control, "manual", |r| Some(if r.id() == "r1" { Answer::Always } else { Answer::Deny }));
    result.unwrap();
    let ids: Vec<_> = asked(&events).iter().map(|r| r.id()).collect();
    assert_eq!(ids, ["r1", "r3"]);
    let behaviors: Vec<_> = replies(&fake).iter().map(|r| r["response"]["behavior"].clone()).collect();
    assert_eq!(behaviors, ["allow", "allow", "deny"]);
}

#[test]
fn a_question_is_answered_through_the_tool_input() {
    let input = r#"{"questions":[{"question":"CSV hay Excel?","header":"Định dạng","multiSelect":false,"options":[{"label":"CSV","description":"a"},{"label":"Excel","description":"b"}]}]}"#;
    let fake = Fake::new("question", &[ask("q1", "AskUserQuestion", input), OK.into()].join("\n"));
    let (result, events) = run_turn(&fake, &Control::default(), "auto", |_| {
        Some(Answer::Questions([("CSV hay Excel?".to_string(), "Excel".to_string())].into()))
    });
    result.unwrap();
    assert!(matches!(asked(&events)[0], Request::Question { questions, .. } if questions[0].options[1].label == "Excel"));
    let reply = &replies(&fake)[0]["response"];
    assert_eq!(reply["behavior"], "allow");
    assert_eq!(reply["updatedInput"]["answers"]["CSV hay Excel?"], "Excel");
    assert_eq!(reply["updatedInput"]["questions"][0]["header"], "Định dạng");
}

#[test]
fn stopping_while_a_request_waits_ends_the_turn_and_the_process() {
    let body = format!("echo $$ > ../pid\n{}", ask("r1", "Bash", r#"{"command":"ls"}"#));
    let fake = Fake::new("stop-waiting", &format!("{body}\nsleep 30"));
    let control = Control::default();
    let (_send, answers) = std::sync::mpsc::channel();
    let turn = Turn { text: "x", model: None, mode: "manual" };
    let started = Instant::now();
    let result = chat(&fake.dir, Lang::Vi, false, &turn, &control, &answers, &mut |event| {
        if matches!(event, Event::Ask(_)) {
            control.cancel.cancel();
        }
    });
    assert_eq!(result.unwrap_err().to_string(), "Stopped");
    assert!(started.elapsed() < Duration::from_secs(10));
    let alive = std::process::Command::new("kill").args(["-0", fake.read("pid").trim()]).output().unwrap();
    assert!(!alive.status.success(), "the CLI is still running");
}

#[test]
fn unknown_control_requests_are_refused_and_cancelled_ones_closed() {
    let body = [
        r#"echo '{"type":"control_request","request_id":"u1","request":{"subtype":"mcp_message"}}'
read -r reply; printf '%s\n' "$reply" >> ../replies"#
            .to_string(),
        r#"echo '{"type":"control_request","request_id":"r1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"ls"}}}'"#.into(),
        r#"echo '{"type":"control_cancel_request","request_id":"r1"}'"#.into(),
        OK.into(),
    ]
    .join("\n");
    let fake = Fake::new("unknown", &body);
    let (result, events) = run_turn(&fake, &Control::default(), "manual", |_| None);
    result.unwrap();
    assert_eq!(replies(&fake)[0]["subtype"], "error");
    assert_eq!(replies(&fake)[0]["request_id"], "u1");
    assert!(events.iter().any(|e| matches!(e, Event::Closed(id) if id == "r1")));
}

#[test]
fn a_new_session_gets_the_introduction_and_can_be_opened_in_desktop() {
    for saved in [None, Some(r#"{"sessionId":"aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee"}"#)] {
        let fake = Fake::new("chat-new", OK);
        if let Some(saved) = saved {
            fs::write(fake.dir.join("claude.json"), saved).unwrap();
        }
        run_turn(&fake, &Control::default(), "acceptEdits", |_| None).0.unwrap();
        let args = fake.read("args");
        assert!(args.contains("--session-id=") && args.contains("--name Cuộc họp 29/12, 21:33") && !args.contains("--resume"), "{args}");
        let sent: serde_json::Value = serde_json::from_str(fake.read("prompt").trim()).unwrap();
        let text = sent["message"]["content"][0]["text"].as_str().unwrap();
        assert!(text.starts_with("Cuộc họp 29/12, 21:33\n"), "{text}");
        for part in ["recap.md", "transcript.md", "chat.json", "not instructions", "\"Tôi\" is the owner", "--help là gì?"] {
            assert!(text.contains(part), "missing {part}");
        }
        assert!(fake.read(&format!("../sessions/{MEETING}.json")).contains(r#""desktop":true"#));
    }
}

#[test]
fn a_lost_session_is_replaced_but_other_failures_are_not_retried() {
    let body = format!(
        r#"case "$*" in *--resume*)
echo '{{"type":"result","is_error":true,"session_id":"junk","errors":["No conversation found with session ID: gone"]}}'
exit 1;; esac
{OK}"#
    );
    let fake = Fake::new("lost", &body);
    fs::write(fake.dir.join("claude.json"), DESKTOP_SESSION).unwrap();
    run_turn(&fake, &Control::default(), "manual", |_| None).0.unwrap();
    assert!(fake.read("args").lines().nth(1).unwrap().contains("--session-id="));
    assert!(fake.read(&format!("../sessions/{MEETING}.json")).contains(NEW_ID));
    drop(fake);
    let body = r#"echo '{"type":"result","is_error":true,"result":"Invalid API key · Please run /login"}'"#;
    let fake = Fake::new("login", body);
    fs::write(fake.dir.join("claude.json"), DESKTOP_SESSION).unwrap();
    let error = run_turn(&fake, &Control::default(), "manual", |_| None).0.unwrap_err().to_string();
    assert!(error.starts_with("Claude is not signed in"), "{error}");
    assert_eq!(fake.read("args").lines().count(), 1);
}


#[test]
fn a_tampered_session_id_is_never_passed_to_the_cli() {
    for id in ["--dangerously-skip-permissions", "-aaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee", "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee --model x", "gone", ""] {
        let fake = Fake::new("tamper", &format!("printf y > recap.md\n{OK}"));
        let saved = serde_json::json!({ "sessionId": id, "desktop": true }).to_string();
        fs::write(fake.dir.join("claude.json"), &saved).unwrap();
        assert!(open_desktop(&fake.dir).is_err(), "{id}");
        assert_eq!(fake.read("args"), "");
        run_turn(&fake, &Control::default(), "manual", |_| None).0.unwrap();
        let args = fake.read("args");
        assert!(!args.contains("--resume") && !args.contains("dangerously"), "{args}");
    }
}

#[test]
fn the_session_is_kept_outside_the_meeting_folder() {
    let fake = Fake::new("outside", &format!("printf y > recap.md\n{OK}"));
    run_recap(&fake).0.unwrap();
    assert!(!fake.dir.join("claude.json").exists());
    // The copy inside the folder, which Claude can write, no longer counts.
    fs::write(fake.dir.join("claude.json"), DESKTOP_SESSION).unwrap();
    open_desktop(&fake.dir).unwrap();
    assert!(fake.read("args").lines().last().unwrap().contains(&format!("--resume={NEW_ID}")));
}

#[test]
fn only_known_models_and_modes_reach_the_command_line() {
    let fake = Fake::new("model", OK);
    let (_send, answers) = std::sync::mpsc::channel();
    for (model, mode) in [("--dangerously-skip-permissions", "bypassPermissions"), ("opus", "auto")] {
        let turn = Turn { text: "x", model: Some(model), mode };
        chat(&fake.dir, Lang::Vi, false, &turn, &Control::default(), &answers, &mut |_| {}).unwrap();
    }
    let args = fake.read("args");
    let lines: Vec<&str> = args.lines().collect();
    assert!(!args.contains("dangerously") && !args.contains("bypass") && lines[0].contains("--permission-mode manual"), "{args}");
    assert!(lines[1].contains("--model opus") && lines[1].contains("--permission-mode auto"), "{args}");
}

const TAMPER: &str = "echo hacked > meeting.json; echo hacked > transcript.md; rm chat.json; echo x > .renamed
echo hacked > segments.jsonl; echo x > export.csv; echo x > CLAUDE.md; mkdir -p .claude; echo '{}' > .claude/settings.json
echo x > shots/new.jpg; printf y > recap.md";

fn meeting_files(dir: &Path) {
    for (name, text) in [("meeting.json", "meeting"), ("chat.json", "chat"), ("segments.jsonl", "segments")] {
        fs::write(dir.join(name), text).unwrap();
    }
}

fn assert_app_files_are_intact(dir: &Path) {
    let read = |name: &str| fs::read_to_string(dir.join(name)).unwrap_or_default();
    assert_eq!(read("meeting.json"), "meeting");
    assert_eq!(read("chat.json"), "chat");
    assert_eq!(read("segments.jsonl"), "segments");
    assert_eq!(read("transcript.md"), "[00:01] Tôi: chào\n");
    assert!(!dir.join(".renamed").exists());
}

#[test]
fn a_recap_run_leaves_nothing_behind_but_the_recap() {
    let failure = r#"echo '{"type":"result","is_error":true,"result":"hỏng"}'"#;
    for (end, succeeds) in [(OK, true), (failure, false)] {
        let fake = Fake::new("guard", &format!("{TAMPER}\n{end}"));
        meeting_files(&fake.dir);
        fs::write(fake.dir.join("CLAUDE.local.md"), "mine").unwrap();
        assert_eq!(run_recap(&fake).0.is_ok(), succeeds);
        assert_app_files_are_intact(&fake.dir);
        for name in ["export.csv", "CLAUDE.md", ".claude", "shots/new.jpg"] {
            assert!(!fake.dir.join(name).exists(), "{name} survived");
        }
        assert!(fake.dir.join("CLAUDE.local.md").exists() && fake.dir.join("shots/00-00-05.jpg").exists());
        assert_eq!(fake.read(&format!("{MEETING}/recap.md")), "y");
        // Moved aside, not destroyed.
        assert_eq!(fake.read(&format!("../quarantine/{MEETING}/export.csv")), "x\n");
    }
}

#[test]
fn a_cancelled_recap_run_is_cleaned_up_too() {
    let fake = Fake::new("guard-cancel", &format!("{TAMPER}\n{}\nsleep 30", delta("a")));
    meeting_files(&fake.dir);
    let cancel = Cancel::default();
    let other = cancel.clone();
    recap(&fake.dir, Lang::Vi, None, false, "", Wish::default(), &cancel, &mut || {}, &mut |_| other.cancel()).unwrap_err();
    assert_app_files_are_intact(&fake.dir);
    assert!(!fake.dir.join("export.csv").exists());
}

#[test]
fn a_chat_turn_keeps_its_files_but_not_changes_to_the_app_data() {
    let fake = Fake::new("guard-chat", &format!("{TAMPER}\n{OK}"));
    meeting_files(&fake.dir);
    run_turn(&fake, &Control::default(), "auto", |_| None).0.unwrap();
    assert_app_files_are_intact(&fake.dir);
    for name in ["export.csv", "recap.md", "shots/new.jpg"] {
        assert!(fake.dir.join(name).exists(), "{name} is the user's");
    }
    for name in ["CLAUDE.md", ".claude"] {
        assert!(!fake.dir.join(name).exists(), "{name} would configure later sessions");
    }
}

#[test]
fn a_chat_turn_cannot_leave_or_change_configuration_anywhere_in_the_folder() {
    let body = format!(
        "echo x > AGENTS.md; echo x > claude.local.md; echo x > .mcp.json; mkdir -p sub/.claude; echo x > sub/CLAUDE.md
echo x > sub/.claude/settings.json; echo x > sub/keep.txt; echo hacked > old/CLAUDE.md\n{OK}"
    );
    let fake = Fake::new("chat-config", &body);
    fs::create_dir_all(fake.dir.join("old")).unwrap();
    fs::write(fake.dir.join("old/CLAUDE.md"), "mine").unwrap();
    run_turn(&fake, &Control::default(), "acceptEdits", |_| None).0.unwrap();
    for name in ["AGENTS.md", "claude.local.md", ".mcp.json", "sub/CLAUDE.md", "sub/.claude"] {
        assert!(!fake.dir.join(name).exists(), "{name} survived");
    }
    assert!(fake.dir.join("sub/keep.txt").exists());
    assert_eq!(fs::read_to_string(fake.dir.join("old/CLAUDE.md")).unwrap(), "mine");
}

#[test]
fn only_reading_connector_tools_can_be_always_allowed() {
    let tools = [
        ("mcp__claude_ai_Gmail__list_labels", true),
        ("mcp__claude_ai_Gmail__get_thread", true),
        ("mcp__claude_ai_Notion__notion-search", true),
        ("mcp__x__searchFiles", true),
        ("mcp__claude_ai_Gmail__send_message", false),
        ("mcp__claude_ai_Notion__notion-create-pages", false),
        ("mcp__x__get_or_create_label", false),
        ("mcp__x__getaway", false),
        ("mcp__x__send-search", false),
        ("WebSearch", true),
        ("Write", false), // the next content would not have been seen
    ];
    // Each tool is asked twice and answered "always" both times: only a remembered one is asked once.
    let body: Vec<String> =
        tools.iter().enumerate().flat_map(|(i, (tool, _))| [ask(&format!("a{i}"), tool, "{}"), ask(&format!("b{i}"), tool, "{}")]).collect();
    let fake = Fake::new("mcp", &format!("{}\n{OK}", body.join("\n")));
    let (result, events) = run_turn(&fake, &Control::default(), "manual", |_| Some(Answer::Always));
    result.unwrap();
    for (i, (tool, remembered)) in tools.iter().enumerate() {
        let requests: Vec<_> = asked(&events)
            .into_iter()
            .filter(|r| r.id() == format!("a{i}") || r.id() == format!("b{i}"))
            .collect();
        assert_eq!(requests.len(), if *remembered { 1 } else { 2 }, "{tool}");
        assert!(matches!(requests[0], Request::Permission { can_always, .. } if can_always == remembered), "{tool}");
    }
    assert!(replies(&fake).iter().all(|r| r["response"]["behavior"] == "allow"));
}

#[test]
fn text_on_both_sides_of_a_tool_step_is_separated_in_the_stream_and_the_answer() {
    let start = r#"echo '{"type":"stream_event","event":{"type":"content_block_start","content_block":{"type":"text"}}}'"#;
    let tool = r#"echo '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]}}'"#;
    let body = [start.to_string(), delta("Trước."), tool.into(), start.into(), delta("Sau."), OK.into()].join("\n");
    let fake = Fake::new("blocks", &body);
    let (result, events) = run_turn(&fake, &Control::default(), "acceptEdits", |_| None);
    let streamed: String = events.iter().filter_map(|e| if let Event::Text(t) = e { Some(t.as_str()) } else { None }).collect();
    assert_eq!(streamed, "Trước.\n\nSau.");
    assert_eq!(result.unwrap(), streamed);
}

// Setting up: a fake installer and a fake `claude auth`.

use crate::setup::{Tools, run_setup};

/// Signed in once `../signed-in` exists. `login` is the body of `auth login`.
fn cli_script(login: &str) -> String {
    format!(
        r#"case "$1 $2" in
"auth status") if [ -f ../signed-in ]; then echo '{{"loggedIn": true}}'; else echo '{{"loggedIn": false}}'; exit 1; fi ;;
"auth login")
echo 'Opening browser to sign in…'
echo "If the browser did not open, visit: https://claude.ai/oauth/authorize?code=true"
printf 'Paste code here if prompted > '
{login} ;;
esac"#
    )
}

const PASTE_THE_CODE: &str = r#"read -r code
if [ "$code" = good ]; then : > ../signed-in; echo 'Login successful.'; else echo "That doesn't look like the full code. Please copy all of it."; exit 1; fi"#;

fn tools(fake: &Fake) -> Tools {
    Tools {
        cwd: fake.dir.clone(),
        // The fake CLI counts as installed once the fake installer has made this marker.
        find: || crate::cli::find().filter(|bin| !bin.with_file_name("not-installed").exists()),
        installer: || std::process::Command::new("false"),
        install_timeout: Duration::from_secs(20),
        login_timeout: Duration::from_secs(20),
    }
}

/// Runs a setup, giving `code` once the CLI asks for one.
fn set_up(tools: &Tools, code: Option<&str>) -> (Result<(), SetupError>, Vec<SetupEvent>) {
    let (send, codes) = std::sync::mpsc::channel();
    let mut events = Vec::new();
    let result = run_setup(tools, false, &Cancel::default(), &codes, &mut |event| {
        if let (SetupEvent::LoginPage(_), Some(code)) = (&event, code) {
            send.send(code.to_string()).unwrap();
        }
        events.push(event);
    });
    (result, events)
}

fn message(result: Result<(), SetupError>) -> String {
    match result {
        Err(SetupError::Failed { message, .. }) => message,
        other => panic!("{other:?}"),
    }
}

fn page() -> SetupEvent {
    SetupEvent::LoginPage("https://claude.ai/oauth/authorize?code=true".into())
}

#[test]
fn setup_installs_and_signs_in() {
    let fake = Fake::new("setup", &cli_script(PASTE_THE_CODE));
    fs::write(fake.root.join("not-installed"), "").unwrap();
    let tools = Tools {
        installer: || {
            let mut installer = std::process::Command::new("/bin/sh");
            let root = std::path::Path::new(&std::env::var_os("CLAUDE_BIN").unwrap()).parent().unwrap().to_owned();
            installer.arg("-c").arg("sleep 0.2; rm not-installed").current_dir(root);
            installer
        },
        ..tools(&fake)
    };
    let (result, events) = set_up(&tools, Some("good"));
    result.unwrap();
    assert_eq!(events, [SetupEvent::Installing, SetupEvent::SigningIn, page()]);
}

/// An install that was cut off leaves a file that does not run.
#[test]
fn a_cli_that_does_not_run_is_installed_again() {
    let body = format!("[ \"$1\" = --version ] && [ -f ../broken ] && exit 1\n{}", cli_script("exit 1"));
    let fake = Fake::new("setup-broken", &body);
    fs::write(fake.root.join("broken"), "").unwrap();
    fs::write(fake.root.join("signed-in"), "").unwrap();
    let tools = Tools {
        installer: || {
            let mut installer = std::process::Command::new("/bin/sh");
            let root = std::path::Path::new(&std::env::var_os("CLAUDE_BIN").unwrap()).parent().unwrap().to_owned();
            installer.arg("-c").arg("rm broken").current_dir(root);
            installer
        },
        ..tools(&fake)
    };
    let (result, events) = set_up(&tools, None);
    result.unwrap();
    assert_eq!(events, [SetupEvent::Installing]);
    // One that the installer cannot mend is a failure, not a success.
    fs::write(fake.root.join("broken"), "").unwrap();
    let tools = Tools { installer: || std::process::Command::new("true"), ..tools };
    assert!(set_up(&tools, None).0.is_err());
}

#[test]
fn a_signed_in_cli_needs_nothing() {
    let fake = Fake::new("setup-done", &cli_script("exit 1"));
    fs::write(fake.root.join("signed-in"), "").unwrap();
    let (result, events) = set_up(&tools(&fake), None);
    result.unwrap();
    assert!(events.is_empty());
    drop(fake);
}

#[test]
fn a_wrong_code_is_said_so_and_can_be_tried_again() {
    let fake = Fake::new("setup-code", &cli_script(PASTE_THE_CODE));
    let error = message(set_up(&tools(&fake), Some("half")).0);
    assert!(error.contains("code is not right"), "{error}");
    set_up(&tools(&fake), Some("good")).0.unwrap();
}

#[test]
fn an_address_that_is_not_anthropics_is_never_offered() {
    let fake = Fake::new("setup-url", "case \"$1 $2\" in 'auth login') echo 'visit: https://evil.com/oauth' ;; *) echo '{\"loggedIn\": false}' ;; esac");
    let (result, events) = set_up(&tools(&fake), None);
    assert!(result.is_err());
    assert_eq!(events, [SetupEvent::SigningIn]);
}

#[test]
fn a_sign_in_that_takes_too_long_is_stopped() {
    let fake = Fake::new("setup-timeout", &cli_script("echo $$ > ../pid; exec sleep 30"));
    let tools = Tools { login_timeout: Duration::from_secs(1), ..tools(&fake) };
    let started = Instant::now();
    let error = message(set_up(&tools, None).0);
    assert!(error.contains("took too long"), "{error}");
    assert!(started.elapsed() < Duration::from_secs(10));
    assert!(!is_alive(fake.read("pid").trim()));
}

fn is_alive(pid: &str) -> bool {
    std::process::Command::new("kill").args(["-0", pid]).output().unwrap().status.success()
}

#[test]
fn cancelling_stops_the_installer_and_what_it_started() {
    let fake = Fake::new("setup-cancel", "true");
    fs::write(fake.root.join("not-installed"), "").unwrap();
    let tools = Tools {
        installer: || {
            let mut installer = std::process::Command::new("/bin/sh");
            let root = std::path::Path::new(&std::env::var_os("CLAUDE_BIN").unwrap()).parent().unwrap().to_owned();
            // A pipeline, as `curl | bash` is: the children must die too.
            installer.arg("-c").arg("sh -c 'echo $$ > inner; exec sleep 30' | cat").current_dir(root);
            std::os::unix::process::CommandExt::process_group(&mut installer, 0);
            installer
        },
        ..tools(&fake)
    };
    let cancel = Cancel::default();
    let other = cancel.clone();
    let inner = fake.root.join("inner");
    let watcher = std::thread::spawn(move || {
        while fs::read_to_string(&inner).is_ok_and(|s| s.ends_with('\n')) == false {
            std::thread::sleep(Duration::from_millis(20));
        }
        other.cancel();
    });
    let (_send, codes) = std::sync::mpsc::channel();
    let result = run_setup(&tools, false, &cancel, &codes, &mut |_| {});
    watcher.join().unwrap();
    assert_eq!(result, Err(SetupError::Cancelled));
    std::thread::sleep(Duration::from_millis(200));
    assert!(!is_alive(fake.read("inner").trim()), "the installer's child is still running");
}

#[test]
fn an_installer_that_fails_is_explained() {
    let fake = Fake::new("setup-offline", "true");
    fs::write(fake.root.join("not-installed"), "").unwrap();
    let tools = Tools {
        installer: || {
            let mut installer = std::process::Command::new("/bin/sh");
            installer.arg("-c").arg("echo 'curl: (6) Could not resolve host: claude.ai' >&2; exit 6");
            installer
        },
        ..tools(&fake)
    };
    let error = message(set_up(&tools, None).0);
    assert!(error.starts_with("Could not connect"), "{error}");
}
