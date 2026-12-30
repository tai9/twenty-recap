//! Decoded sound of any layout to the 48 kHz mono that everything here works with.
use super::timeline::MIX_RATE;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Format {
    pub float: bool,
    pub bits: u32,
    pub channels: usize,
    pub rate: u32,
}

impl Format {
    pub fn known(&self) -> bool {
        let sample = if self.float { [32, 64].contains(&self.bits) } else { [8, 16, 24, 32].contains(&self.bits) };
        sample && (1..=32).contains(&self.channels) && (4_000..=768_000).contains(&self.rate)
    }

    /// The channels averaged. `data` is interleaved; a torn sample at its end is left out.
    pub fn mono(&self, data: &[u8]) -> Vec<f32> {
        let size = self.bits as usize / 8;
        let value = |b: &[u8]| -> f32 {
            match (self.float, b) {
                (true, &[a, b, c, d]) => f32::from_le_bytes([a, b, c, d]),
                (true, &[a, b, c, d, e, f, g, h]) => f64::from_le_bytes([a, b, c, d, e, f, g, h]) as f32,
                // The only one without a sign.
                (false, &[a]) => (a as f32 - 128.0) / 128.0,
                (false, &[a, b]) => i16::from_le_bytes([a, b]) as f32 / 32_768.0,
                (false, &[a, b, c]) => i32::from_le_bytes([0, a, b, c]) as f32 / 2_147_483_648.0,
                (false, &[a, b, c, d]) => i32::from_le_bytes([a, b, c, d]) as f32 / 2_147_483_648.0,
                _ => 0.0,
            }
        };
        let average = |frame: &[u8]| frame.chunks_exact(size).map(value).sum::<f32>() / self.channels as f32;
        data.chunks_exact(size * self.channels).map(average).map(|v| if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 }).collect()
    }
}

/// To 48 kHz, exactly in step with the input however long it is.
pub struct Resampler {
    /// 48 kHz is `up / down` times the rate of the input.
    up: usize,
    down: usize,
    taps: usize,
    /// One filter of `taps` for each of the `up` positions between two input samples.
    filters: Vec<f32>,
    /// From the first sample that is still needed.
    input: Vec<f32>,
    /// Of the next output sample in `input`, in steps of 1 / up, not counting half a filter.
    position: usize,
}

impl Resampler {
    pub fn new(rate: u32) -> Resampler {
        use std::f64::consts::PI;
        let (rate, target) = (rate as usize, MIX_RATE as usize);
        let divisor = gcd(rate, target);
        let (up, down) = (target / divisor, rate / divisor);
        if up == down {
            return Resampler { up, down, taps: 0, filters: Vec::new(), input: Vec::new(), position: 0 };
        }
        // A high rate has more samples in the same time.
        let taps = 32 * rate.div_ceil(target);
        // In periods per input sample, a little under the lower of the two limits.
        let cutoff = 0.46 * (target as f64 / rate as f64).min(1.0);
        let mut filters = Vec::with_capacity(up * taps);
        for phase in 0..up {
            let raw: Vec<f64> = (0..taps)
                .map(|i| {
                    let x = i as f64 - (taps / 2 - 1) as f64 - phase as f64 / up as f64;
                    let sinc = if x == 0.0 { 2.0 * cutoff } else { (2.0 * PI * cutoff * x).sin() / (PI * x) };
                    sinc * (0.5 + 0.5 * (2.0 * PI * x / taps as f64).cos())
                })
                .collect();
            let sum: f64 = raw.iter().sum();
            filters.extend(raw.iter().map(|v| (v / sum) as f32));
        }
        Resampler { up, down, taps, filters, input: vec![0.0; taps / 2 - 1], position: 0 }
    }

    pub fn process(&mut self, samples: Vec<f32>) -> Vec<f32> {
        if self.taps == 0 {
            return samples;
        }
        self.input.extend_from_slice(&samples);
        let mut out = Vec::with_capacity(samples.len() * self.up / self.down + 1);
        while let Some(window) = self.input.get(self.position / self.up..).and_then(|rest| rest.get(..self.taps)) {
            let filter = &self.filters[self.position % self.up * self.taps..][..self.taps];
            out.push(window.iter().zip(filter).map(|(s, f)| s * f).sum());
            self.position += self.down;
        }
        let used = (self.position / self.up).min(self.input.len());
        self.input.drain(..used);
        self.position -= used * self.up;
        out
    }
}

fn gcd(a: usize, b: usize) -> usize { if b == 0 { a } else { gcd(b, a % b) } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_layout_gives_the_same_sound() {
        let format = |float, bits| Format { float, bits, channels: 2, rate: 48_000 };
        let two = |left: &[u8], right: &[u8]| [left, right, &[1]].concat();
        for (format, data) in [
            (format(true, 32), two(&0.5f32.to_le_bytes(), &0f32.to_le_bytes())),
            (format(true, 64), two(&0.5f64.to_le_bytes(), &0f64.to_le_bytes())),
            (format(false, 16), two(&16_384i16.to_le_bytes(), &[0; 2])),
            (format(false, 24), two(&[0, 0, 0x40], &[0; 3])),
            (format(false, 32), two(&(1i32 << 30).to_le_bytes(), &[0; 4])),
        ] {
            assert!(format.known());
            assert_eq!(format.mono(&data), [0.25], "{format:?}");
        }
        assert_eq!(Format { float: false, bits: 8, channels: 1, rate: 8_000 }.mono(&[0, 128, 192]), [-1.0, 0.0, 0.5]);
        assert_eq!(Format { channels: 1, ..format(true, 32) }.mono(&f32::NAN.to_le_bytes()), [0.0]);
        assert!(!Format { channels: 0, ..format(true, 32) }.known() && !format(true, 16).known() && !Format { rate: 0, ..format(false, 16) }.known());
    }

    #[test]
    fn a_tone_keeps_its_pitch_and_place_at_every_rate() {
        for rate in [8_000, 11_025, 16_000, 22_050, 32_000, 44_100, 48_000, 96_000, 192_000] {
            let tone = |rate: u32, i: usize| (i as f64 / rate as f64 * 1_000.0 * std::f64::consts::TAU).sin() as f32;
            let input: Vec<f32> = (0..rate as usize * 3).map(|i| tone(rate, i)).collect();
            let mut resampler = Resampler::new(rate);
            // Pieces of odd sizes, as decoders give them.
            let out: Vec<f32> = input.chunks(1_021).flat_map(|c| resampler.process(c.to_vec())).collect();
            assert!((143_700..=144_000).contains(&out.len()), "{rate}: {}", out.len());
            let worst = (1_000..out.len() - 1_000).map(|i| (out[i] - tone(48_000, i)).abs()).fold(0.0, f32::max);
            assert!(worst < 0.01, "{rate}: {worst}");
        }
    }

    #[test]
    fn what_48_khz_cannot_hold_is_taken_out() {
        // 30 kHz at 96 kHz would come back as 18 kHz.
        let input = (0..96_000).map(|i| (i as f64 / 96e3 * 30e3 * std::f64::consts::TAU).sin() as f32).collect();
        assert!(Resampler::new(96_000).process(input)[1_000..40_000].iter().all(|v| v.abs() < 0.01));
    }
}
