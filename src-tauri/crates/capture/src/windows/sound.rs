//! What the computer plays (loopback) and the microphone, through WASAPI in shared mode.
use super::{Com, Shared, explain};
use crate::Track;
use crate::shared::session::Message;
use crate::shared::timeline::{Choice, MIX_RATE, PacketClock, SOURCES, assign};
use anyhow::{Result, bail};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};

/// Follows the default devices until the recording stops. One that is missing, blocked or unplugged is silence;
/// it is tried again until it works.
pub fn run(track: Track, shared: &Shared, inbox: &Sender<Message>) {
    let result = Com::new().and_then(|_com| {
        let devices: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.map_err(|e| explain("device enumerator", e))?;
        follow(track, &devices, shared, inbox);
        Ok(())
    });
    if let Err(e) = result { shared.log.line(format!("{track:?}: {e:#}")) }
}

fn follow(track: Track, devices: &IMMDeviceEnumerator, shared: &Shared, inbox: &Sender<Message>) {
    let mut streams: [Option<Stream>; SOURCES] = Default::default();
    // The same error is written once, not twice a second for the whole meeting.
    let mut errors: [String; SOURCES] = Default::default();
    let mut report = |source: usize, e: anyhow::Error| {
        let text = format!("{track:?} {source}: {e:#}");
        if text != errors[source] { shared.log.line(&text) }
        errors[source] = text;
    };
    let mut choice = Choice::default();
    let mut looked: Option<Instant> = None;
    loop {
        // Read before the buffers, so that the sound up to the end of the recording is included.
        let stopped = shared.stopped();
        if !stopped && looked.is_none_or(|l| l.elapsed() > Duration::from_millis(500)) {
            looked = Some(Instant::now());
            let mut wanted = candidates(devices, track);
            if track == Track::Mic && !wanted.is_empty() {
                // The user talks into one only.
                let names: Vec<&str> = wanted.iter().map(|w| w.1.as_str()).collect();
                let picked = choice.pick(&names);
                wanted = vec![wanted.swap_remove(picked)];
            }
            let names: Vec<&str> = wanted.iter().map(|w| w.1.as_str()).collect();
            let plan = assign(streams.each_ref().map(|s| s.as_ref().map(|s| s.device.as_str())), &names);
            for (source, (stream, target)) in streams.iter_mut().zip(plan).enumerate() {
                let target = target.map(|t| &wanted[t]);
                if stream.as_ref().map(|s| &s.device) == target.map(|t| &t.1) {
                    continue;
                }
                if stream.take().is_some() { shared.log.line(format!("{track:?} {source}: the default device changed")) }
                let Some((device, name)) = target else { continue };
                match Stream::open(track, source, device, name) {
                    Ok(open) => {
                        shared.log.line(format!("{track:?} {source}: listening to {name}"));
                        let _ = inbox.send(Message::Audio { track, source, time: shared.clock.now(), samples: Vec::new() });
                        *stream = Some(open);
                    }
                    Err(e) => {
                        choice.failed();
                        report(source, e);
                    }
                }
            }
        }
        for (source, stream) in streams.iter_mut().enumerate() {
            match stream.as_mut().map(|s| s.read(shared, inbox)) {
                Some(Ok(true)) => choice.worked(),
                Some(Err(e)) => {
                    choice.failed();
                    report(source, e);
                    // Opened again at the next look.
                    *stream = None;
                }
                _ => {}
            }
        }
        if stopped {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

struct Stream {
    track: Track,
    source: usize,
    /// The identifier given by Windows.
    device: String,
    client: IAudioClient,
    capture: IAudioCaptureClient,
    clock: PacketClock,
    trusted_stamps: bool,
}

/// Meeting apps often use the device for calls (a headset), which can differ from the one for everything else.
/// Both are needed for what the computer plays. For the microphone, the one for calls comes first and the other one
/// stands in for it.
fn candidates(devices: &IMMDeviceEnumerator, track: Track) -> Vec<(IMMDevice, String)> {
    // An error means that there is no such device.
    let (flow, roles) = match track {
        Track::System => (eRender, [eConsole, eCommunications]),
        Track::Mic => (eCapture, [eCommunications, eConsole]),
    };
    let mut found: Vec<_> = roles.into_iter().filter_map(|role| default_device(devices, flow, role).ok()).collect();
    found.dedup_by(|a, b| a.1 == b.1);
    found
}

fn default_device(devices: &IMMDeviceEnumerator, flow: EDataFlow, role: ERole) -> Result<(IMMDevice, String)> {
    let device = unsafe { devices.GetDefaultAudioEndpoint(flow, role) }.map_err(|e| explain("no default device", e))?;
    let id = unsafe { device.GetId() }.map_err(|e| explain("device id", e))?;
    let name = unsafe { id.to_string() };
    unsafe { CoTaskMemFree(Some(id.0.cast())) };
    Ok((device, name?))
}

impl Stream {
    fn open(track: Track, source: usize, device: &IMMDevice, name: &str) -> Result<Stream> {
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
        Ok(Stream { track, source, device: name.into(), client, capture, clock: PacketClock::default(), trusted_stamps: true })
    }

    /// True when there was something. Hands over everything in the buffer. While nothing plays, loopback has no packets at all.
    fn read(&mut self, shared: &Shared, inbox: &Sender<Message>) -> Result<bool> {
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
        let heard = !packets.is_empty();
        // The last packet ends about now, and the others come right before it.
        let mut arrival = shared.clock.now() - packets.iter().map(|p| p.1.len()).sum::<usize>() as f64 / MIX_RATE;
        for (stamp, samples) in packets {
            let duration = samples.len() as f64 / MIX_RATE;
            let time = self.clock.place(stamp, arrival, duration);
            if self.trusted_stamps && stamp.is_none_or(|s| (s - time).abs() > 0.001) {
                self.trusted_stamps = false;
                shared.log.line(format!("{:?} {}: odd timestamp {stamp:?}, arrived at {arrival:.3}", self.track, self.source));
            }
            arrival += duration;
            if inbox.send(Message::Audio { track: self.track, source: self.source, time, samples }).is_err() {
                bail!("the session is gone");
            }
        }
        Ok(heard)
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // Fails when the device is already gone.
        let _ = unsafe { self.client.Stop() };
    }
}
