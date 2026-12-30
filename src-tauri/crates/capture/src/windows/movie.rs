//! The MP4 file through the Media Foundation sink writer: H.264, which WebView2 always plays, and AAC.
//! Both encoders are the ones built into Windows. They run on the processor, so the result does not depend on the
//! graphics driver, and ten frames per second are light work.
use super::{Log, explain};
use crate::shared::fragments;
use crate::shared::picture::Picture;
use crate::shared::session::{FRAMES_PER_SECOND, Movie};
use crate::shared::timeline::MIX_RATE;
use anyhow::{Result, bail};
use recap_lang::tr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Media::MediaFoundation::*;
use windows::core::{GUID, HSTRING, Interface};

const BIT_RATE: u32 = 800_000;
/// Hard content must not go far over the average.
const MAX_BIT_RATE: u32 = 900_000;
/// A key frame every 5 s. Each one starts a new fragment, so a crash loses about that much.
const KEY_FRAME_EVERY: u32 = 5 * FRAMES_PER_SECOND as u32;
/// The lowest rate the AAC encoder of Windows offers: 96 kbit/s, in bytes.
const AUDIO_BYTES_PER_SECOND: u32 = 12_000;

/// Media Foundation, as long as the value lives.
pub struct Foundation;
impl Foundation {
    pub fn new() -> Result<Foundation> {
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }.map_err(|e| explain(tr!("Could not start Media Foundation", "Không khởi động được Media Foundation"), e))?;
        Ok(Foundation)
    }
}
impl Drop for Foundation {
    fn drop(&mut self) { let _ = unsafe { MFShutdown() }; }
}

/// Fields are released in this order: the writer before Media Foundation.
pub struct Mp4 {
    writer: IMFSinkWriter,
    video: u32,
    audio: u32,
    size: (usize, usize),
    samples: u64,
    skipped: u32,
    fragmented: bool,
    path: PathBuf,
    log: Arc<Log>,
    foundation: Foundation,
}

impl Mp4 {
    pub fn create(path: &Path, size: (usize, usize), log: Arc<Log>) -> Result<Mp4> {
        let foundation = Foundation::new()?;
        let open = |container| open(path, container, size, &log).map_err(|e| explain(tr!("Could not create the video file", "Không tạo được file video"), e));
        let (fragmented, (writer, video, audio)) = match open(&MFTranscodeContainerType_FMPEG4) {
            Ok(opened) => (true, opened),
            Err(e) => {
                log.line(format!("fragmented MP4: {e:#}; a crash will lose the video"));
                let _ = std::fs::remove_file(path);
                (false, open(&MFTranscodeContainerType_MPEG4)?)
            }
        };
        Ok(Mp4 { writer, video, audio, size, samples: 0, skipped: 0, fragmented, path: path.into(), log, foundation })
    }

    fn write(&self, stream: u32, data: &[u8], start: f64, duration: f64) -> windows::core::Result<()> {
        write(&self.writer, stream, data, start, duration)
    }

    /// Until the encoder has worked most of its pictures off. For a file, where nothing has to be skipped.
    pub fn catch_up(&self) -> Result<()> {
        let patience = Instant::now() + Duration::from_secs(60);
        while self.queued() > 30_000_000 {
            if Instant::now() > patience { bail!(tr!("The video encoder of Windows does not respond.", "Bộ mã hoá video của Windows không phản hồi.")) }
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(())
    }

    /// Bytes waiting for the video encoder.
    fn queued(&self) -> u32 {
        let mut stats = MF_SINK_WRITER_STATISTICS { cb: size_of::<MF_SINK_WRITER_STATISTICS>() as u32, ..Default::default() };
        unsafe { self.writer.GetStatistics(self.video, &mut stats) }.map_or(0, |_| stats.dwByteCountQueued)
    }
}

pub fn write(writer: &IMFSinkWriter, stream: u32, data: &[u8], start: f64, duration: f64) -> windows::core::Result<()> {
    unsafe {
        let buffer = MFCreateMemoryBuffer(data.len() as u32)?;
        let mut target = std::ptr::null_mut();
        buffer.Lock(&mut target, None, None)?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), target, data.len());
        buffer.Unlock()?;
        buffer.SetCurrentLength(data.len() as u32)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        // The end is rounded, not the duration: rounding errors must not add up.
        let start_ticks = ticks(start);
        sample.SetSampleTime(start_ticks)?;
        sample.SetSampleDuration(ticks(start + duration) - start_ticks)?;
        writer.WriteSample(stream, &sample)
    }
}

/// 48 kHz mono, right after the `written` samples before it.
pub fn write_sound(writer: &IMFSinkWriter, stream: u32, samples: &[f32], written: u64) -> windows::core::Result<()> {
    let data: Vec<u8> = samples.iter().flat_map(|s| ((s * 32767.0) as i16).to_le_bytes()).collect();
    write(writer, stream, &data, written as f64 / MIX_RATE, samples.len() as f64 / MIX_RATE)
}

/// Media Foundation counts in 100 ns.
fn ticks(seconds: f64) -> i64 { (seconds * 1e7).round() as i64 }

fn pair(high: u32, low: u32) -> u64 { (high as u64) << 32 | low as u64 }

pub fn attributes(count: u32) -> windows::core::Result<IMFAttributes> {
    let mut out = None;
    unsafe { MFCreateAttributes(&mut out, count) }?;
    out.ok_or_else(|| windows::Win32::Foundation::E_POINTER.into())
}

