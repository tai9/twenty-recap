//! Files the user already has, through the Media Foundation source reader. The original is only ever read.
use super::{Com, Log, explain, movie};
use crate::media::Info;
use crate::shared::pcm::{Format, Resampler};
use crate::shared::picture::{Picture, fit, nv12_layout};
use crate::shared::session::{FRAMES_PER_SECOND, Movie};
use crate::shared::shots::{INTERVAL, Shots};
use crate::shared::timeline::{MIX_RATE, TrackTimeline};
use anyhow::{Context, Result, anyhow, bail};
use recap_lang::tr;
use std::cell::RefCell;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantToInt64};
use windows::core::{GUID, HSTRING};

const ALL: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;
const SOURCE: u32 = MF_SOURCE_READER_MEDIASOURCE.0 as u32;
/// A piece this many seconds after the end of the file has a broken time, which must not become hours of silence. The
/// length of the file itself can be a guess that is too short.
const SLACK: f64 = 30.0;

fn unreadable() -> anyhow::Error {
    anyhow!(tr!(
        "This file cannot be opened. It may be damaged, or of a kind that Windows cannot play. MP4, MOV, M4A, MP3 and WAV work.",
        "Không mở được tệp này. Tệp có thể bị hỏng, hoặc thuộc loại Windows không phát được. Các loại dùng được: MP4, MOV, M4A, MP3, WAV."
    ))
}

/// The code goes to the log; the user gets words.
fn refused(what: &str) -> impl Fn(windows::core::Error) -> anyhow::Error {
    move |e| {
        eprintln!("media: {what}: {e}");
        unreadable()
    }
}

/// Fields are released in this order: the reader before Media Foundation and COM.
struct Reader {
    source: IMFSourceReader,
    /// The track a player plays: the first one that is on.
    audio: Option<u32>,
    video: Option<u32>,
    duration: f64,
    _foundation: movie::Foundation,
    _com: Com,
}

impl Reader {
    fn open(path: &Path) -> Result<Reader> {
        let (com, foundation) = (Com::new()?, movie::Foundation::new()?);
        let source = unsafe {
            let options = movie::attributes(1).map_err(refused("options"))?;
            // Some decoders give other colors than the ones asked for below.
            options.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1).map_err(refused("options"))?;
            MFCreateSourceReaderFromURL(&HSTRING::from(path), &options).map_err(refused("open"))?
        };
        let mut reader = Reader { source, audio: None, video: None, duration: 0.0, _foundation: foundation, _com: com };
        let mut audio_is_on = false;
        for stream in 0..64 {
            let kind = match unsafe { reader.source.GetNativeMediaType(stream, 0).and_then(|t| t.GetMajorType()) } {
                Ok(kind) => kind,
                // After the last one.
                Err(e) if e.code() == MF_E_INVALIDSTREAMNUMBER => break,
                Err(_) => continue,
            };
            let on = unsafe { reader.source.GetStreamSelection(stream) }.is_ok_and(|on| on.as_bool());
            if kind == MFMediaType_Audio && (reader.audio.is_none() || on && !audio_is_on) {
                (reader.audio, audio_is_on) = (Some(stream), on);
            } else if kind == MFMediaType_Video && reader.video.is_none() {
                reader.video = Some(stream);
            }
        }
        reader.duration = unsafe { reader.source.GetPresentationAttribute(SOURCE, &MF_PD_DURATION).and_then(|v| PropVariantToInt64(&v)) }.map_or(0.0, |t| t as f64 / 1e7);
        Ok(reader)
    }

    /// Of the file itself, before decoding.
    fn native(&self, stream: u32) -> Option<GUID> {
        unsafe { self.source.GetNativeMediaType(stream, 0).and_then(|t| t.GetGUID(&MF_MT_SUBTYPE)) }.ok()
    }

    fn protected(&self) -> bool {
        let flagged = |stream| unsafe { self.source.GetPresentationAttribute(stream, &MF_SD_PROTECTED) }.is_ok_and(|v| u32::try_from(&v).is_ok_and(|v| v != 0));
        [self.audio, self.video].into_iter().flatten().any(flagged)
    }

    /// From now on `read` gives this stream decoded as the first of `kinds` that Windows can do, and no other stream.
    fn decode(&self, stream: u32, major: &GUID, kinds: &[&GUID]) -> windows::core::Result<()> {
        unsafe {
            self.source.SetStreamSelection(ALL, false)?;
            self.source.SetStreamSelection(stream, true)?;
            let mut result = Ok(());
            for kind in kinds {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, major)?;
                t.SetGUID(&MF_MT_SUBTYPE, *kind)?;
                result = self.source.SetCurrentMediaType(stream, None, &t);
                if result.is_ok() { break }
            }
            result
        }
    }

    fn decode_sound(&self) -> Result<u32> {
        let stream = self.audio.context(tr!("This file has no sound that can be read, so there is nothing to transcribe.", "Tệp này không có tiếng nào đọc được, nên không có gì để chép lời."))?;
        self.decode(stream, &MFMediaType_Audio, &[&MFAudioFormat_Float, &MFAudioFormat_PCM]).map_err(refused("sound"))?;
        Ok(stream)
    }

    fn decode_picture(&self) -> Result<u32> {
        let stream = self.video.ok_or_else(unreadable)?;
        self.decode(stream, &MFMediaType_Video, &[&MFVideoFormat_NV12]).map_err(refused("picture"))?;
        Ok(stream)
    }

    /// The next sample, its time in seconds, and whether its format is a new one. None at the end.
    fn read(&self, stream: u32) -> Result<Option<(IMFSample, f64, bool)>> {
        let mut changed = false;
        loop {
            let (mut flags, mut time, mut sample) = (0, 0, None);
            unsafe { self.source.ReadSample(stream, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample)) }.map_err(refused("read"))?;
            let is = |flag: MF_SOURCE_READER_FLAG| flags & flag.0 as u32 != 0;
            changed |= is(MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED);
            if let Some(sample) = sample { return Ok(Some((sample, time as f64 / 1e7, changed))) }
            if is(MF_SOURCE_READERF_ERROR) { bail!(unreadable()) }
            if is(MF_SOURCE_READERF_ENDOFSTREAM) { return Ok(None) }
        }
    }
}

