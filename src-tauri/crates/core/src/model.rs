//! Types shared with the UI. Keep in sync with src/api/types.ts.
use crate::languages;
use recap_lang::Lang;
use serde::de::DeserializeOwned;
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
    /// The UI reads `MeetingDetail::measurements` instead.
    #[serde(default)]
    pub measured: Measured,
}

/// What was measured while the meeting was made. Nothing for one from before that.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Measured {
    pub transcript_sec: Option<f64>,
    /// Of the last recap that succeeded.
    pub recap: Option<RecapRun>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub input: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub output: u64,
}

/// One run of Claude. What it did not tell is None.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClaudeRun {
    pub seconds: f64,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub tokens: Option<Tokens>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecapRun {
    #[serde(flatten)]
    pub run: ClaudeRun,
    /// How many different ones Claude opened.
    pub screenshots: u32,
    /// Why it was not written the way the user chose. In the language of the UI at that time.
    pub note: Option<String>,
}

/// Seconds.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Speaking {
    pub me: f64,
    pub others: f64,
}

impl Speaking {
    /// None when nobody is told apart.
    pub fn of(segments: &[Segment]) -> Option<Speaking> {
        let of = |who| segments.iter().filter(|s| s.speaker == who).map(|s| (s.end - s.start).max(0.0)).sum();
        let named = segments.iter().any(|s| s.speaker != Speaker::Unknown);
        named.then(|| Speaking { me: of(Speaker::Me), others: of(Speaker::Others) })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Disk {
    pub media_bytes: u64,
    pub shots_bytes: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Measurements {
    #[serde(flatten)]
    pub measured: Measured,
    pub speaking: Option<Speaking>,
    pub disk: Disk,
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
    /// On answers that were finished.
    pub run: Option<ClaudeRun>,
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

/// How hard the model thinks about a recap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecapEffort {
    #[default]
    Default,
    Low,
    Medium,
    High,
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
    pub measurements: Measurements,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub glossary: String,
    pub video_retention_days: u32,
    /// The last choices made in the chat.
    pub chat_model: ChatModel,
    pub chat_mode: ChatMode,
    /// For every new recap. Default leaves it to Claude Code.
    #[serde(deserialize_with = "or_default")]
    pub recap_model: ChatModel,
    #[serde(deserialize_with = "or_default")]
    pub recap_effort: RecapEffort,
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

/// A choice this version does not know, such as one of a later version, counts as not made.
fn or_default<'de, D: Deserializer<'de>, T: Default + DeserializeOwned>(value: D) -> Result<T, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(value)?).unwrap_or_default())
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
            recap_model: ChatModel::default(),
            recap_effort: RecapEffort::default(),
            save_folder: None,
            language: None,
            meeting_language: None,
            ask_language: true,
            auto_update: true,
        }
    }
}
