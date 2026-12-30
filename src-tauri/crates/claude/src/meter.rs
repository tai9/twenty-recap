//! What a run was made with and how much it used, as far as the CLI tells. What it does not tell stays unknown.
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tokens {
    pub input: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub output: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    /// The one that wrote the last message, such as `claude-opus-5-6`.
    pub model: Option<String>,
    /// As Claude Code names it: "low", "medium", "high"...
    pub effort: Option<String>,
    pub tokens: Option<Tokens>,
    /// How many different ones were opened.
    pub screenshots: u32,
    /// For the user: why this is not what was wished for.
    pub note: Option<String>,
}

/// Follows the messages of the main thread.
#[derive(Default)]
pub struct Meter {
    model: Option<String>,
    /// Of the last message with a model.
    message: Option<String>,
    opening: HashMap<String, String>,
    opened: HashSet<String>,
}

impl Meter {
    pub fn message(&mut self, value: &Value) {
        let message = &value["message"];
        let blocks = message["content"].as_array().into_iter().flatten();
        match value["type"].as_str() {
            Some("assistant") => {
                // The CLI signs messages of its own, such as errors, as "<synthetic>".
                if let Some(model) = message["model"].as_str().filter(|m| !m.is_empty() && !m.starts_with('<')) {
                    self.model = Some(model.to_string());
                    self.message = message["id"].as_str().map(str::to_string);
                }
                for block in blocks.filter(|b| b["type"] == "tool_use" && b["name"] == "Read") {
                    if let (Some(id), Some(path)) = (block["id"].as_str(), block["input"]["file_path"].as_str())
                        && let Some(name) = screenshot(path)
                    {
                        self.opening.insert(id.to_string(), name.to_string());
                    }
                }
            }
            Some("user") => {
                for block in blocks.filter(|b| b["type"] == "tool_result") {
                    if let Some(name) = block["tool_use_id"].as_str().and_then(|id| self.opening.remove(id))
                        && block["is_error"] != true
                    {
                        self.opened.insert(name);
                    }
                }
            }
            _ => {}
        }
    }

    /// `result` is the last line of the CLI. `record` is its own record of the session: only that tells the effort.
    pub fn finish(self, result: &Value, record: Option<&Path>) -> Run {
        let effort = record.zip(self.message.as_deref()).and_then(|(file, message)| effort(file, message));
        Run { model: self.model, effort, tokens: tokens(&result["usage"]), screenshots: self.opened.len() as u32, note: None }
    }
}

/// The file name, for a path in the `shots` folder.
fn screenshot(path: &str) -> Option<&str> {
    let mut parts = path.rsplit(['/', '\\']);
    let name = parts.next().filter(|n| n.ends_with(".jpg"))?;
    (parts.next() == Some("shots")).then_some(name)
}

/// All requests of the run together. All four or nothing: a part of them would look like the whole.
fn tokens(usage: &Value) -> Option<Tokens> {
    let count = |name: &str| usage[name].as_u64();
    Some(Tokens {
        input: count("input_tokens")?,
        cache_read: count("cache_read_input_tokens")?,
        cache_write: count("cache_creation_input_tokens")?,
        output: count("output_tokens")?,
    })
}

/// The effort noted next to exactly this message. The format of the file is not documented, so anything unexpected in it
/// means unknown.
fn effort(record: &Path, message: &str) -> Option<String> {
    // The last message is near the end, and long sessions with pictures are large.
    const TAIL: u64 = 4_000_000;
    let mut file = File::open(record).ok()?;
    let start = file.metadata().ok()?.len().saturating_sub(TAIL);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail).ok()?;
    let entries = tail.split(|b| *b == b'\n').rev().filter_map(|line| serde_json::from_slice::<Value>(line).ok());
    let mut own = entries.filter(|e| e["type"] == "assistant" && e["message"]["id"] == message);
    let effort = own.next()?["effort"].as_str()?.to_string();
    // It is shown to the user: a word, not whatever a later version may put there.
    (!effort.is_empty() && effort.len() <= 20 && effort.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')).then_some(effort)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(id: &str, path: &str) -> Value {
        json!({ "type": "tool_use", "id": id, "name": "Read", "input": { "file_path": path } })
    }

    #[test]
    fn a_run_is_measured_from_what_the_cli_says() {
        let mut meter = Meter::default();
        let assistant = |id: &str, model: &str, content: Value| json!({ "type": "assistant", "message": { "id": id, "model": model, "content": content } });
        let result = |id: &str, error: bool| json!({ "type": "tool_result", "tool_use_id": id, "is_error": error });
        meter.message(&assistant("m1", "claude-haiku-4-5", json!([read("1", "/m/transcript.md"), read("2", "/m/shots/00-00-01.jpg")])));
        meter.message(&assistant("m1", "claude-haiku-4-5", json!([read("3", "C:\\m\\shots\\00-00-09.jpg"), read("4", "./shots/gone.jpg"), read("5", "/m/shots/00-00-01.jpg")])));
        meter.message(&json!({ "type": "user", "message": { "content": [result("1", false), result("2", false), result("3", false), result("4", true), result("5", false)] } }));
        meter.message(&json!({ "type": "user", "message": { "content": "text" } }));
        meter.message(&assistant("m2", "claude-opus-5-6", json!([{ "type": "text", "text": "Done" }])));
        meter.message(&assistant("m3", "<synthetic>", json!([])));
        let usage = json!({ "usage": { "input_tokens": 8, "cache_read_input_tokens": 33401, "cache_creation_input_tokens": 9010, "output_tokens": 1352 } });
        let run = meter.finish(&usage, None);
        // The same screenshot twice and one that is not there count once and not at all.
        assert_eq!((run.model.as_deref(), run.effort, run.screenshots), (Some("claude-opus-5-6"), None, 2));
        assert_eq!(run.tokens, Some(Tokens { input: 8, cache_read: 33_401, cache_write: 9_010, output: 1_352 }));
        assert_eq!(Meter::default().finish(&json!({ "usage": { "input_tokens": 8 } }), None), Run::default());
        assert_eq!(Meter::default().finish(&Value::Null, None), Run::default());
    }

    #[test]
    fn the_effort_is_the_one_of_the_same_message_or_unknown() {
        let file = std::env::temp_dir().join(format!("recap-effort-{}.jsonl", std::process::id()));
        let of = |lines: &[Value], message: &str| {
            std::fs::write(&file, lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
            effort(&file, message)
        };
        let entry = |id: &str, effort: Value| json!({ "type": "assistant", "effort": effort, "message": { "id": id } });
        let lines = [entry("old", json!("high")), json!({ "type": "user" }), entry("new", json!("medium")), json!({ "type": "cost-state" })];
        assert_eq!(of(&lines, "new").as_deref(), Some("medium"));
        assert_eq!(of(&lines, "old").as_deref(), Some("high"));
        assert_eq!(of(&lines, "other"), None);
        assert_eq!(of(&[entry("a", Value::Null)], "a"), None);
        assert_eq!(of(&[entry("a", json!("<b>high</b>"))], "a"), None);
        assert_eq!(of(&[entry("a", json!(3))], "a"), None);
        std::fs::remove_file(&file).unwrap();
        assert_eq!(effort(&file, "a"), None);
    }
}
