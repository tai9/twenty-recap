//! Turns a fragmented MP4 into a normal one, in place and without copying the media.
//!
//! While recording, the file is a series of fragments (`moof` + `mdat`), so a crash leaves everything up to the last
//! one readable. But a fragmented file has no index, so a browser cannot seek in it well. On stop, one index (`moov`)
//! for the whole file is written at the end, and the old index boxes are renamed `free`, which players skip.
//! Layout: ISO/IEC 14496-12.
use anyhow::{Context, Result, bail, ensure};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

type Kind = [u8; 4];

/// Big-endian fields, read in order.
struct Fields<'a>(&'a [u8]);
impl<'a> Fields<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n).context("box too short")?;
        self.0 = rest;
        Ok(head)
    }
    fn u32(&mut self) -> Result<u32> { Ok(u32::from_be_bytes(self.take(4)?.try_into()?)) }
    fn u64(&mut self) -> Result<u64> { Ok(u64::from_be_bytes(self.take(8)?.try_into()?)) }
    /// 64 bits in version 1, 32 bits in version 0.
    fn long(&mut self, version: u8) -> Result<u64> { if version == 1 { self.u64() } else { Ok(self.u32()? as u64) } }
    /// Version and flags.
    fn head(&mut self) -> Result<(u8, u32)> { let v = self.u32()?; Ok(((v >> 24) as u8, v & 0xFF_FFFF)) }
}

fn children(mut data: &[u8]) -> Result<Vec<(Kind, &[u8])>> {
    let mut out = Vec::new();
    while data.len() >= 8 {
        let mut f = Fields(data);
        let (mut size, kind) = (f.u32()? as usize, f.take(4)?.try_into()?);
        let mut header = 8;
        if size == 1 { size = f.u64()? as usize; header = 16 }
        if size == 0 { size = data.len() }
        ensure!(size >= header && size <= data.len(), "bad box size");
        out.push((kind, &data[header..size]));
        data = &data[size..];
    }
    Ok(out)
}

fn child<'a>(data: &'a [u8], kind: &Kind) -> Result<&'a [u8]> {
    children(data)?.into_iter().find(|c| c.0 == *kind).map(|c| c.1).with_context(|| format!("no {} box", String::from_utf8_lossy(kind)))
}

fn put(kind: &Kind, body: &[u8]) -> Vec<u8> {
    [&(body.len() as u32 + 8).to_be_bytes()[..], kind, body].concat()
}

/// A box that starts with a version, flags and a number of entries.
fn table(kind: &Kind, version: u8, entries: usize, body: Vec<u8>) -> Vec<u8> {
    put(kind, &[&((version as u32) << 24).to_be_bytes()[..], &(entries as u32).to_be_bytes(), &body].concat())
}

/// `mvhd` and `mdhd` in version 1, with a new duration.
fn with_duration(kind: &Kind, data: &[u8], duration: u64) -> Result<Vec<u8>> {
    let mut f = Fields(data);
    let (version, flags) = f.head()?;
    let (created, modified, scale) = (f.long(version)?, f.long(version)?, f.u32()?);
    f.long(version)?;
    let head = (1 << 24 | flags).to_be_bytes();
    Ok(put(kind, &[&head[..], &created.to_be_bytes(), &modified.to_be_bytes(), &scale.to_be_bytes(), &duration.to_be_bytes(), f.0].concat()))
}

fn time_scale(data: &[u8]) -> Result<u32> {
    let mut f = Fields(data);
    let (version, _) = f.head()?;
    f.long(version)?;
    f.long(version)?;
    let scale = f.u32()?;
    ensure!(scale > 0, "time scale is 0");
    Ok(scale)
}

/// Neighbors with the same value become one (count, value) entry.
fn runs<T: PartialEq + Copy>(values: impl Iterator<Item = T>) -> Vec<(u32, T)> {
    let mut out: Vec<(u32, T)> = Vec::new();
    for v in values {
        match out.last_mut() {
            Some((n, last)) if *last == v => *n += 1,
            _ => out.push((1, v)),
        }
    }
    out
}

#[derive(Default)]
struct Track {
    id: u32,
    scale: u32,
    /// From `trex`: duration, size, flags.
    defaults: [u32; 3],
    samples: Vec<Sample>,
    /// Position in the file, number of samples.
    chunks: Vec<(u64, u32)>,
    end: u64,
}