/// An AAC stream that takes 48 kHz mono.
pub fn add_sound(writer: &IMFSinkWriter) -> windows::core::Result<u32> {
    unsafe {
        let sound = |kind: &GUID| -> windows::core::Result<IMFMediaType> {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            t.SetGUID(&MF_MT_SUBTYPE, kind)?;
            t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, MIX_RATE as u32)?;
            t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 1)?;
            Ok(t)
        };
        let audio_out = sound(&MFAudioFormat_AAC)?;
        audio_out.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, AUDIO_BYTES_PER_SECOND)?;
        let audio = writer.AddStream(&audio_out)?;
        let audio_in = sound(&MFAudioFormat_PCM)?;
        audio_in.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 2)?;
        audio_in.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, MIX_RATE as u32 * 2)?;
        writer.SetInputMediaType(audio, &audio_in, None)?;
        Ok(audio)
    }
}

fn open(path: &Path, container: &GUID, (width, height): (usize, usize), log: &Log) -> windows::core::Result<(IMFSinkWriter, u32, u32)> {
    let fragment = 5 * 10_000_000u64;
    unsafe {
        let options = attributes(3)?;
        options.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, container)?;
        // The session must not wait inside WriteSample. `picture` watches the queue instead.
        options.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
        options.SetUINT64(&MF_MPEG4SINK_MIN_FRAGMENT_DURATION, fragment)?;
        let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, &options)?;

        let frame = |kind: &GUID| -> windows::core::Result<IMFMediaType> {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, kind)?;
            t.SetUINT64(&MF_MT_FRAME_SIZE, pair(width as u32, height as u32))?;
            t.SetUINT64(&MF_MT_FRAME_RATE, pair(FRAMES_PER_SECOND as u32, 1))?;
            t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
            t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
            t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
            t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
            t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
            Ok(t)
        };
        let video_out = frame(&MFVideoFormat_H264)?;
        video_out.SetUINT32(&MF_MT_AVG_BITRATE, BIT_RATE)?;
        video_out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
        let video = writer.AddStream(&video_out)?;
        let video_in = frame(&MFVideoFormat_NV12)?;
        video_in.SetUINT32(&MF_MT_DEFAULT_STRIDE, width as u32)?;
        video_in.SetUINT32(&MF_MT_FIXED_SIZE_SAMPLES, 1)?;
        video_in.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
        let encoder = attributes(4)?;
        encoder.SetUINT32(&CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_PeakConstrainedVBR.0 as u32)?;
        encoder.SetUINT32(&CODECAPI_AVEncCommonMeanBitRate, BIT_RATE)?;
        encoder.SetUINT32(&CODECAPI_AVEncCommonMaxBitRate, MAX_BIT_RATE)?;
        encoder.SetUINT32(&CODECAPI_AVEncMPVGOPSize, KEY_FRAME_EVERY)?;
        if let Err(e) = writer.SetInputMediaType(video, &video_in, &encoder) {
            log.line(format!("encoder settings refused, using the defaults: {e}"));
            writer.SetInputMediaType(video, &video_in, None)?;
        }

        let audio = add_sound(&writer)?;

        // The documentation does not say whether the option above reaches the MP4 sink, so it is also set there.
        let mut sink: Option<IMFAttributes> = None;
        let found = writer.GetServiceForStream(MF_SINK_WRITER_MEDIASINK.0 as u32, &GUID::zeroed(), &IMFAttributes::IID, (&raw mut sink).cast());
        let set = found.and_then(|_| sink.as_ref().map_or(Ok(()), |s| s.SetUINT64(&MF_MPEG4SINK_MIN_FRAGMENT_DURATION, fragment)));
        if let Err(e) = set { log.line(format!("fragment duration of the sink: {e}")) }

        writer.BeginWriting()?;
        Ok((writer, video, audio))
    }
}

impl Movie for Mp4 {
    fn picture(&mut self, picture: &Picture, time: f64, duration: f64) -> Result<()> {
        debug_assert_eq!((picture.width, picture.height), self.size);
        // About 5 s of pictures. The encoder is then far too slow, and memory must not fill up.
        const LIMIT: u32 = 150_000_000;
        let patience = Instant::now() + Duration::from_millis(200);
        while self.queued() > LIMIT {
            if Instant::now() > patience {
                self.skipped += 1;
                if self.skipped == 1 { self.log.line(format!("the video encoder is too slow, skipping pictures from {time:.1} s")) }
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        self.write(self.video, &picture.data, time, duration).map_err(|e| explain(tr!("Could not write the video", "ghi hình"), e))
    }

    fn sound(&mut self, samples: &[f32]) -> Result<()> {
        let written = self.samples;
        self.samples += samples.len() as u64;
        write_sound(&self.writer, self.audio, samples, written).map_err(|e| explain(tr!("Could not write the audio", "ghi tiếng"), e))
    }

    fn close(self, duration: f64) -> Result<()> {
        let Mp4 { writer, path, log, fragmented, skipped, foundation, .. } = self;
        let result = unsafe { writer.Finalize() }.map_err(|e| explain(tr!("Could not close the video file", "đóng file"), e));
        // Releases the file.
        drop(writer);
        drop(foundation);
        if skipped > 0 { log.line(format!("{skipped} pictures skipped")) }
        if fragmented {
            // Even when closing failed: what was written may still be readable.
            let expected = result.is_ok().then_some(duration);
            let mut attempt = fragments::index(&path, expected);
            for _ in 0..10 {
                // Something else, such as an antivirus, may still have the file open.
                let busy = attempt.as_ref().err().and_then(|e| e.downcast_ref::<std::io::Error>()).is_some();
                if !busy { break }
                std::thread::sleep(Duration::from_millis(200));
                attempt = fragments::index(&path, expected);
            }
            match attempt {
                Ok(_) => log.line("index written"),
                // The fragmented file plays, but seeking can be slow or missing.
                Err(e) => log.line(format!("no index, the file stays fragmented: {e:#}")),
            }
        }
        result
    }
}