/// Lets `f` see what is in a sample, in one piece.
fn bytes<T>(sample: &IMFSample, f: impl FnOnce(&[u8]) -> T) -> windows::core::Result<T> {
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer()?;
        let (mut data, mut length) = (std::ptr::null_mut(), 0);
        buffer.Lock(&mut data, None, Some(&mut length))?;
        let out = f(if data.is_null() { &[] } else { std::slice::from_raw_parts(data, length as usize) });
        buffer.Unlock()?;
        Ok(out)
    }
}

/// Of an MP4, M4A or MOV file.
fn brand(path: &Path) -> Option<[u8; 4]> {
    let mut head = [0; 12];
    File::open(path).ok()?.read_exact(&mut head).ok()?;
    (head[4..8] == *b"ftyp").then(|| [head[8], head[9], head[10], head[11]])
}

pub fn info(path: &Path) -> Result<Info> {
    let reader = Reader::open(path)?;
    if reader.protected() {
        bail!(tr!("This file is protected against copying, so it cannot be transcribed.", "Tệp này có bảo vệ bản quyền nên không chép lời được."));
    }
    let sound = reader.decode_sound()?;
    if reader.duration <= 0.0 {
        bail!(unreadable());
    }
    // Without a decoder for the picture (HEVC is an extra on some computers) the sound is still worth having.
    let video = reader.decode_picture().is_ok();
    let brand = brand(path);
    let aac = reader.native(sound) == Some(MFAudioFormat_AAC);
    let plays = if video {
        brand.is_some() && aac && reader.video.and_then(|v| reader.native(v)) == Some(MFVideoFormat_H264)
    } else {
        // The app's web server tells the kind of a sound file by these; a video goes by its name.
        aac && brand.is_some_and(|b| [b"M4A ", b"mp41", b"mp42", b"isom"].contains(&&b))
    };
    Ok(Info { video, duration: reader.duration, plays })
}

/// The sound of a file on its own timeline: continuous from 0, holes are silence. For one thread.
pub struct Sound {
    /// Declared before the reader, which keeps Media Foundation running.
    copy: Option<Copy>,
    reader: Reader,
    stream: u32,
    format: Format,
    resampler: Resampler,
    timeline: TrackTimeline,
    /// 16 kHz, from the timeline.
    pcm: Rc<RefCell<Vec<f32>>>,
}

/// An M4A file to listen to.
struct Copy { writer: IMFSinkWriter, stream: u32, written: u64 }

impl Copy {
    fn create(path: &Path) -> windows::core::Result<Copy> {
        unsafe {
            let options = movie::attributes(1)?;
            options.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
            let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, &options)?;
            let stream = movie::add_sound(&writer)?;
            writer.BeginWriting()?;
            Ok(Copy { writer, stream, written: 0 })
        }
    }
}

