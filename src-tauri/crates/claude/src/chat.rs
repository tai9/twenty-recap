//! One turn of the in-app chat: a full Claude Code run that may ask for permission or put a question.
use crate::Cancel;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};

pub struct Turn<'a> {
    pub text: &'a str,
    /// A model alias such as "opus"; None leaves the user's default.
    pub model: Option<&'a str>,
    /// "manual", "acceptEdits" or "auto".
    pub mode: &'a str,
}

/// What outlives a single turn. `allowed` belongs to one meeting and is kept while the app runs.
#[derive(Clone, Default)]
pub struct Control {
    pub cancel: Cancel,
    /// "Always allow" choices: tool names, and whole commands for Bash. Never written to any settings file.
    pub allowed: Arc<Mutex<HashSet<String>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StepStatus {
    Running,
    Ok,
    Error,
}

/// One tool call, shown while Claude works. The same id updates it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Step {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub status: StepStatus,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub label: String,
    pub description: String,
}

impl Default for Choice {
    fn default() -> Self {
        Choice { label: String::new(), description: String::new() }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Question {
    pub question: String,
    pub header: String,
    pub multi_select: bool,
    pub options: Vec<Choice>,
}

/// Claude waits until this is answered.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Request {
    Permission {
        id: String,
        title: String,
        detail: String,
        #[serde(rename = "canAlways")]
        can_always: bool,
    },
    Question { id: String, questions: Vec<Question> },
}

impl Request {
    pub fn id(&self) -> &str {
        match self {
            Request::Permission { id, .. } | Request::Question { id, .. } => id,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Answer {
    Allow,
    /// Allow, and do not ask again for this in this meeting's chat.
    Always,
    Deny,
    /// Question text to the chosen label(s) or free text.
    Questions(BTreeMap<String, String>),
}

#[derive(Clone, Debug)]
pub enum Event {
    Text(String),
    Step(Step),
    Ask(Request),
    /// The request with this id no longer waits.
    Closed(String),
}
