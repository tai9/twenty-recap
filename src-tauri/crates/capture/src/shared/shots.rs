//! Saves a JPEG when the picture has changed and settled (a new slide, another window). Same rules as swift/Shots.swift.
use super::picture::{Picture, fit, resize};
use std::path::PathBuf;

pub const INTERVAL: f64 = 2.0;
const COLUMNS: usize = 64;
const ROWS: usize = 36;
const MINIMUM_GAP: f64 = 5.0;
const LIMIT: usize = 120;
const MAX_WIDTH: usize = 1600;
/// Shares of the picture that differ. A webcam tile moves all the time, so "still" cannot mean identical.
const CHANGED: f64 = 0.05;
const STILL: f64 = 0.03;

pub struct Shots {
    dir: PathBuf,
    saved: Option<(Vec<u8>, f64)>,
    previous: Option<Vec<u8>>,
    count: usize,
}

impl Shots {
    pub fn new(dir: PathBuf) -> Shots { Shots { dir, saved: None, previous: None, count: 0 } }

    /// Call every `INTERVAL` seconds.
    pub fn check(&mut self, picture: &Picture, time: f64) -> anyhow::Result<()> {
        if self.count >= LIMIT {
            return Ok(());
        }
        let thumbnail = thumbnail(picture);
        let previous = self.previous.replace(thumbnail.clone());
        if let (Some((saved, at)), Some(previous)) = (&self.saved, previous) {
            let new = time - at >= MINIMUM_GAP && difference(&thumbnail, saved) > CHANGED && difference(&thumbnail, &previous) < STILL;
            if !new {
                return Ok(());
            }
        }
        self.save(picture, time)?;
        self.saved = Some((thumbnail, time));
        self.count += 1;
        Ok(())
    }

    fn save(&self, picture: &Picture, time: f64) -> anyhow::Result<()> {
        let s = time as u64;
        let name = format!("{:02}-{:02}-{:02}.jpg", s / 3600, s / 60 % 60, s % 60);
        let size = (picture.width, picture.height);
        let mut pixels = picture.to_rgb();
        let mut target = size;
        if size.0 > MAX_WIDTH {
            target = fit(size.0, size.1, MAX_WIDTH * size.0.max(size.1) / size.0);
            pixels = resize::<3>(&pixels, size.0 * 3, size, target);
        }
        let mut jpeg = Vec::new();
        jpeg_encoder::Encoder::new(&mut jpeg, 80).encode(&pixels, target.0 as u16, target.1 as u16, jpeg_encoder::ColorType::Rgb)?;
        std::fs::write(self.dir.join(name), jpeg)?;
        Ok(())
    }
}

/// Average brightness of each cell, from 64 points per cell.
fn thumbnail(picture: &Picture) -> Vec<u8> {
    let mut sums = vec![0u32; COLUMNS * ROWS];
    for j in 0..ROWS * 8 {
        let y = j * picture.height / (ROWS * 8);
        for i in 0..COLUMNS * 8 {
            let x = i * picture.width / (COLUMNS * 8);
            sums[j / 8 * COLUMNS + i / 8] += picture.data[y * picture.width + x] as u32;
        }
    }
    sums.iter().map(|s| (s / 64) as u8).collect()
}

fn difference(a: &[u8], b: &[u8]) -> f64 {
    a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 10).count() as f64 / a.len() as f64
}