fn copy_failed(e: windows::core::Error) -> anyhow::Error { explain(tr!("Could not save the sound", "Không lưu được âm thanh"), e) }

impl Sound {
    pub fn open(path: &Path, copy: Option<&Path>) -> Result<Sound> {
        let reader = Reader::open(path)?;
        let stream = reader.decode_sound()?;
        let format = format(&reader, stream)?;
        let copy = copy.map(Copy::create).transpose().map_err(copy_failed)?;
        let pcm: Rc<RefCell<Vec<f32>>> = Rc::default();
        let out = pcm.clone();
        let timeline = TrackTimeline::new(Box::new(move |piece| out.borrow_mut().extend(piece)));
        Ok(Sound { copy, reader, stream, format, resampler: Resampler::new(format.rate), timeline, pcm })
    }

    /// About a second at a time at 16 kHz; None at the end.
    pub fn next(&mut self) -> Result<Option<Vec<f32>>> {
        let piece = self.piece()?;
        if let Some(copy) = &mut self.copy {
            if !piece.is_empty() {
                movie::write_sound(&copy.writer, copy.stream, &piece, copy.written).map_err(copy_failed)?;
                copy.written += piece.len() as u64;
            }
        }
        let pcm = self.pcm.take();
        Ok((!piece.is_empty()).then_some(pcm))
    }

    /// Closes the copy: until then it has no index, and nothing can play it.
    pub fn finish(&mut self) -> Result<()> {
        self.copy.take().map_or(Ok(()), |copy| unsafe { copy.writer.Finalize() }.map_err(copy_failed))
    }

    /// The same at 48 kHz. Empty at the end.
    fn piece(&mut self) -> Result<Vec<f32>> {
        while self.timeline.unmixed.len() < MIX_RATE as usize {
            let Some((sample, time, changed)) = self.reader.read(self.stream)? else { break };
            if changed {
                let format = format(&self.reader, self.stream)?;
                if format.rate != self.format.rate { self.resampler = Resampler::new(format.rate) }
                self.format = format;
            }
            if time > self.reader.duration.max(self.timeline.written as f64 / MIX_RATE) + SLACK { continue }
            let samples = bytes(&sample, |data| self.format.mono(data)).map_err(refused("sound"))?;
            let samples = self.resampler.process(samples);
            self.timeline.push(0, &samples, time);
        }
        Ok(std::mem::take(&mut self.timeline.unmixed))
    }
}

/// What the reader really gives, which is not always what it was asked for.
fn format(reader: &Reader, stream: u32) -> Result<Format> {
    let read = || -> windows::core::Result<Format> {
        unsafe {
            let t = reader.source.GetCurrentMediaType(stream)?;
            Ok(Format {
                float: t.GetGUID(&MF_MT_SUBTYPE)? == MFAudioFormat_Float,
                bits: t.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE)?,
                channels: t.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)? as usize,
                rate: t.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?,
            })
        }
    };
    let format = read().map_err(refused("sound format"))?;
    if !format.known() {
        eprintln!("media: {format:?}");
        bail!(unreadable());
    }
    Ok(format)
}

/// The pictures of a file. A phone's upright video comes out lying on its side.
struct Frames {
    reader: Reader,
    stream: u32,
    layout: Layout,
}

/// Where the visible picture is in what the decoder gives: H.264 for one comes in rows of 16.
#[derive(Clone, Copy)]
struct Layout { width: usize, rows: usize, corner: (usize, usize), size: (usize, usize) }

impl Frames {
    fn open(path: &Path) -> Result<Frames> {
        let reader = Reader::open(path)?;
        let stream = reader.decode_picture()?;
        let layout = layout(&reader, stream)?;
        Ok(Frames { reader, stream, layout })
    }

    /// The size of the pictures `picture` should make.
    fn target(&self) -> (usize, usize) { fit(self.layout.size.0, self.layout.size.1, 1920) }

    /// The next read gives the last key frame up to `time`.
    fn seek(&self, time: f64) -> Result<()> {
        unsafe { self.reader.source.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from((time * 1e7) as i64)) }.map_err(refused("seek"))
    }

    fn next(&mut self) -> Result<Option<(IMFSample, f64)>> {
        let Some((sample, time, changed)) = self.reader.read(self.stream)? else { return Ok(None) };
        if changed { self.layout = layout(&self.reader, self.stream)? }
        Ok(Some((sample, time.max(0.0))))
    }

    fn picture(&self, sample: &IMFSample, target: (usize, usize)) -> Result<Picture> {
        let Layout { width, rows, corner, size } = self.layout;
        let made = bytes(sample, |data| {
            let (stride, rows) = nv12_layout(data.len(), width, rows);
            Picture::from_nv12(data, stride, rows, corner, size, target)
        });
        made.map_err(refused("picture"))?.ok_or_else(unreadable)
    }
}

