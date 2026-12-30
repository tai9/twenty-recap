//! Screen, system audio and microphone capture. macOS: Swift (ScreenCaptureKit + AVAssetWriter) behind a C ABI.
//! Windows: Windows.Graphics.Capture, WASAPI and Media Foundation. Other systems: every call returns an error.
use anyhow::Result;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission { Granted, Denied, Undetermined }

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind { Screen, Mic }

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Display { pub id: u32, pub name: String, pub width: u32, pub height: u32, pub is_main: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Track { Mic, System }

pub enum Event<'a> {
    /// 16 kHz mono, continuous from the start of the recording (gaps are filled with silence).
    Audio { track: Track, pcm: &'a [f32] },
    /// Capture ended by itself; `stop` must still be called to close the file.
    Interrupted(String),
}

pub struct Options {
    /// None: the main display.
    pub display_id: Option<u32>,
    pub video_path: PathBuf,
    /// Screenshots taken when the picture changes: HH-MM-SS.jpg.
    pub shots_dir: PathBuf,
}

pub mod media;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(any(windows, test))]
mod shared;
// Not named `windows`: that is the crate with the system API.
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod win;
#[cfg(windows)]
use win as platform;
#[cfg(not(any(target_os = "macos", windows)))]
mod unsupported;
#[cfg(not(any(target_os = "macos", windows)))]
use unsupported as platform;

pub fn permission(kind: Kind) -> Permission { platform::permission(kind) }
/// Blocking: shows the system prompt when undetermined.
/// Screen: macOS answers before the user does, so expect `Undetermined`; the app must be reopened once it is granted.
pub fn request_permission(kind: Kind) -> Permission { platform::request_permission(kind) }
pub fn displays() -> Result<Vec<Display>> { platform::displays() }

/// For the video of a recording that ended with a crash: makes it seekable. Does nothing to a finished video.
/// On an error the video stays as it was. Only Windows needs it; it does nothing on other systems.
pub fn repair_video(path: &Path) -> Result<()> {
    #[cfg(windows)]
    shared::fragments::index(path, None)?;
    let _ = path;
    Ok(())
}

pub struct Recorder(platform::Recorder);
impl Recorder {
    /// Blocking until capture runs. `on_event` is called from capture threads. Works without the mic permission.
    pub fn start(o: Options, on_event: impl Fn(Event) + Send + Sync + 'static) -> Result<Recorder> {
        platform::Recorder::start(o, Box::new(on_event)).map(Recorder)
    }
    /// Blocking until the video file is closed; returns the duration in seconds.
    /// Never call it from `on_event`: it waits for the last event to be handled.
    pub fn stop(self) -> Result<f64> { self.0.stop() }
}
