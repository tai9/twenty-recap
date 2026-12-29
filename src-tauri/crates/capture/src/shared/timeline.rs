//! Puts sound on the recording timeline. Same rules as swift/Audio.swift.
use std::sync::LazyLock;

/// Every source is converted to this rate, placed on the timeline, then mixed.
pub const MIX_RATE: f64 = 48_000.0;
const TAPS: usize = 63;

/// Low-pass filter at 7 kHz.
static FILTER: LazyLock<Vec<f32>> = LazyLock::new(|| {
    use std::f64::consts::PI;
    let (middle, cutoff) = ((TAPS - 1) as f64 / 2.0, 7_000.0 / MIX_RATE);
    let raw: Vec<f64> = (0..TAPS)
        .map(|i| {
            let x = i as f64 - middle;
            let sinc = if x == 0.0 { 2.0 * cutoff } else { (2.0 * PI * cutoff * x).sin() / (PI * x) };
            sinc * (0.54 - 0.46 * (2.0 * PI * i as f64 / (TAPS - 1) as f64).cos())
        })
        .collect();
    let sum: f64 = raw.iter().sum();
    raw.iter().map(|v| (v / sum) as f32).collect()
});

/// 48 kHz to 16 kHz. Gives exactly ceil(n / 3) samples for n in total.
struct Decimator(Vec<f32>);

impl Decimator {
    fn process(&mut self, samples: &[f32]) -> Vec<f32> {
        self.0.extend_from_slice(samples);
        let out: Vec<f32> = self.0.windows(TAPS).step_by(3).map(|w| w.iter().zip(&*FILTER).map(|(s, f)| s * f).sum()).collect();
        self.0.drain(..out.len() * 3);
        out
    }
}

/// The devices of one track, at most: Windows can play calls and everything else on two different ones.
pub const SOURCES: usize = 2;

/// One device on the recording timeline: always continuous, holes are silence.
struct Line { written: usize, waiting: Vec<f32> }

impl Line {
    /// Timestamps wobble by a few ms; only a larger difference is a real hole or overlap.
    const TOLERANCE: i64 = (0.02 * MIX_RATE) as i64;

    fn push(&mut self, samples: &[f32], time: f64) {
        let offset = (time * MIX_RATE).round() as i64 - self.written as i64;
        let samples = if offset > Self::TOLERANCE {
            self.fill(self.written + offset as usize);
            samples
        } else if offset < -Self::TOLERANCE {
            // Older than what is already on the timeline.
            samples.get(offset.unsigned_abs() as usize..).unwrap_or_default()
        } else {
            samples
        };
        self.written += samples.len();
        self.waiting.extend_from_slice(samples);
    }

    fn fill(&mut self, end: usize) {
        if end > self.written {
            self.waiting.resize(self.waiting.len() + end - self.written, 0.0);
            self.written = end;
        }
    }
}

/// One track of the recording: its devices are placed on the timeline separately, then added up. Continuous from 0.
pub struct TrackTimeline {
    pub written: usize,
    pub unmixed: Vec<f32>,
    /// What waits in each line starts at `written`.
    lines: [Option<Line>; SOURCES],
    decimator: Decimator,
    on_pcm: Box<dyn FnMut(Vec<f32>)>,
}

impl TrackTimeline {
    pub fn new(on_pcm: Box<dyn FnMut(Vec<f32>)>) -> Self {
        Self { written: 0, unmixed: Vec::new(), lines: Default::default(), decimator: Decimator(vec![0.0; TAPS - 1]), on_pcm }
    }

    /// Without samples it only announces the device: from then on the others wait for it, at most until the next `fill`.
    pub fn push(&mut self, source: usize, samples: &[f32], time: f64) {
        let line = self.lines[source].get_or_insert(Line { written: self.written, waiting: Vec::new() });
        if !samples.is_empty() {
            line.push(samples, time);
            self.add_up();
        }
    }

    pub fn fill(&mut self, end: usize) {
        for line in self.lines.iter_mut().flatten() {
            line.fill(end);
        }
        self.add_up();
        // Only without any device.
        while self.written < end {
            self.append(&vec![0.0; (end - self.written).min(MIX_RATE as usize)]);
        }
    }

