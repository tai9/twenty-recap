//! Types shared with the UI. Keep in sync with src/api/types.ts.
use crate::languages;
use recap_lang::Lang;
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Speaker {
    Me,
    Others,
    /// From a file with everyone on one track.
    Unknown,
}

/// What a meeting was made from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    #[default]
    Video,
    Audio,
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

/// Saved as meeting.json (`has_video` and `has_audio` are recomputed when read).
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
    /// There is an audio.m4a to listen to: only for an audio file that was imported.
    #[serde(default)]
    pub has_audio: bool,
    #[serde(default)]
    pub media_kind: MediaKind,
    /// None: recorded by the app. Else it comes from a file of the user, which may be years older.
    #[serde(default)]
    pub imported_at: Option<String>,
    /// What is spoken in it, and what its recap is written in: a code of `languages::LANGUAGES`, or one that only a later
    /// version of the app knows.
    #[serde(default = "before_languages")]
    pub language: String,
}

/// Meetings recorded before there was a choice are Vietnamese.
fn before_languages() -> String {
    "vi".into()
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
    pub audio_path: Option<String>,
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
    /// The language of the UI. None follows the machine.
    #[serde(deserialize_with = "known_language")]
    pub language: Option<Lang>,
    /// The language of the last recording. None until there is one.
    #[serde(deserialize_with = "known_meeting_language")]
    pub meeting_language: Option<String>,
    /// Whether Record asks for the meeting's language each time.
    pub ask_language: bool,
    /// Whether the app looks for a new version by itself.
    pub auto_update: bool,
}

/// A language this version does not know, such as one of a later version, counts as not chosen.
fn known_language<'de, D: Deserializer<'de>>(value: D) -> Result<Option<Lang>, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(value)?).unwrap_or_default())
}

fn known_meeting_language<'de, D: Deserializer<'de>>(value: D) -> Result<Option<String>, D::Error> {
    let code: Option<String> = serde_json::from_value(serde_json::Value::deserialize(value)?).unwrap_or_default();
    Ok(code.filter(|code| languages::find(code).is_ok()))
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            glossary: String::new(),
            video_retention_days: 14,
            chat_model: ChatModel::default(),
            chat_mode: ChatMode::default(),
            save_folder: None,
            language: None,
            meeting_language: None,
            ask_language: true,
            auto_update: true,
        }
    }
}
