//! Rust side of swift/ABI.swift.
use crate::{Display, Event, Kind, Options, Permission, Track};
use anyhow::{Context, Result, anyhow};
use recap_lang::{Lang, tr};
use std::ffi::{CStr, CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::ptr::{NonNull, null_mut};

#[path = "macos_media.rs"]
pub mod media;

type Callback = extern "C" fn(*mut c_void, i32, *const f32, usize, *const c_char);
type OnEvent = Box<dyn Fn(Event) + Send + Sync>;

unsafe extern "C" {
    fn recap_set_vietnamese(vietnamese: bool);
    fn recap_free(text: *mut c_char);
    fn recap_permission(mic: bool) -> i32;
    fn recap_request_permission(mic: bool) -> i32;
    fn recap_displays(error: *mut *mut c_char) -> *mut c_char;
    fn recap_start(display: u32, video: *const c_char, shots: *const c_char, context: *mut c_void, callback: Callback, error: *mut *mut c_char) -> *mut c_void;
    fn recap_stop(handle: *mut c_void, error: *mut *mut c_char) -> f64;
}

/// Takes ownership of a string made by Swift.
fn take(text: *mut c_char) -> Option<String> {
    if text.is_null() {
        return None;
    }
    let owned = unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned();
    unsafe { recap_free(text) };
    Some(owned)
}

fn failure(error: *mut c_char) -> anyhow::Error {
    anyhow!(take(error).unwrap_or_else(|| tr!("Could not record the screen.", "Không ghi được màn hình.").into()))
}

fn c_path(path: &Path) -> Result<CString> {
    CString::new(path.as_os_str().as_encoded_bytes()).context(tr!("The folder for saving this meeting is not valid.", "Đường dẫn lưu cuộc họp không hợp lệ."))
}

fn to_permission(code: i32) -> Permission {
    match code {
        0 => Permission::Granted,
        1 => Permission::Denied,
        _ => Permission::Undetermined,
    }
}

/// Swift words its messages in the language of the latest call.
fn follow_language() { unsafe { recap_set_vietnamese(recap_lang::get() == Lang::Vi) } }

pub fn permission(kind: Kind) -> Permission { to_permission(unsafe { recap_permission(kind == Kind::Mic) }) }
pub fn request_permission(kind: Kind) -> Permission { to_permission(unsafe { recap_request_permission(kind == Kind::Mic) }) }

pub fn displays() -> Result<Vec<Display>> {
    follow_language();
    let mut error = null_mut();
    let json = take(unsafe { recap_displays(&mut error) }).ok_or_else(|| failure(error))?;
    serde_json::from_str(&json).context(tr!("Could not read the list of screens.", "Không đọc được danh sách màn hình."))
}

extern "C" fn on_event(context: *mut c_void, kind: i32, pcm: *const f32, count: usize, message: *const c_char) {
    // A panic must not cross into Swift: it would abort the app and end the recording.
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let callback = unsafe { &*(context as *const OnEvent) };
        let samples = || unsafe { std::slice::from_raw_parts(pcm, count) };
        callback(match kind {
            0 => Event::Audio { track: Track::Mic, pcm: samples() },
            1 => Event::Audio { track: Track::System, pcm: samples() },
            _ => Event::Interrupted(unsafe { CStr::from_ptr(message) }.to_string_lossy().into_owned()),
        });
    }));
}

pub struct Recorder {
    /// None once stopped.
    handle: Option<NonNull<c_void>>,
    context: *mut OnEvent,
}
// The Swift object synchronizes on its own queue, and the callback is Send + Sync.
unsafe impl Send for Recorder {}
unsafe impl Sync for Recorder {}

impl Recorder {
    pub fn start(o: Options, callback: OnEvent) -> Result<Recorder> {
        let (video, shots) = (c_path(&o.video_path)?, c_path(&o.shots_dir)?);
        let context = Box::into_raw(Box::new(callback));
        follow_language();
        let mut error = null_mut();
        let handle = unsafe {
            recap_start(o.display_id.unwrap_or(0), video.as_ptr(), shots.as_ptr(), context.cast(), on_event, &mut error)
        };
        match NonNull::new(handle) {
            Some(handle) => Ok(Recorder { handle: Some(handle), context }),
            None => {
                // An event may still be on its way after a failed start, so the callback is left in memory.
                Err(failure(error))
            }
        }
    }

    pub fn stop(mut self) -> Result<f64> { self.close().unwrap_or(Ok(0.0)) }

    fn close(&mut self) -> Option<Result<f64>> {
        let handle = self.handle.take()?;
        follow_language();
        let mut error = null_mut();
        let seconds = unsafe { recap_stop(handle.as_ptr(), &mut error) };
        // No event is sent once recap_stop has returned.
        drop(unsafe { Box::from_raw(self.context) });
        Some(if seconds < 0.0 { Err(failure(error)) } else { Ok(seconds) })
    }
}

impl Drop for Recorder {
    /// Closes the file when the recorder is dropped without `stop`.
    fn drop(&mut self) { self.close(); }
}

#[cfg(test)]
#[path = "macos_tests.rs"]
mod tests;
