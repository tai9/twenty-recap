//! Pictures in NV12 (BT.709, video range), the format the H.264 encoder takes.

#[derive(Clone)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    /// width * height of brightness, then half as much of interleaved color. No padding.
    pub data: Vec<u8>,
}

/// The size of the video: at most 1920 pixels on each side, and even as the encoder requires.
pub fn fit(width: usize, height: usize, limit: usize) -> (usize, usize) {
    let scale = (limit as f64 / width.max(height) as f64).min(1.0);
    let side = |v: usize| (((v as f64 * scale).round() as usize) & !1).max(2);
    (side(width), side(height))
}

/// Bytes in a row and number of rows of a decoded NV12 image that should be `width` by `rows`. Only the amount of data
/// tells how long its rows are for every decoder, and some have more rows than they say.
pub fn nv12_layout(bytes: usize, width: usize, rows: usize) -> (usize, usize) {
    let stride = bytes * 2 / (rows * 3).max(1);
    if stride >= width && bytes * 2 % (rows * 3) == 0 { (stride, rows) } else { (width, bytes * 2 / (width * 3).max(1)) }
}

impl Picture {
    pub fn black(width: usize, height: usize) -> Picture {
        let mut data = vec![16; width * height];
        data.resize(width * height * 3 / 2, 128);
        Picture { width, height, data }
    }

    /// From a BGRA image with `stride` bytes per row, scaled to fit and centered on black.
    pub fn from_bgra(source: &[u8], stride: usize, (sw, sh): (usize, usize), (width, height): (usize, usize)) -> Picture {
        let mut out = Picture::black(width, height);
        let scale = (width as f64 / sw as f64).min(height as f64 / sh as f64);
        let side = |v: usize, max: usize| (((v as f64 * scale).round() as usize) & !1).clamp(2, max);
        let (w, h) = (side(sw, width), side(sh, height));
        let (left, top) = ((width - w) / 2 & !1, (height - h) / 2 & !1);
        let scaled;
        let (pixels, stride) = if (w, h) == (sw, sh) {
            (source, stride)
        } else {
            scaled = resize::<4>(source, stride, (sw, sh), (w, h));
            (&scaled[..], w * 4)
        };

        let (luma, chroma) = out.data.split_at_mut(width * height);
        for y in 0..h {
            let row = &pixels[y * stride..][..w * 4];
            for (l, p) in luma[(y + top) * width + left..][..w].iter_mut().zip(row.as_chunks::<4>().0) {
                *l = (16 + ((16 * p[0] as i32 + 157 * p[1] as i32 + 47 * p[2] as i32 + 128) >> 8)) as u8;
            }
        }
        for y in 0..h / 2 {
            let (a, b) = (&pixels[2 * y * stride..][..w * 4], &pixels[(2 * y + 1) * stride..][..w * 4]);
            let line = &mut chroma[(y + top / 2) * width + left..][..w];
            for ((c, a), b) in line.as_chunks_mut::<2>().0.iter_mut().zip(a.as_chunks::<8>().0).zip(b.as_chunks::<8>().0) {
                let sum = |i: usize| a[i] as i32 + a[i + 4] as i32 + b[i] as i32 + b[i + 4] as i32;
                let (blue, green, red) = (sum(0), sum(1), sum(2));
                c[0] = (128 + ((112 * blue - 86 * green - 26 * red + 512) >> 10)) as u8;
                c[1] = (128 + ((112 * red - 102 * green - 10 * blue + 512) >> 10)) as u8;
            }
        }
        out
    }

