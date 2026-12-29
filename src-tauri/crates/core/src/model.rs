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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatMessage {
    /// "user" or "assistant".
    pub role: String,
    pub text: String,
    pub at: String,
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
}

impl Default for Settings {
    fn default() -> Self {
        Settings { glossary: String::new(), video_retention_days: 14 }
    }
}
