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

/// One source on the recording timeline: always continuous from 0, holes are silence.
pub struct TrackTimeline {
    pub written: usize,
    pub unmixed: Vec<f32>,
    decimator: Decimator,
    on_pcm: Box<dyn FnMut(Vec<f32>)>,
}

impl TrackTimeline {
    /// Timestamps wobble by a few ms; only a larger difference is a real hole or overlap.
    const TOLERANCE: i64 = (0.02 * MIX_RATE) as i64;

    pub fn new(on_pcm: Box<dyn FnMut(Vec<f32>)>) -> Self {
        Self { written: 0, unmixed: Vec::new(), decimator: Decimator(vec![0.0; TAPS - 1]), on_pcm }
    }

    pub fn push(&mut self, samples: &[f32], time: f64) {
        let offset = (time * MIX_RATE).round() as i64 - self.written as i64;
        if offset > Self::TOLERANCE {
            self.fill(self.written + offset as usize);
            self.append(samples);
        } else if offset < -Self::TOLERANCE {
            // Older than what is already on the timeline.
            self.append(samples.get(offset.unsigned_abs() as usize..).unwrap_or_default());
        } else {
            self.append(samples);
        }
    }

    pub fn fill(&mut self, end: usize) {
        while self.written < end {
            self.append(&vec![0.0; (end - self.written).min(MIX_RATE as usize)]);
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
    fn sleep_does_not_count() {
        let mut clock = AwakeClock::default();
        assert_eq!(clock.advance(1_000, 0), 1_000);
        assert_eq!(clock.advance(10_001_000, 9_900_000), 10_001_000);
        // One hour asleep.
        assert_eq!(clock.advance(10_001_000 + 36_000_000_000 + 500_000, 10_400_000), 10_501_000);
        assert_eq!(clock.convert(36_010_501_000), 10_501_000);
    }
}
