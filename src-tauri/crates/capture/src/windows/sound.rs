//! What the computer plays (loopback) and the microphone, through WASAPI in shared mode.
use super::{Com, Shared, explain};
use crate::Track;
use crate::shared::session::Message;
use crate::shared::timeline::{MIX_RATE, PacketClock};
use anyhow::{Result, bail};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};

/// Follows the default device until the recording stops. A device that is missing, blocked or unplugged is silence;
/// it is tried again until it works.
pub fn run(track: Track, shared: &Shared, inbox: &Sender<Message>) {
    let _com = match Com::new() {
        Ok(com) => com,
        Err(e) => return shared.log.line(format!("{track:?}: {e:#}")),
    };
    let mut last_error = String::new();
    while !shared.stopped() {
        let result = Stream::open(track).and_then(|mut stream| {
            shared.log.line(format!("{track:?}: listening to {}", stream.device));
            last_error.clear();
            stream.follow(shared, inbox)
        });
        if let Err(e) = result {
            let text = format!("{e:#}");
            // Once, not every second of the meeting.
            if text != last_error { shared.log.line(format!("{track:?}: {text}")) }
            last_error = text;
            let retry = Instant::now() + Duration::from_millis(500);
            while !shared.stopped() && Instant::now() < retry {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

struct Stream {
    track: Track,
    devices: IMMDeviceEnumerator,
    /// The identifier given by Windows.
    device: String,
    client: IAudioClient,
    capture: IAudioCaptureClient,
    clock: PacketClock,
    trusted_stamps: bool,
}

fn default_device(devices: &IMMDeviceEnumerator, track: Track) -> Result<(IMMDevice, String)> {
    let flow = if track == Track::Mic { eCapture } else { eRender };
    let device = unsafe { devices.GetDefaultAudioEndpoint(flow, eConsole) }.map_err(|e| explain("no default device", e))?;
    let id = unsafe { device.GetId() }.map_err(|e| explain("device id", e))?;
    let name = unsafe { id.to_string() };
    unsafe { CoTaskMemFree(Some(id.0.cast())) };
    Ok((device, name?))
}

impl Stream {
    fn open(track: Track) -> Result<Stream> {
        let devices: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.map_err(|e| explain("device enumerator", e))?;
        let (device, name) = default_device(&devices, track)?;
        let client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None) }.map_err(|e| explain("activate", e))?;
        // Windows converts from whatever the device uses.
        let rate = MIX_RATE as u32;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
            nChannels: 2,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate * 8,
            nBlockAlign: 8,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        let mut flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        if track == Track::System { flags |= AUDCLNT_STREAMFLAGS_LOOPBACK }
        // The buffer holds one second, in case this thread is held up.
        unsafe { client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 10_000_000, 0, &format, None) }.map_err(|e| explain("initialize", e))?;
        let capture: IAudioCaptureClient = unsafe { client.GetService() }.map_err(|e| explain("capture client", e))?;
        unsafe { client.Start() }.map_err(|e| explain("start", e))?;
        Ok(Stream { track, devices, device: name, client, capture, clock: PacketClock::default(), trusted_stamps: true })
    }

    /// Returns when the recording stops or another device becomes the default.
    fn follow(&mut self, shared: &Shared, inbox: &Sender<Message>) -> Result<()> {
        let mut looked = Instant::now();
        loop {
            // Read before the buffer, so that the sound up to the end of the recording is included.
            let stopped = shared.stopped();
            self.read(shared, inbox)?;
            if stopped {
                return Ok(());
            }
            if looked.elapsed() > Duration::from_secs(1) {
                looked = Instant::now();
                if default_device(&self.devices, self.track)?.1 != self.device {
                    shared.log.line(format!("{:?}: the default device changed", self.track));
                    return Ok(());
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Hands over everything in the buffer. While nothing plays, loopback has no packets at all.
    fn read(&mut self, shared: &Shared, inbox: &Sender<Message>) -> Result<()> {
        let mut packets: Vec<(Option<f64>, Vec<f32>)> = Vec::new();
        while unsafe { self.capture.GetNextPacketSize() }.map_err(|e| explain("next packet", e))? > 0 {
            let (mut data, mut frames, mut flags, mut stamp) = (std::ptr::null_mut(), 0, 0, 0);
            unsafe { self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut stamp)) }.map_err(|e| explain("read", e))?;
            if frames == 0 {
                // AUDCLNT_S_BUFFER_EMPTY: a success code, and there is nothing to release.
                break;
            }
            let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null();
            let samples = if silent {
                vec![0.0; frames as usize]
            } else {
                // Checked by Windows: it converts to the format asked for in `open`.
                let stereo = unsafe { std::slice::from_raw_parts(data as *const [f32; 2], frames as usize) };
                stereo.iter().map(|s| (s[0] + s[1]) / 2.0).collect()
            };
            unsafe { self.capture.ReleaseBuffer(frames) }.map_err(|e| explain("release", e))?;
            let valid = flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 == 0 && stamp > 0;
            packets.push((valid.then(|| shared.clock.at(stamp)), samples));
        }
        // The last packet ends about now, and the others come right before it.
        let mut arrival = shared.clock.now() - packets.iter().map(|p| p.1.len()).sum::<usize>() as f64 / MIX_RATE;
        for (stamp, samples) in packets {
            let duration = samples.len() as f64 / MIX_RATE;
            let time = self.clock.place(stamp, arrival, duration);
            if self.trusted_stamps && stamp.is_none_or(|s| (s - time).abs() > 0.001) {
                self.trusted_stamps = false;
                shared.log.line(format!("{:?}: odd timestamp {stamp:?}, arrived at {arrival:.3}", self.track));
            }
            arrival += duration;
            if inbox.send(Message::Audio { track: self.track, time, samples }).is_err() {
                bail!("the session is gone");
            }
        }
        Ok(())
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // Fails when the device is already gone.
        let _ = unsafe { self.client.Stop() };
    }
}