struct Sample { duration: u32, size: u32, key: bool, shift: i32 }

impl Track {
    /// The boxes of `stbl` that describe the samples.
    fn tables(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let pairs = |list: Vec<(u32, u32)>| list.iter().flat_map(|(n, v)| [n.to_be_bytes(), v.to_be_bytes()].concat()).collect::<Vec<u8>>();
        let durations = runs(self.samples.iter().map(|s| s.duration));
        out.extend(table(b"stts", 0, durations.len(), pairs(durations)));
        if self.samples.iter().any(|s| s.shift != 0) {
            let shifts = runs(self.samples.iter().map(|s| s.shift as u32));
            out.extend(table(b"ctts", 1, shifts.len(), pairs(shifts)));
        }
        if self.samples.iter().any(|s| !s.key) {
            let keys: Vec<u32> = (1..).zip(&self.samples).filter(|(_, s)| s.key).map(|(i, _)| i).collect();
            out.extend(table(b"stss", 0, keys.len(), keys.iter().flat_map(|k| k.to_be_bytes()).collect()));
        }
        let mut chunk = 1u32;
        let mut layout = Vec::new();
        let chunk_runs = runs(self.chunks.iter().map(|c| c.1));
        for (n, samples) in &chunk_runs {
            layout.extend([chunk.to_be_bytes(), samples.to_be_bytes(), 1u32.to_be_bytes()].concat());
            chunk += n;
        }
        out.extend(table(b"stsc", 0, chunk_runs.len(), layout));
        let sizes = self.samples.iter().flat_map(|s| s.size.to_be_bytes()).collect::<Vec<u8>>();
        // The first field is the size shared by every sample; 0 means that a list follows.
        out.extend(put(b"stsz", &[&[0; 8][..], &(self.samples.len() as u32).to_be_bytes(), &sizes].concat()));
        out.extend(table(b"co64", 0, self.chunks.len(), self.chunks.iter().flat_map(|c| c.0.to_be_bytes()).collect()));
        out
    }

    fn seconds(&self) -> f64 { self.end as f64 / self.scale as f64 }
}

/// Adds the samples of one `moof` that starts at `start`. Returns false when their data is not completely in the file.
fn read_fragment(moof: &[u8], start: u64, file_end: u64, tracks: &mut [Track], index: &HashMap<u32, usize>) -> Result<bool> {
    let mut found = Vec::new();
    let mut previous_end = start;
    for (_, traf) in children(moof)?.into_iter().filter(|c| c.0 == *b"traf") {
        let mut f = Fields(child(traf, b"tfhd")?);
        let (_, flags) = f.head()?;
        let at = *index.get(&f.u32()?).context("fragment of an unknown track")?;
        let base = if flags & 1 != 0 { f.u64()? } else if flags & 0x2_0000 != 0 { start } else { previous_end };
        if flags & 2 != 0 { f.u32()?; }
        let mut defaults = tracks[at].defaults;
        for (bit, value) in [8, 0x10, 0x20].iter().zip(&mut defaults) {
            if flags & bit != 0 { *value = f.u32()? }
        }
        let decode_time = match child(traf, b"tfdt") {
            Ok(data) => { let mut f = Fields(data); let (version, _) = f.head()?; Some(f.long(version)?) }
            Err(_) => None,
        };
        let (mut position, mut samples, mut chunks) = (base, Vec::new(), Vec::new());
        for (_, trun) in children(traf)?.into_iter().filter(|c| c.0 == *b"trun") {
            let mut f = Fields(trun);
            let (_, flags) = f.head()?;
            let count = f.u32()?;
            if flags & 1 != 0 { position = base.checked_add_signed(f.u32()? as i32 as i64).context("bad data offset")? }
            let mut first_flags = if flags & 4 != 0 { Some(f.u32()?) } else { None };
            if count > 0 { chunks.push((position, count)) }
            for _ in 0..count {
                let mut own = |bit: u32, default: u32| if flags & bit != 0 { f.u32() } else { Ok(default) };
                let (duration, size) = (own(0x100, defaults[0])?, own(0x200, defaults[1])?);
                let sample_flags = own(0x400, first_flags.take().unwrap_or(defaults[2]))?;
                let shift = own(0x800, 0)? as i32;
                samples.push(Sample { duration, size, key: sample_flags & 0x1_0000 == 0, shift });
                position += size as u64;
            }
        }
        if position > file_end {
            return Ok(false);
        }
        previous_end = position;
        found.push((at, decode_time, samples, chunks));
    }
    for (at, decode_time, samples, chunks) in found {
        let track = &mut tracks[at];
        // Frames skipped between two fragments: the one before the hole stays on screen.
        if let (Some(time), Some(last)) = (decode_time, track.samples.last_mut()) && time > track.end {
            last.duration = last.duration.checked_add((time - track.end).try_into()?).context("hole too long")?;
            track.end = time;
        }
        track.end += samples.iter().map(|s| s.duration as u64).sum::<u64>();
        track.samples.extend(samples);
        track.chunks.extend(chunks);
    }
    Ok(true)
}

