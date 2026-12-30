//! The two-way stream-json protocol of a chat turn: the message goes in, permission requests and questions come
//! out and are answered on stdin while it stays open.
use crate::cli::{self, Process, RunError, Stream};
use crate::{Answer, Control, Event, Question, Request, Step, StepStatus, Turn};
use recap_lang::{tr, trf};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::process::ChildStdin;
use std::sync::mpsc::Receiver;

/// Long inputs are cut in what the user is shown; commands never are.

fn text_of<'a>(input: &'a Value, key: &str) -> &'a str {
    input[key].as_str().unwrap_or_default()
}

fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_string(),
    }
}

fn label(tool: &str) -> String {
    if let Some((server, name)) = tool.strip_prefix("mcp__").and_then(|t| t.split_once("__")) {
        let server = server.trim_start_matches("claude_ai_").replace('_', " ");
        let name: Vec<String> = name
            .split(['_', '-'])
            .map(|w| {
                let mut chars = w.chars();
                chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
            })
            .collect();
        return format!("{server}: {}", name.join(" "));
    }
    match tool {
        "Bash" | "PowerShell" => tr!("Run a command", "Chạy lệnh"),
        "Write" => tr!("Create file", "Tạo file"),
        "Edit" | "NotebookEdit" => tr!("Edit file", "Sửa file"),
        "Read" => tr!("Read file", "Đọc file"),
        "Glob" | "Grep" => tr!("Search in files", "Tìm trong file"),
        "WebSearch" => tr!("Search the web", "Tìm trên web"),
        "WebFetch" => tr!("Read a web page", "Đọc trang web"),
        "Skill" => tr!("Use a skill", "Dùng skill"),
        "Task" | "Agent" => tr!("Hand work to a helper", "Giao việc cho trợ lý phụ"),
        "ToolSearch" => tr!("Find a tool", "Tìm công cụ"),
        "AskUserQuestion" => tr!("Ask you", "Hỏi bạn"),
        other => other,
    }
    .to_string()
}

/// The one line under a step.
fn summary(tool: &str, input: &Value) -> String {
    let file = |key| Path::new(text_of(input, key)).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let line = match tool {
        "Bash" | "PowerShell" => text_of(input, "command").to_string(),
        "Write" | "Edit" | "Read" => file("file_path"),
        "Glob" | "Grep" => text_of(input, "pattern").to_string(),
        "WebSearch" | "ToolSearch" => text_of(input, "query").to_string(),
        "WebFetch" => text_of(input, "url").to_string(),
        "Skill" => text_of(input, "skill").to_string(),
        "Task" | "Agent" => text_of(input, "description").to_string(),
        _ => String::new(),
    };
    cut(&line, 200)
}

/// Everything the user needs to see before allowing a call.
/// Everything Claude asks to do, uncut: the user approves what is shown here.
fn request_detail(tool: &str, input: &Value) -> String {
    let readable = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_string);
    // Fields without a place of their own below are still listed, such as a command that asks to leave the sandbox.
    let others = |shown: &[&str]| -> String {
        let fields = input.as_object().into_iter().flatten().filter(|(k, _)| !shown.contains(&k.as_str()));
        fields.map(|(k, v)| format!("\n{k}: {}", readable(v))).collect()
    };
    match tool {
        "Bash" | "PowerShell" => format!("{}{}", text_of(input, "command"), others(&["command", "description"])),
        "Write" => format!(
            "{}{}\n\n{}",
            text_of(input, "file_path"),
            others(&["file_path", "content"]),
            text_of(input, "content")
        ),
        "Edit" => trf!(
            "{}{}\n\nReplace:\n{}\n\nWith:\n{}",
            "{}{}\n\nThay:\n{}\n\nBằng:\n{}",
            text_of(input, "file_path"),
            others(&["file_path", "old_string", "new_string"]),
            text_of(input, "old_string"),
            text_of(input, "new_string")
        ),
        _ => others(&[]).trim_start().to_string(),
    }
}

/// What "always allow" remembers: only what the user saw. None: it cannot be offered.
fn rule(tool: &str, input: &Value) -> Option<String> {
    let key = match tool {
        "Bash" | "PowerShell" if input["dangerouslyDisableSandbox"] == true => return None,
        "Bash" | "PowerShell" => "command",
        "Read" => "file_path",
        // The content differs every time. Files of the meeting are free in "edits" mode.
        "Write" | "Edit" | "NotebookEdit" => return None,
        "WebFetch" => "url",
        "WebSearch" | "ToolSearch" => return Some(tool.to_string()),
        // The same question to the same connector.
        _ => return reads_only(tool).then(|| format!("{tool}\0{input}")),
    };
    let target = text_of(input, key);
    (!target.is_empty()).then(|| format!("{tool}\0{target}"))
}