    /// The part of a decoded NV12 image at (`left`, `top`) that is `size` large, scaled to `target`. The image has `rows`
    /// rows of `stride` bytes and its colors follow right after them. None when that is not what `source` holds.
    pub fn from_nv12(source: &[u8], stride: usize, rows: usize, (left, top): (usize, usize), size: (usize, usize), target: (usize, usize)) -> Option<Picture> {
        // Colors come in pairs of rows and columns.
        let (left, top, w, h) = (left & !1, top & !1, size.0 & !1, size.1 & !1);
        if w == 0 || h == 0 || left + w > stride || top + h > rows || source.len() < stride * rows + stride * rows.div_ceil(2) {
            return None;
        }
        let luma = &source[top * stride + left..];
        let chroma = &source[(rows + top / 2) * stride + left..];
        let (width, height) = target;
        let data = if target == (w, h) {
            let plane = |from: &[u8], rows: usize| (0..rows).flat_map(|y| from[y * stride..][..w].to_vec()).collect::<Vec<u8>>();
            [plane(luma, h), plane(chroma, h / 2)].concat()
        } else {
            [resize::<1>(luma, stride, (w, h), target), resize::<2>(chroma, stride, (w / 2, h / 2), (width / 2, height / 2))].concat()
        };
        Some(Picture { width, height, data })
    }

    pub fn to_rgb(&self) -> Vec<u8> {
        let (luma, chroma) = self.data.split_at(self.width * self.height);
        let mut out = Vec::with_capacity(self.width * self.height * 3);
        for y in 0..self.height {
            let colors = &chroma[y / 2 * self.width..][..self.width];
            for (x, l) in luma[y * self.width..][..self.width].iter().enumerate() {
                let l = 1.1644 * (*l as f32 - 16.0);
                let (u, v) = (colors[x & !1] as f32 - 128.0, colors[x | 1] as f32 - 128.0);
                // `as u8` keeps the value between 0 and 255.
                out.extend([l + 1.7927 * v, l - 0.2132 * u - 0.5329 * v, l + 2.1124 * u].map(|c| (c + 0.5) as u8));
            }
        }
        out
    }
}

/// For each output position: the first input position and the share of each one from there.
fn shares(from: usize, to: usize) -> Vec<(usize, Vec<f32>)> {
    let scale = from as f64 / to as f64;
    (0..to)
        .map(|i| {
            let (start, end) = (i as f64 * scale, ((i + 1) as f64 * scale).min(from as f64));
            let first = (start as usize).min(from - 1);
            let last = (end.ceil() as usize).clamp(first + 1, from);
            let raw: Vec<f64> = (first..last).map(|p| (end.min(p as f64 + 1.0) - start.max(p as f64)).max(0.0)).collect();
            let sum: f64 = raw.iter().sum();
            (first, raw.iter().map(|v| (v / sum) as f32).collect())
        })
        .collect()
}