    fn add_up(&mut self) {
        let count = self.lines.iter().flatten().map(|l| l.waiting.len()).min().unwrap_or(0);
        if count == 0 {
            return;
        }
        let mut sum = vec![0f32; count];
        for line in self.lines.iter_mut().flatten() {
            for (s, v) in sum.iter_mut().zip(line.waiting.drain(..count)) {
                *s = (*s + v).clamp(-1.0, 1.0);
            }
        }
        for piece in sum.chunks(MIX_RATE as usize) {
            self.append(piece);
        }
    }

    fn append(&mut self, samples: &[f32]) {
        self.written += samples.len();
        self.unmixed.extend_from_slice(samples);
        let pcm = self.decimator.process(samples);
        if !pcm.is_empty() {
            (self.on_pcm)(pcm);
        }
    }
}

/// Which device each source should listen to. A device that is still wanted keeps its source, so it is not reopened,
/// and no device is ever listened to twice.
pub fn assign(current: [Option<&str>; SOURCES], wanted: &[&str]) -> [Option<usize>; SOURCES] {
    let mut out = current.map(|c| wanted.iter().position(|w| Some(*w) == c));
    for (i, name) in wanted.iter().enumerate() {
        let known = out.iter().flatten().any(|o| wanted[*o] == *name);
        if !known && let Some(free) = out.iter_mut().find(|o| o.is_none()) {
            *free = Some(i);
        }
    }
    out
}

/// Picks one device from a list in order of preference, and moves on when it keeps failing.
#[derive(Default)]
pub struct Choice { preferred: String, failures: usize }

impl Choice {
    const ATTEMPTS: usize = 3;

    /// `devices` must not be empty. Another preferred device starts over.
    pub fn pick(&mut self, devices: &[&str]) -> usize {
        if self.preferred != devices[0] {
            *self = Choice { preferred: devices[0].into(), failures: 0 };
        }
        self.failures / Self::ATTEMPTS % devices.len()
    }

    pub fn failed(&mut self) { self.failures += 1 }

    /// Only failures in a row count. Stays with the device in use.
    pub fn worked(&mut self) { self.failures -= self.failures % Self::ATTEMPTS }
}

/// Decides when a packet of sound was recorded. Some drivers report wrong timestamps, and trusting those would
/// put the sound outside the timeline and lose it.
#[derive(Default)]
pub struct PacketClock {
    bad: u32,
    next: Option<f64>,
}

impl PacketClock {
    /// `stamp` comes from the driver. `arrival` is when the packet must have started, judging by when it was read.
    pub fn place(&mut self, stamp: Option<f64>, arrival: f64, duration: f64) -> f64 {
        const LIMIT: u32 = 5;
        let good = stamp.filter(|s| (-0.3..0.7).contains(&(arrival - s)));
        if self.bad < LIMIT {
            self.bad = if good.is_some() { 0 } else { self.bad + 1 };
        }
        let time = match (good, self.next) {
            (Some(stamp), _) if self.bad < LIMIT => stamp,
            // Reading is irregular, so packets are joined unless the difference is a real hole.
            (_, Some(next)) if (arrival - next).abs() < 0.1 => next,
            _ => arrival,
        };
        self.next = Some(time + duration);
        time
    }
}

/// A clock that stands still while the computer sleeps, like the one macOS uses for recordings.
/// Units: 100 ns.
#[derive(Default)]
pub struct AwakeClock {
    last: Option<(i64, i64)>,
    asleep: i64,
}

impl AwakeClock {
    /// `total` counts sleep and `awake` does not. Returns `total` without the time spent asleep.
    pub fn advance(&mut self, total: i64, awake: i64) -> i64 {
        if let Some((last_total, last_awake)) = self.last {
            let slept = (total - last_total) - (awake - last_awake);
            // The two clocks have different resolutions and drift slowly apart.
            if slept > 5_000_000 {
                self.asleep += slept;
            }
        }
        self.last = Some((total, awake));
        total - self.asleep
    }