/// Whether this is a connector tool that only reads. One that writes or sends is asked about every time, so only
/// names that start with a reading verb count, possibly after the server's own name (`notion-search`).
fn reads_only(tool: &str) -> bool {
    let Some((server, name)) = tool.strip_prefix("mcp__").and_then(|t| t.split_once("__")) else { return false };
    let server = server.to_lowercase();
    let name = match name.split_once(['-', '_']) {
        Some((first, rest)) if server.split('_').any(|word| word.eq_ignore_ascii_case(first)) => rest,
        _ => name,
    };
    // `get_or_create` and the like also write.
    let writes = name.to_lowercase().split(['-', '_']).any(|w| ["create", "update", "delete", "send", "write", "remove"].contains(&w));
    !writes
        && ["list", "get", "search", "read", "fetch", "query"].iter().any(|verb| {
            name.strip_prefix(verb).is_some_and(|rest| rest.chars().next().is_none_or(|c| !c.is_ascii_lowercase()))
        })
}

fn send(stdin: &mut Option<ChildStdin>, message: &Value) {
    // A CLI that is gone shows up as the end of its output.
    if let Some(stdin) = stdin {
        let _ = writeln!(stdin, "{message}").and_then(|()| stdin.flush());
    }
}

fn respond(stdin: &mut Option<ChildStdin>, id: &str, response: Value) {
    send(stdin, &json!({ "type": "control_response", "response": { "subtype": "success", "request_id": id, "response": response } }));
}

fn allow(stdin: &mut Option<ChildStdin>, id: &str, input: &Value) {
    respond(stdin, id, json!({ "behavior": "allow", "updatedInput": input }));
}

struct Waiting {
    input: Value,
    /// None for a question.
    rule: Option<String>,
}

#[derive(Default)]
struct Session {
    waiting: HashMap<String, Waiting>,
    steps: HashMap<String, Step>,
}

impl Session {
    fn message(&mut self, value: Value, stdin: &mut Option<ChildStdin>, control: &Control, on_event: &mut dyn FnMut(Event)) {
        let id = value["request_id"].as_str().unwrap_or_default().to_string();
        match value["type"].as_str() {
            Some("control_request") if value["request"]["subtype"] == "can_use_tool" => {
                self.ask(id, &value["request"], stdin, control, on_event)
            }
            // Never leave the CLI waiting for something we do not handle.
            Some("control_request") => send(
                stdin,
                &json!({ "type": "control_response", "response": { "subtype": "error", "request_id": id, "error": "Unsupported" } }),
            ),
            Some("control_cancel_request") => {
                if self.waiting.remove(&id).is_some() {
                    on_event(Event::Closed(id));
                }
            }
            Some(role @ ("assistant" | "user")) => {
                for block in value["message"]["content"].as_array().into_iter().flatten() {
                    if role == "assistant" && block["type"] == "tool_use" {
                        let tool = text_of(block, "name");
                        let step = Step {
                            id: text_of(block, "id").to_string(),
                            label: label(tool),
                            detail: summary(tool, &block["input"]),
                            status: StepStatus::Running,
                        };
                        self.steps.insert(step.id.clone(), step.clone());
                        on_event(Event::Step(step));
                    } else if block["type"] == "tool_result"
                        && let Some(mut step) = self.steps.remove(text_of(block, "tool_use_id"))
                    {
                        step.status = if block["is_error"] == true { StepStatus::Error } else { StepStatus::Ok };
                        on_event(Event::Step(step));
                    }
                }
            }
            _ => {}
        }
    }

    fn ask(&mut self, id: String, request: &Value, stdin: &mut Option<ChildStdin>, control: &Control, on_event: &mut dyn FnMut(Event)) {
        let tool = text_of(request, "tool_name");
        let input = request["input"].clone();
        let (shown, rule) = if tool == "AskUserQuestion" {
            let questions: Vec<Question> = serde_json::from_value(input["questions"].clone()).unwrap_or_default();
            (Request::Question { id: id.clone(), questions }, None)
        } else {
            // Without a rule, an "always" answer counts for this call only.
            let rule = rule(tool, &input);
            if rule.as_ref().is_some_and(|r| lock(control).contains(r)) {
                return allow(stdin, &id, &input);
            }
            let (title, detail) = (label(tool), request_detail(tool, &input));
            let shown = Request::Permission { id: id.clone(), title, detail, can_always: rule.is_some() };
            (shown, rule)
        };
        self.waiting.insert(id, Waiting { input, rule });
        on_event(Event::Ask(shown));
    }

    fn answer(&mut self, id: String, answer: Answer, stdin: &mut Option<ChildStdin>, control: &Control, on_event: &mut dyn FnMut(Event)) {
        let Some(Waiting { mut input, rule }) = self.waiting.remove(&id) else { return };
        match answer {
            Answer::Allow => allow(stdin, &id, &input),
            Answer::Always => {
                allow(stdin, &id, &input);
                if let Some(rule) = rule {
                    lock(control).insert(rule.clone());
                    // Others already waiting for the same thing are covered too.
                    let same: Vec<String> =
                        self.waiting.iter().filter(|(_, w)| w.rule.as_ref() == Some(&rule)).map(|(id, _)| id.clone()).collect();
                    for other in same {
                        self.answer(other, Answer::Allow, stdin, control, on_event);
                    }
                }
            }
            Answer::Deny => respond(stdin, &id, json!({ "behavior": "deny", "message": tr!("The user declined.", "Người dùng từ chối.") })),
            Answer::Questions(answers) => {
                input["answers"] = json!(answers);
                allow(stdin, &id, &input);
            }
        }
        on_event(Event::Closed(id));
    }
}