/// Each output pixel is the average of the area it covers, which keeps small text readable.
pub fn resize<const C: usize>(source: &[u8], stride: usize, (sw, sh): (usize, usize), (w, h): (usize, usize)) -> Vec<u8> {
    let columns = shares(sw, w);
    let mut out = Vec::with_capacity(w * h * C);
    // Two neighboring output rows can share an input row.
    let (mut row, mut row_index) = (vec![[0f32; C]; w], usize::MAX);
    let mut sum = vec![[0f32; C]; w];
    for (first, weights) in shares(sh, h) {
        sum.fill([0.0; C]);
        for (y, weight) in (first..).zip(&weights) {
            if y != row_index {
                let line = source[y * stride..][..sw * C].as_chunks::<C>().0;
                for (cell, (x, shares)) in row.iter_mut().zip(&columns) {
                    *cell = [0.0; C];
                    for (pixel, share) in line[*x..].iter().zip(shares) {
                        for c in 0..C { cell[c] += pixel[c] as f32 * share }
                    }
                }
                row_index = y;
            }
            for (s, r) in sum.iter_mut().zip(&row) {
                for c in 0..C { s[c] += r[c] * weight }
            }
        }
        out.extend(sum.iter().flat_map(|s| s.map(|v| (v + 0.5) as u8)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_survive_the_round_trip() {
        for bgra in [[0, 0, 0, 255], [255, 255, 255, 255], [0, 0, 255, 255], [0, 255, 0, 255], [255, 0, 0, 255], [90, 140, 200, 255u8]] {
            // Four bytes of padding at the end of each row, as a graphics card returns them.
            let source: Vec<u8> = (0..4).flat_map(|_| [bgra; 4].concat().into_iter().chain([7; 4])).collect();
            let rgb = Picture::from_bgra(&source, 20, (4, 4), (4, 4)).to_rgb();
            for pixel in rgb.as_chunks::<3>().0 {
                for c in 0..3 { assert!(pixel[c].abs_diff(bgra[2 - c]) <= 4, "{bgra:?} became {pixel:?}") }
            }
        }
    }

    #[test]
    fn sizes_are_even_and_fit() {
        assert_eq!(fit(2560, 1440, 1920), (1920, 1080));
        assert_eq!(fit(1366, 768, 1920), (1366, 768));
        assert_eq!(fit(1367, 769, 1920), (1366, 768));
        assert_eq!(fit(1440, 2560, 1920), (1080, 1920));
    }

    #[test]
    fn the_layout_of_a_decoded_image_follows_from_its_size() {
        assert_eq!(nv12_layout(1920 * 1088 * 3 / 2, 1920, 1088), (1920, 1088));
        assert_eq!(nv12_layout(2048 * 1088 * 3 / 2, 1920, 1088), (2048, 1088));
        // Eight rows that were not announced.
        assert_eq!(nv12_layout(1920 * 1088 * 3 / 2, 1920, 1080), (1920, 1088));
        assert_eq!(nv12_layout(10, 1920, 1080), (1920, 0));
    }

    #[test]
    fn a_decoded_image_is_cropped_and_scaled() {
        // 8 x 6 visible at (2, 2) of 12 x 10, in rows of 16 bytes. What is outside is 99.
        let mut source = vec![99; 16 * 15];
        for y in 0..6 {
            source[(y + 2) * 16 + 2..][..8].fill(40 + y as u8);
        }
        for y in 0..3 {
            source[(10 + y + 1) * 16 + 2..][..8].copy_from_slice(&[100, 200, 100, 200, 100, 200, 100, 200]);
        }
        let whole = Picture::from_nv12(&source, 16, 10, (2, 2), (8, 6), (8, 6)).unwrap();
        assert_eq!((&whole.data[..8], &whole.data[40..48]), (&[40; 8][..], &[45; 8][..]));
        assert_eq!(whole.data[48..], [100, 200].repeat(12));
        let small = Picture::from_nv12(&source, 16, 10, (2, 2), (8, 6), (4, 2)).unwrap();
        assert_eq!(small.data, [41, 41, 41, 41, 44, 44, 44, 44, 100, 200, 100, 200]);
        // Sizes that do not fit the data.
        assert!(Picture::from_nv12(&source, 16, 11, (2, 2), (8, 6), (8, 6)).is_none());
        assert!(Picture::from_nv12(&source, 16, 10, (10, 2), (8, 6), (8, 6)).is_none());
    }

    #[test]
    fn a_smaller_screen_is_centered() {
        let picture = Picture::from_bgra(&[255; 100 * 50 * 4], 400, (100, 50), (200, 200));
        assert_eq!(picture.data[10 * 200 + 100], 16);
        assert_eq!(picture.data[100 * 200 + 3], 235);
        assert_eq!(picture.data[190 * 200 + 100], 16);
    }

    #[test]
    fn scaling_averages() {
        let checkers: Vec<u8> = (0..64 * 64).map(|i| if (i / 64 + i) % 2 == 0 { 0 } else { 200 }).collect();
        assert!(resize::<1>(&checkers, 64, (64, 64), (32, 32)).iter().all(|v| *v == 100));
        assert_eq!(resize::<1>(&[10; 90], 10, (10, 9), (7, 5)), [10; 35]);
        assert_eq!(resize::<1>(&[10; 90], 10, (10, 9), (17, 15)), [10; 255]);
    }
}