/// Also repairs a file cut by a crash. False when the file is already a normal MP4, which is left alone.
/// `expected` is the duration in seconds; when the result would be far from it, nothing is changed.
/// The file still plays as before after any error.
pub fn index(path: &Path, expected: Option<f64>) -> Result<bool> {
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let file_end = file.metadata()?.len();

    let mut old: Vec<(Kind, u64)> = Vec::new();
    let (mut moov, mut tracks, mut by_id) = (Vec::new(), Vec::new(), HashMap::new());
    let (mut at, mut fragments) = (0, 0);
    // The end of the part worth keeping. Anything cut off after it goes away.
    let mut end = 0;
    while at + 8 <= file_end {
        let mut header = [0; 16];
        file.seek(SeekFrom::Start(at))?;
        file.read_exact(&mut header[..8])?;
        let mut f = Fields(&header);
        let (mut size, kind): (u64, Kind) = (f.u32()? as u64, f.take(4)?.try_into()?);
        let mut header_size = 8;
        if size == 1 {
            file.read_exact(&mut header[8..])?;
            size = u64::from_be_bytes(header[8..].try_into()?);
            header_size = 16;
        }
        // 0: up to the end of the file, for the last box.
        if size < header_size || at + size > file_end { break }
        if kind == *b"moov" || kind == *b"moof" {
            let mut body = vec![0; (size - header_size) as usize];
            file.seek(SeekFrom::Start(at + header_size))?;
            file.read_exact(&mut body)?;
            if kind == *b"moov" {
                ensure!(moov.is_empty(), "two indexes");
                if child(&body, b"mvex").is_err() { return Ok(false) }
                (tracks, by_id) = read_tracks(&body)?;
                moov = body;
            } else {
                ensure!(!moov.is_empty(), "fragment before the header");
                if !read_fragment(&body, at, file_end, &mut tracks, &by_id)? { break }
                fragments += 1;
            }
        }
        if ![*b"ftyp", *b"mdat", *b"free", *b"skip"].contains(&kind) { old.push((kind, at)) }
        at += size;
        end = at;
    }
    ensure!(fragments > 0, "no fragment");
    tracks.retain(|t| !t.samples.is_empty());
    for t in &tracks {
        ensure!(t.samples[0].key, "track {} does not start with a key frame", t.id);
        if let Some(expected) = expected {
            ensure!((t.seconds() - expected).abs() < 1.0, "track {} is {:.2} s long instead of {expected:.2} s", t.id, t.seconds());
        }
    }
    let new = put(b"moov", &rebuild(&moov, &tracks)?);

    if end < file_end { file.set_len(end)? }
    file.seek(SeekFrom::Start(end))?;
    // On disk before the old index goes away.
    if let Err(e) = file.write_all(&new).and_then(|_| file.sync_all()) {
        // The disk is full: without the unfinished index the fragments still play.
        file.set_len(end)?;
        return Err(e.into());
    }
    rename(&mut file, &old)?;
    file.sync_all()?;
    Ok(true)
}

fn rename(file: &mut File, boxes: &[(Kind, u64)]) -> Result<()> {
    for (_, at) in boxes {
        file.seek(SeekFrom::Start(at + 4))?;
        file.write_all(b"free")?;
    }
    Ok(())
}