fn lock(control: &Control) -> std::sync::MutexGuard<'_, std::collections::HashSet<String>> {
    control.allowed.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn run(
    dir: &Path,
    session_args: &[&str],
    text: &str,
    turn: &Turn,
    control: &Control,
    answers: &Receiver<(String, Answer)>,
    on_event: &mut dyn FnMut(Event),
) -> Result<cli::Done, RunError> {
    if control.cancel.is_cancelled() {
        return Err(RunError::Cancelled);
    }
    // Both end up on the command line: only what we know gets there.
    let mode = ["manual", "acceptEdits", "auto"].into_iter().find(|m| *m == turn.mode).unwrap_or("manual");
    let model = turn.model.filter(|m| ["opus", "sonnet", "haiku"].contains(m));
    // The user's own settings, skills and connectors stay on: this is Claude Code as they know it.
    let mut args = vec![
        "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose",
        "--include-partial-messages", "--permission-prompt-tool", "stdio", "--permission-mode", mode,
        "--system-prompt-snapshot", "off",
    ];
    if let Some(model) = model {
        args.extend(["--model", model]);
    }
    args.extend(session_args);
    let mut process = Process::start(dir, &args)?;
    let mut stdin = process.stdin.take();
    send(&mut stdin, &json!({ "type": "user", "message": { "role": "user", "content": [{ "type": "text", "text": text }] } }));

    let mut stream = Stream::default();
    let mut session = Session::default();
    loop {
        if control.cancel.is_cancelled() {
            return Err(RunError::Cancelled);
        }
        while let Ok((id, answer)) = answers.try_recv() {
            session.answer(id, answer, &mut stdin, control, on_event);
        }
        match process.next(stream.result.is_some()) {
            Ok(Some(line)) => {
                let message = stream.read(&line, &mut |t| on_event(Event::Text(t.to_string())));
                if let Some(value) = message {
                    session.message(value, &mut stdin, control, on_event);
                }
                // The turn is over: closing stdin lets the CLI exit.
                if stream.result.is_some() {
                    stdin = None;
                }
            }
            Ok(None) => {}
            Err(()) => break,
        }
    }
    let done = process.outcome(stream, &mut |t| on_event(Event::Text(t.to_string())));
    if control.cancel.is_cancelled() { Err(RunError::Cancelled) } else { done }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_permission_shows_the_whole_input() {
        let long = "x".repeat(20_000) + "END";
        assert!(request_detail("Write", &json!({ "file_path": "/m/a", "content": long })).ends_with("END"));
        assert!(request_detail("mcp__x__send", &json!({ "body": long })).ends_with("END"));
        let bash = request_detail("Bash", &json!({ "command": "ls", "dangerouslyDisableSandbox": true }));
        assert_eq!(bash, "ls\ndangerouslyDisableSandbox: true");
    }

    /// Claude Code runs commands through PowerShell on a Windows without Git Bash.
    #[test]
    fn a_powershell_command_is_treated_like_a_bash_one() {
        let input = json!({ "command": "ls", "description": "list" });
        assert_eq!(label("PowerShell"), "Run a command");
        assert_eq!(summary("PowerShell", &input), "ls");
        assert_eq!(request_detail("PowerShell", &input), "ls");
        assert!(rule("PowerShell", &input).is_some());
        assert_ne!(rule("PowerShell", &input), rule("Bash", &input));
        assert_eq!(rule("PowerShell", &json!({ "command": "ls", "dangerouslyDisableSandbox": true })), None);
    }

    #[test]
    fn always_is_limited_to_what_the_user_saw() {
        let read = |path: &str| rule("Read", &json!({ "file_path": path }));
        assert!(read("/m/a.csv").is_some());
        assert_ne!(read("/m/a.csv"), read("/Users/me/.zshrc"));
        // The next content would go unseen.
        for tool in ["Write", "Edit", "NotebookEdit"] {
            assert_eq!(rule(tool, &json!({ "file_path": "/m/a.csv", "notebook_path": "/m/a.ipynb", "content": "x" })), None);
        }
        assert_ne!(rule("WebFetch", &json!({ "url": "https://a.com" })), rule("WebFetch", &json!({ "url": "https://b.com" })));
        // Nothing to pin the choice to, an unknown tool, or a command that leaves the sandbox: ask every time.
        let search = |q: &str| rule("mcp__claude_ai_Gmail__search_threads", &json!({ "query": q }));
        assert!(search("a").is_some());
        assert_ne!(search("a"), search("b"));
        assert_eq!(rule("Read", &json!({})), None);
        assert_eq!(rule("Task", &json!({ "prompt": "x" })), None);
        assert_eq!(rule("Bash", &json!({ "command": "ls", "dangerouslyDisableSandbox": true })), None);
    }
}