fn layout(reader: &Reader, stream: u32) -> Result<Layout> {
    let read = || -> windows::core::Result<Layout> {
        unsafe {
            let t = reader.source.GetCurrentMediaType(stream)?;
            let size = t.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (width, height) = ((size >> 32) as usize, size as u32 as usize);
            let mut layout = Layout { width, rows: height, corner: (0, 0), size: (width, height) };
            // An MFVideoArea: two offsets of a fraction and a whole number each, then width and height.
            let mut area = [0u8; 16];
            if t.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, &mut area, None).is_ok() {
                let offset = |at: usize| i16::from_le_bytes([area[at], area[at + 1]]).max(0) as usize;
                let side = |at: usize| u32::from_le_bytes([area[at], area[at + 1], area[at + 2], area[at + 3]]) as usize;
                let (corner, size) = ((offset(2), offset(6)), (side(8), side(12)));
                if size.0 >= 2 && size.1 >= 2 && corner.0 + size.0 <= width && corner.1 + size.1 <= height {
                    (layout.corner, layout.size) = (corner, size);
                }
            }
            Ok(layout)
        }
    };
    let layout = read().map_err(refused("picture format"))?;
    if layout.size.0 < 2 || layout.size.1 < 2 { bail!(unreadable()) }
    Ok(layout)
}

/// The same screenshots as when recording. Jumping from key frame to key frame is many times faster than decoding
/// everything; a file with few of them is decoded in full.
pub fn screenshots(path: &Path, dir: &Path, go_on: &mut dyn FnMut(f64) -> bool) -> Result<()> {
    const FAR: f64 = 10.0;
    let mut frames = Frames::open(path)?;
    let mut shots = Shots::new(dir.to_path_buf());
    let (mut due, mut last, mut jumping) = (0.0, -1.0, true);
    while due < frames.reader.duration {
        if !go_on(due) { return Ok(()) }
        if jumping { jumping = frames.seek(due).is_ok() }
        let Some((sample, time)) = frames.next()? else { return Ok(()) };
        if jumping && time <= last {
            // The same key frame again.
            jumping = due - time < FAR;
            due += INTERVAL;
            continue;
        }
        if !jumping && time < due { continue }
        shots.check(&frames.picture(&sample, frames.target())?, time)?;
        last = time;
        due = due.max(time) + INTERVAL;
    }
    Ok(())
}

/// Writes it again the way recordings are written.
pub fn convert(path: &Path, to: &Path, go_on: &mut dyn FnMut(f64) -> bool) -> Result<()> {
    let (mut sound, mut frames) = (Sound::open(path, None)?, Frames::open(path)?);
    let (size, duration) = (frames.target(), frames.reader.duration);
    let log = Arc::new(Log::open(&to.with_file_name("capture.log")));
    let mut movie = movie::Mp4::create(to, size, log)?;
    let mut next = frames.next()?;
    let mut picture = Picture::black(size.0, size.1);
    let mut heard = 0.0;
    let count = (duration * FRAMES_PER_SECOND).ceil().max(1.0) as u64;
    for n in 0..count {
        let now = n as f64 / FRAMES_PER_SECOND;
        if !go_on(now) { return Ok(()) }
        // Sound a little ahead: the file has both side by side. Silence when it ends before the picture does.
        while heard < (now + 1.0).min(duration) {
            // Whether damaged sound matters is for the one who transcribes it to say.
            let mut piece = sound.piece().unwrap_or_default();
            sound.pcm.borrow_mut().clear();
            if piece.is_empty() { piece = vec![0.0; MIX_RATE as usize] }
            heard += piece.len() as f64 / MIX_RATE;
            movie.sound(&piece)?;
        }
        // The newest picture up to now; the ones in between are not needed.
        let mut newest = None;
        while let Some((sample, time)) = next.take() {
            if time > now + 0.001 {
                next = Some((sample, time));
                break;
            }
            newest = Some(sample);
            // After a damaged part the picture stands still.
            next = frames.next().unwrap_or_default();
        }
        if let Some(sample) = newest { picture = frames.picture(&sample, size)? }
        movie.catch_up()?;
        movie.picture(&picture, now, 1.0 / FRAMES_PER_SECOND)?;
    }
    movie.close(duration)
}
