//! Types shared with the UI. Keep in sync with src/api/types.ts.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Speaker {
    Me,
    Others,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    pub start: f64,
    pub end: f64,
    pub speaker: Speaker,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeetingStatus {
    Recording,
    Transcribing,
    Recapping,
    Ready,
    RecapFailed,
}

/// Saved as meeting.json (`has_video` is recomputed when read).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meeting {
    pub id: String,
    pub title: String,
    pub started_at: String,
    pub duration_sec: f64,
    pub status: MeetingStatus,
    pub error: Option<String>,
    pub has_video: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Shot {
    pub at: f64,
    pub file: String,
    pub path: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepStatus {
    Running,
    Ok,
    Error,
}

/// One tool call of an answer.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatStep {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub status: StepStatus,
}

/// A file made or changed in the meeting folder during a turn.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatFile {
    pub name: String,
    pub path: String,
    pub bytes: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatMessage {
    /// "user" or "assistant".
    pub role: String,
    pub text: String,
    pub at: String,
    /// File names, on the user's messages.
    pub attachments: Vec<String>,
    pub steps: Vec<ChatStep>,
    pub files: Vec<ChatFile>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatModel {
    #[default]
    Default,
    Opus,
    Sonnet,
    Haiku,
}

/// Ask: approve everything that changes something. Edits: files in the meeting folder are free. Auto: Claude Code's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatMode {
    Ask,
    #[default]
    Edits,
    Auto,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingDetail {
    #[serde(flatten)]
    pub meeting: Meeting,
    pub segments: Vec<Segment>,
    pub recap: Option<String>,
    pub chat: Vec<ChatMessage>,
    pub shots: Vec<Shot>,
    pub video_path: Option<String>,
    pub busy: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub glossary: String,
    pub video_retention_days: u32,
    /// The last choices made in the chat.
    pub chat_model: ChatModel,
    pub chat_mode: ChatMode,
    /// Every recording is also copied here. None until the user picks a folder.
    pub save_folder: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            glossary: String::new(),
            video_retention_days: 14,
            chat_model: ChatModel::default(),
            chat_mode: ChatMode::default(),
            save_folder: None,
        }
    }
}