fn read_tracks(moov: &[u8]) -> Result<(Vec<Track>, HashMap<u32, usize>)> {
    let (mut tracks, mut by_id) = (Vec::new(), HashMap::new());
    for (_, trak) in children(moov)?.into_iter().filter(|c| c.0 == *b"trak") {
        let id = track_id(trak)?;
        by_id.insert(id, tracks.len());
        tracks.push(Track { id, scale: time_scale(child(child(trak, b"mdia")?, b"mdhd")?)?, ..Track::default() });
    }
    for (_, trex) in children(child(moov, b"mvex")?)?.into_iter().filter(|c| c.0 == *b"trex") {
        let mut f = Fields(trex);
        f.head()?;
        let track = *by_id.get(&f.u32()?).context("defaults of an unknown track")?;
        f.u32()?;
        tracks[track].defaults = [f.u32()?, f.u32()?, f.u32()?];
    }
    Ok((tracks, by_id))
}

fn track_id(trak: &[u8]) -> Result<u32> {
    let mut f = Fields(child(trak, b"tkhd")?);
    let (version, _) = f.head()?;
    f.long(version)?;
    f.long(version)?;
    f.u32()
}

/// The content of the new `moov`: everything from the old one except the tables, the durations and `mvex`.
fn rebuild(moov: &[u8], tracks: &[Track]) -> Result<Vec<u8>> {
    let scale = time_scale(child(moov, b"mvhd")?)?;
    let length = |t: &Track| (t.seconds() * scale as f64).round() as u64;
    let mut out = Vec::new();
    for (kind, data) in children(moov)? {
        match &kind {
            b"mvhd" => out.extend(with_duration(&kind, data, tracks.iter().map(length).max().context("no track")?)?),
            b"mvex" => {}
            b"trak" => {
                let id = track_id(data)?;
                // A track without any sample is left out.
                let Some(track) = tracks.iter().find(|t| t.id == id) else { continue };
                out.extend(put(&kind, &rebuild_track(data, track, length(track))?));
            }
            _ => out.extend(put(&kind, data)),
        }
    }
    Ok(out)
}

fn rebuild_track(trak: &[u8], track: &Track, length: u64) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    for (kind, data) in children(trak)? {
        match &kind {
            b"tkhd" => {
                let mut f = Fields(data);
                let (version, flags) = f.head()?;
                let (created, modified) = (f.long(version)?, f.long(version)?);
                let id = f.take(8)?;
                f.long(version)?;
                let head = (1 << 24 | flags).to_be_bytes();
                out.extend(put(&kind, &[&head[..], &created.to_be_bytes(), &modified.to_be_bytes(), id, &length.to_be_bytes(), f.0].concat()));
            }
            b"edts" => {
                // A length of 0 means "all of it" in a fragmented file and "nothing" in a normal one.
                let mut f = Fields(child(data, b"elst")?);
                let (version, _) = f.head()?;
                let count = f.u32()?;
                let mut entries = Vec::new();
                for _ in 0..count {
                    let duration = f.long(version)?;
                    let start = if version == 1 { f.u64()? as i64 } else { f.u32()? as i32 as i64 };
                    let duration = if duration == 0 { length } else { duration };
                    entries.extend([&duration.to_be_bytes()[..], &start.to_be_bytes(), f.take(4)?].concat());
                }
                out.extend(put(&kind, &table(b"elst", 1, count as usize, entries)));
            }
            b"mdia" => {
                let mut media = Vec::new();
                for (kind, data) in children(data)? {
                    match &kind {
                        b"mdhd" => media.extend(with_duration(&kind, data, track.end)?),
                        b"minf" => {
                            let mut info = Vec::new();
                            for (kind, data) in children(data)? {
                                if kind == *b"stbl" {
                                    let description = put(b"stsd", child(data, b"stsd")?);
                                    info.extend(put(&kind, &[description, track.tables()].concat()));
                                } else {
                                    info.extend(put(&kind, data));
                                }
                            }
                            media.extend(put(&kind, &info));
                        }
                        _ => media.extend(put(&kind, data)),
                    }
                }
                out.extend(put(&kind, &media));
            }
            _ => out.extend(put(&kind, data)),
        }
    }
    if track.samples.iter().map(|s| s.duration as u64).sum::<u64>() != track.end { bail!("durations do not add up") }
    Ok(out)
}