    pub fn convert(&self, total: i64) -> i64 { total - self.asleep }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrong_timestamp_falls_back_to_the_arrival_time() {
        let mut clock = PacketClock::default();
        assert_eq!(clock.place(Some(1.0), 1.02, 0.01), 1.0);
        // One odd packet continues from the previous one.
        assert_eq!(clock.place(Some(500.0), 1.03, 0.01), 1.01);
        assert_eq!(clock.place(Some(1.02), 1.04, 0.01), 1.02);
        for i in 0..10 {
            clock.place(None, 1.05 + i as f64 * 0.01, 0.01);
        }
        // After a hole the sound starts again where it arrived.
        assert_eq!(clock.place(Some(3.0), 9.0, 0.01), 9.0);
        // A driver that was wrong several times in a row is not trusted again.
        assert!((clock.place(Some(9.2), 9.02, 0.01) - 9.01).abs() < 1e-9);
    }

    #[test]
    fn two_devices_are_added_up_and_never_wait_forever() {
        use std::sync::{Arc, Mutex};
        let pcm = Arc::new(Mutex::new(0));
        let count = pcm.clone();
        let mut track = TrackTimeline::new(Box::new(move |p| *count.lock().unwrap() += p.len()));
        track.push(0, &[], 0.0);
        track.push(1, &[], 0.0);
        // Source 0 plays all the time, source 1 only from 2 s to 3 s, each packet later than the one of source 0.
        for step in 0..200 {
            let t = step as f64 * 0.02;
            track.push(0, &[0.25; 960], t);
            if (100..150).contains(&step) { track.push(1, &[0.5; 960], t) }
            track.fill(((t - 1.0) * MIX_RATE) as usize);
        }
        track.fill(4 * 48_000);
        assert_eq!((track.written, *pcm.lock().unwrap()), (192_000, 64_000));
        for (second, value) in [(0, 0.25), (1, 0.25), (2, 0.75), (3, 0.25)] {
            assert!(track.unmixed[second * 48_000..(second + 1) * 48_000].iter().all(|v| *v == value), "second {second}");
        }
        // Loud sound on both does not overflow.
        track.push(0, &[0.9; 960], 4.0);
        track.push(1, &[0.9; 960], 4.0);
        assert_eq!(track.unmixed.last(), Some(&1.0));
    }

    #[test]
    fn devices_keep_their_source() {
        assert_eq!(assign([None, None], &["speaker", "headset"]), [Some(0), Some(1)]);
        assert_eq!(assign([None, None], &["speaker", "speaker"]), [Some(0), None]);
        // The headset becomes the default for everything.
        assert_eq!(assign([Some("speaker"), Some("headset")], &["headset", "headset"]), [None, Some(0)]);
        assert_eq!(assign([None, Some("headset")], &["speaker", "headset"]), [Some(0), Some(1)]);
        assert_eq!(assign([Some("speaker"), None], &["tv"]), [Some(0), None]);
        assert_eq!(assign([Some("speaker"), Some("headset")], &[]), [None, None]);
    }

    #[test]
    fn a_microphone_that_keeps_failing_is_replaced() {
        let mut choice = Choice::default();
        let both = ["headset", "built-in"];
        choice.failed();
        assert_eq!(choice.pick(&both), 0);
        for _ in 0..2 { choice.failed() }
        choice.worked();
        for _ in 0..2 { choice.failed() }
        assert_eq!(choice.pick(&both), 0, "the failures were not in a row");
        choice.failed();
        assert_eq!(choice.pick(&both), 1);
        choice.worked();
        assert_eq!(choice.pick(&both), 1, "stays with the one that works");
        assert_eq!(choice.pick(&["usb", "built-in"]), 0, "a new preferred device is tried");
        // Alone, it is simply tried again.
        for _ in 0..7 { choice.failed() }
        assert_eq!(choice.pick(&["usb"]), 0);
    }

    #[test]
    fn sleep_does_not_count() {
        let mut clock = AwakeClock::default();
        assert_eq!(clock.advance(1_000, 0), 1_000);
        assert_eq!(clock.advance(10_001_000, 9_900_000), 10_001_000);
        // One hour asleep.
        assert_eq!(clock.advance(10_001_000 + 36_000_000_000 + 500_000, 10_400_000), 10_501_000);
        assert_eq!(clock.convert(36_010_501_000), 10_501_000);
    }
}
