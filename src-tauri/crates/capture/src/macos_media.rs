//! Rust side of swift/Media.swift.
use super::{c_path, follow_language, take};
use crate::media::Info;
use anyhow::{Context, Result, anyhow};
use recap_lang::tr;
use std::ffi::{c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::ptr::{NonNull, null, null_mut};

type Receive = extern "C" fn(*mut c_void, *const f32, usize);
type GoOn = extern "C" fn(*mut c_void, f64) -> bool;
type Work = unsafe extern "C" fn(*const c_char, *const c_char, *mut c_void, GoOn, *mut *mut c_char) -> bool;

unsafe extern "C" {
    fn recap_media_info(path: *const c_char, error: *mut *mut c_char) -> *mut c_char;
    fn recap_sound_open(path: *const c_char, copy: *const c_char, error: *mut *mut c_char) -> *mut c_void;
    fn recap_sound_next(handle: *mut c_void, context: *mut c_void, receive: Receive, error: *mut *mut c_char) -> i32;
    fn recap_sound_close(handle: *mut c_void);
    fn recap_media_screenshots(path: *const c_char, dir: *const c_char, context: *mut c_void, go_on: GoOn, error: *mut *mut c_char) -> bool;
    fn recap_media_convert(path: *const c_char, to: *const c_char, context: *mut c_void, go_on: GoOn, error: *mut *mut c_char) -> bool;
    // From the system.
    fn clonefile(from: *const c_char, to: *const c_char, flags: u32) -> i32;
    fn chflags(path: *const c_char, flags: u32) -> i32;
    fn chmod(path: *const c_char, mode: u16) -> i32;
}

fn failure(error: *mut c_char) -> anyhow::Error {
    anyhow!(take(error).unwrap_or_else(|| tr!("This file cannot be opened.", "Không mở được tệp này.").into()))
}

pub fn info(path: &Path) -> Result<Info> {
    follow_language();
    let mut error = null_mut();
    let json = take(unsafe { recap_media_info(c_path(path)?.as_ptr(), &mut error) }).ok_or_else(|| failure(error))?;
    serde_json::from_str(&json).context("media info")
}

pub struct Sound(NonNull<c_void>);
// Used by one thread at a time.
unsafe impl Send for Sound {}

extern "C" fn receive(context: *mut c_void, pcm: *const f32, count: usize) {
    if count > 0 {
        unsafe { &mut *(context as *mut Vec<f32>) }.extend_from_slice(unsafe { std::slice::from_raw_parts(pcm, count) });
    }
}

impl Sound {
    pub fn open(path: &Path, copy: Option<&Path>) -> Result<Sound> {
        follow_language();
        let (path, copy, mut error) = (c_path(path)?, copy.map(c_path).transpose()?, null_mut());
        let handle = unsafe { recap_sound_open(path.as_ptr(), copy.as_ref().map_or(null(), |c| c.as_ptr()), &mut error) };
        NonNull::new(handle).map(Sound).ok_or_else(|| failure(error))
    }

    pub fn next(&mut self) -> Result<Option<Vec<f32>>> {
        let (mut pcm, mut error) = (Vec::new(), null_mut());
        match unsafe { recap_sound_next(self.0.as_ptr(), (&raw mut pcm).cast(), receive, &mut error) } {
            1 => Ok(Some(pcm)),
            0 => Ok(None),
            _ => Err(failure(error)),
        }
    }

    /// Dropping it closes the copy.
    pub fn finish(&mut self) -> Result<()> { Ok(()) }
}

impl Drop for Sound {
    fn drop(&mut self) { unsafe { recap_sound_close(self.0.as_ptr()) } }
}

/// `context` is a `&mut dyn FnMut(f64) -> bool`. A panic in it must not cross into Swift: it would abort the app.
extern "C" fn go_on(context: *mut c_void, time: f64) -> bool {
    catch_unwind(AssertUnwindSafe(|| unsafe { (*(context as *mut &mut dyn FnMut(f64) -> bool))(time) })).unwrap_or(false)
}

fn run(work: Work, path: &Path, to: &Path, mut callback: &mut dyn FnMut(f64) -> bool) -> Result<()> {
    follow_language();
    let mut error = null_mut();
    let done = unsafe { work(c_path(path)?.as_ptr(), c_path(to)?.as_ptr(), (&raw mut callback).cast(), go_on, &mut error) };
    if done { Ok(()) } else { Err(failure(error)) }
}

pub fn screenshots(path: &Path, dir: &Path, go_on: &mut dyn FnMut(f64) -> bool) -> Result<()> { run(recap_media_screenshots, path, dir, go_on) }
pub fn convert(path: &Path, to: &Path, go_on: &mut dyn FnMut(f64) -> bool) -> Result<()> { run(recap_media_convert, path, to, go_on) }

/// Only on the same APFS disk. Nothing may exist at `to`.
pub fn clone_file(from: &Path, to: &Path) -> bool {
    let (Ok(from), Ok(to)) = (c_path(from), c_path(to)) else { return false };
    unsafe {
        if clonefile(from.as_ptr(), to.as_ptr(), 0) != 0 {
            return false;
        }
        // A locked or read-only original must not give a copy that cannot be deleted.
        chflags(to.as_ptr(), 0);
        chmod(to.as_ptr(), 0o644);
    }
    true
}

#[cfg(test)]
#[path = "macos_media_tests.rs"]
mod tests;