/// ffmpeg makes the files and judges the result, so these tests only run where it is installed.
#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::process::Command;

    struct Dir(PathBuf);
    impl Drop for Dir { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

    fn run(program: &str, args: &[&str]) -> String {
        let out = Command::new(program).args(["-v", "error"]).args(args).output().unwrap();
        let errors = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success() && errors.trim().is_empty(), "{program} {args:?}: {errors}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// 20 s of moving picture and tone in fragments of 2 s.
    fn sample(name: &str, movflags: &str, b_frames: &str) -> (Dir, PathBuf) {
        let dir = Dir(std::env::temp_dir().join(format!("recap-fragments-{name}-{}", std::process::id())));
        std::fs::create_dir_all(&dir.0).unwrap();
        let path = dir.0.join("video.mp4");
        run("ffmpeg", &["-f", "lavfi", "-i", "testsrc=size=320x180:rate=10:duration=20", "-f", "lavfi", "-i", "sine=duration=20:sample_rate=48000",
            "-c:v", "libx264", "-g", "20", "-bf", b_frames, "-pix_fmt", "yuv420p", "-c:a", "aac", "-movflags", movflags, path.to_str().unwrap()]);
        (dir, path)
    }

    fn packets(path: &Path, stream: &str) -> Vec<String> {
        run("ffprobe", &["-select_streams", stream, "-show_entries", "packet=pts_time,dts_time,size,flags", "-of", "csv=p=0", path.to_str().unwrap()])
            .lines().map(|l| l.trim_end_matches(',').to_string()).collect()
    }

    fn pictures(path: &Path, from: &str) -> String { run("ffmpeg", &["-ss", from, "-i", path.to_str().unwrap(), "-map", "0:v", "-fps_mode", "passthrough", "-f", "md5", "-"]) }

    #[test]
    fn the_index_describes_the_same_media() {
        for (name, movflags, b_frames) in [
            ("plain", "frag_keyframe+empty_moov", "0"),
            ("cmaf", "frag_keyframe+empty_moov+default_base_moof", "0"),
            ("noedit", "frag_keyframe+empty_moov+omit_tfhd_offset", "2"),
        ] {
            let (_dir, path) = sample(name, movflags, b_frames);
            let before = (packets(&path, "v"), packets(&path, "a"), pictures(&path, "0"));
            let seconds = || run("ffprobe", &["-show_entries", "format=duration", "-of", "csv=p=0", path.to_str().unwrap()]).trim().parse::<f64>().unwrap();
            let duration = seconds();
            assert!(index(&path, Some(20.0)).unwrap());
            assert_eq!((packets(&path, "v"), packets(&path, "a"), pictures(&path, "0")), before, "{name}");
            assert_eq!(before.0.len(), 200);
            let bytes = std::fs::read(&path).unwrap();
            let kinds: Vec<Kind> = children(&bytes).unwrap().iter().map(|c| c.0).collect();
            assert!(kinds.ends_with(b"moov".as_chunks().0) && !kinds.contains(b"moof") && !kinds.contains(b"mfra"), "{name}");
            assert!((seconds() - duration).abs() < 0.05, "{name}: {} instead of {duration}", seconds());
            // Seeking works, and a second pass does not touch the file.
            pictures(&path, "13.3");
            assert!(!index(&path, None).unwrap());
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
        }
    }

    #[test]
    fn a_file_cut_by_a_crash_is_repaired() {
        let (_dir, path) = sample("cut", "frag_keyframe+empty_moov+default_base_moof", "0");
        let whole = packets(&path, "v");
        let file = OpenOptions::new().write(true).open(&path).unwrap();
        file.set_len(file.metadata().unwrap().len() * 6 / 10).unwrap();
        index(&path, None).unwrap();
        let kept = packets(&path, "v");
        assert!((80..140).contains(&kept.len()), "{}", kept.len());
        assert_eq!(kept[..], whole[..kept.len()]);
        pictures(&path, "0");
    }

    #[test]
    fn a_wrong_duration_leaves_the_file_alone() {
        let (_dir, path) = sample("wrong", "frag_keyframe+empty_moov", "0");
        let before = std::fs::read(&path).unwrap();
        assert!(index(&path, Some(30.0)).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
}
