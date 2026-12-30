//! An audio or video file the user already has: its sound for the recognizer, a copy the app can play, and screenshots.
//! The decoders are the ones of the system. The original is only ever read.
use crate::platform::media as platform;
use anyhow::{Context, Result, bail};
use recap_lang::{tr, trf};
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// What the system's decoders say about a file.
#[derive(serde::Deserialize)]
pub(crate) struct Info {
    pub video: bool,
    pub duration: f64,
    pub plays: bool,
}

/// Is told how much is done, 0 to 1. False ends the work, which then returns early without an error.
pub type GoOn<'a> = &'a mut dyn FnMut(f64) -> bool;

/// What a converted file needs at most, in bytes a second: the bit rates of recordings.
const VIDEO_RATE: f64 = 125_000.0;
const AUDIO_RATE: f64 = 13_000.0;

#[derive(Clone, Debug)]
pub struct Media {
    pub path: PathBuf,
    pub bytes: u64,
    /// There is a picture that this computer can decode.
    pub video: bool,
    /// Seconds.
    pub duration: f64,
    /// The app can play a copy of it. If not, it has to be converted.
    pub plays: bool,
}

/// WebM or MKV, whatever the file is called: both start like this.
#[cfg(target_os = "macos")]
fn is_matroska(path: &Path) -> bool {
    let mut start = [0; 4];
    File::open(path).and_then(|mut f| f.read_exact(&mut start)).is_ok() && start == [0x1a, 0x45, 0xdf, 0xa3]
}

#[cfg(target_os = "macos")]
fn no_matroska() -> anyhow::Error {
    anyhow::anyhow!(tr!(
        "WebM and MKV files cannot be opened on a Mac. Convert it to MP4 first, then import that file. MP4, MOV, M4A, MP3 and WAV work.",
        "Máy Mac không mở được tệp WebM và MKV. Hãy đổi sang MP4 trước rồi nhập tệp đó. Các loại dùng được: MP4, MOV, M4A, MP3, WAV."
    ))
}

impl Media {
    /// Fails with what to tell the user when there is nothing to transcribe in it.
    pub fn open(path: &Path) -> Result<Media> {
        let meta = fs::metadata(path).map_err(|e| match e.kind() {
            ErrorKind::NotFound => anyhow::anyhow!(tr!("The file was not found.", "Không tìm thấy tệp.")),
            _ => anyhow::Error::new(e).context(tr!("Could not read the file", "Không đọc được tệp")),
        })?;
        if !meta.is_file() {
            bail!(tr!("Choose an audio or video file, not a folder.", "Hãy chọn một tệp âm thanh hoặc video, không phải thư mục."));
        }
        if meta.len() == 0 {
            bail!(tr!("This file is empty.", "Tệp này trống."));
        }
        // The decoders do not say so when the user may not read it.
        File::open(path).context(tr!("Could not read the file", "Không đọc được tệp"))?;
        let info = platform::info(path);
        #[cfg(target_os = "macos")]
        let info = info.map_err(|e| if is_matroska(path) { no_matroska() } else { e });
        let Info { video, duration, plays } = info?;
        Ok(Media { path: path.to_path_buf(), bytes: meta.len(), video, duration, plays })
    }

    /// `copy`: what is heard is also written there as an M4A file.
    pub fn sound(&self, copy: Option<&Path>) -> Result<Sound> {
        Ok(Sound { inner: platform::Sound::open(&self.path, copy)?, given: 0, duration: self.duration })
    }

    /// The same screenshots as when recording: HH-MM-SS.jpg when the picture has changed and settled.
    pub fn screenshots(&self, dir: &Path, go_on: GoOn) -> Result<()> {
        platform::screenshots(&self.path, dir, &mut |time| go_on((time / self.duration).min(1.0)))
    }

    /// Writes a video the app can play, in the size and quality of a recording.
    pub fn convert(&self, to: &Path, go_on: GoOn) -> Result<()> {
        platform::convert(&self.path, to, &mut |time| go_on((time / self.duration).min(1.0)))
    }

    /// The disk space that `convert`, or the copy made by `sound`, needs.
    pub fn converted_bytes(&self) -> u64 {
        (self.duration * if self.video { VIDEO_RATE } else { AUDIO_RATE }) as u64
    }

    /// A copy that shares its disk space with the original until one of them is changed. False where that is not possible.
    pub fn clone_to(&self, to: &Path) -> bool {
        #[cfg(target_os = "macos")]
        return platform::clone_file(&self.path, to);
        #[cfg(not(target_os = "macos"))]
        {
            let _ = to;
            false
        }
    }

    pub fn copy_to(&self, to: &Path, go_on: GoOn) -> Result<()> {
        let failed = tr!("Could not copy the file", "Không chép được tệp");
        let (mut from, mut to) = (File::open(&self.path).context(failed)?, File::create_new(to).context(failed)?);
        let (mut piece, mut done) = (vec![0; 1 << 20], 0u64);
        loop {
            let n = from.read(&mut piece).context(failed)?;
            if n == 0 {
                return to.flush().context(failed);
            }
            to.write_all(&piece[..n]).context(failed)?;
            done += n as u64;
            if !go_on((done as f64 / self.bytes as f64).min(1.0)) {
                return Ok(());
            }
        }
    }

    /// When it was recorded: what the file says, else the earlier of its two dates on disk, which is at least not later
    /// than now. None when neither makes sense.
    pub fn recorded_at(&self) -> Option<SystemTime> {
        let year_2000 = SystemTime::UNIX_EPOCH + Duration::from_secs(946_684_800);
        let sensible = |t: &SystemTime| (year_2000..=SystemTime::now()).contains(t);
        let inside = File::open(&self.path).ok().and_then(|mut f| movie_date(&mut f)).filter(sensible);
        inside.or_else(|| {
            let meta = fs::metadata(&self.path).ok()?;
            [meta.created(), meta.modified()].into_iter().flatten().filter(sensible).min()
        })
    }
}

/// The creation date in the `mvhd` box of an MP4, M4A or MOV file.
fn movie_date(file: &mut (impl Read + Seek)) -> Option<SystemTime> {
    let end = find_box(file, 0, u64::MAX, b"moov")?;
    let start = file.stream_position().ok()?;
    find_box(file, start, end, b"mvhd")?;
    let mut head = [0; 12];
    file.read_exact(&mut head).ok()?;
    // 64 bits in version 1, 32 bits in version 0.
    let seconds = if head[0] == 1 { u64::from_be_bytes(head[4..].try_into().ok()?) } else { u32::from_be_bytes(head[4..8].try_into().ok()?).into() };
    // Counted from 1904.
    SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(seconds.checked_sub(2_082_844_800)?))
}

/// Leaves `file` at the content of the first box of this kind between `at` and `end`, and returns where it ends.
fn find_box(file: &mut (impl Read + Seek), mut at: u64, end: u64, kind: &[u8; 4]) -> Option<u64> {
    while at < end {
        file.seek(SeekFrom::Start(at)).ok()?;
        let mut head = [0; 8];
        file.read_exact(&mut head).ok()?;
        let (mut size, mut header) = (u64::from(u32::from_be_bytes(head[..4].try_into().ok()?)), 8);
        if size == 1 {
            let mut long = [0; 8];
            file.read_exact(&mut long).ok()?;
            (size, header) = (u64::from_be_bytes(long), 16);
        }
        // 0: up to the end of the file.
        let next = if size == 0 { end } else { at.checked_add(size).filter(|_| size >= header)? };
        if head[4..] == *kind {
            return Some(next);
        }
        at = next;
    }
    None
}

/// 16 kHz mono, continuous from the start of the file.
pub struct Sound {
    inner: platform::Sound,
    given: usize,
    duration: f64,
}

impl Sound {
    /// About a second at a time, so that nothing piles up in memory. None at the end.
    pub fn next(&mut self) -> Result<Option<Vec<f32>>> {
        match self.inner.next() {
            Ok(pcm) => {
                self.given += pcm.as_ref().map_or(0, Vec::len);
                Ok(pcm)
            }
            // Many files that play fine have a torn last packet.
            Err(e) if self.seconds() >= self.duration - (self.duration * 0.02).max(2.0) && self.given > 0 => {
                eprintln!("the end of the file is damaged: {e:#}");
                Ok(None)
            }
            Err(e) if self.given > 0 => {
                let s = self.seconds() as u64;
                let time = format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
                Err(e.context(trf!("This file is damaged: it cannot be read past {time}", "Tệp này bị hỏng: không đọc được từ {time} trở đi")))
            }
            Err(e) => Err(e),
        }
    }

    /// Closes the copy, also when the end of the file was damaged. Without this it may not be playable.
    pub fn finish(mut self) -> Result<()> {
        self.inner.finish()
    }

    /// Of sound given out so far.
    pub fn seconds(&self) -> f64 {
        self.given as f64 / 16_000.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        [&(body.len() as u32 + 8).to_be_bytes()[..], kind, body].concat()
    }

    #[test]
    fn the_date_of_a_movie_is_found_wherever_its_index_is() {
        // 2026-12-30 05:00:00 UTC.
        let (unix, since_1904) = (1_798_606_800u64, 1_798_606_800u64 + 2_082_844_800);
        let short = boxed(b"mvhd", &[&[0; 4][..], &(since_1904 as u32).to_be_bytes(), &[0; 92]].concat());
        let long = boxed(b"mvhd", &[&[1, 0, 0, 0][..], &since_1904.to_be_bytes(), &[0; 96]].concat());
        let wide = [&1u32.to_be_bytes()[..], b"mdat", &24u64.to_be_bytes(), &[7; 8]].concat();
        for mvhd in [short, long] {
            let moov = boxed(b"moov", &[boxed(b"udta", &[0; 3]), mvhd].concat());
            for file in [[boxed(b"ftyp", b"isom"), moov.clone()].concat(), [boxed(b"ftyp", b"qt  "), wide.clone(), moov.clone()].concat()] {
                let date = movie_date(&mut Cursor::new(file)).unwrap();
                assert_eq!(date.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs(), unix);
            }
        }
        // No date, no index, and files that are not made of boxes.
        let undated = boxed(b"moov", &boxed(b"mvhd", &[0; 100]));
        for other in [undated, boxed(b"mdat", &[0; 50]), b"RIFF....WAVEfmt ".to_vec(), vec![0; 64], vec![]] {
            assert_eq!(movie_date(&mut Cursor::new(other)), None);
        }
    }

    #[test]
    fn what_is_not_a_file_with_something_in_it_is_refused_in_plain_words() {
        let dir = std::env::temp_dir().join(format!("recap-media-refused-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("empty.mp4"), "").unwrap();
        let error = |path: &Path| Media::open(path).unwrap_err().to_string();
        assert_eq!(error(&dir), "Choose an audio or video file, not a folder.");
        assert_eq!(error(&dir.join("empty.mp4")), "This file is empty.");
        assert_eq!(error(&dir.join("gone.mp4")), "The file was not found.");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_copy_is_whole_and_can_be_stopped() {
        let dir = std::env::temp_dir().join(format!("recap-media-copy-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let bytes: Vec<u8> = (0..3_000_000u32).map(|i| (i * 7 >> 3) as u8).collect();
        fs::write(dir.join("a"), &bytes).unwrap();
        let media = Media { path: dir.join("a"), bytes: bytes.len() as u64, video: true, duration: 1.0, plays: true };
        let mut last = 0.0;
        media.copy_to(&dir.join("b"), &mut |done| { last = done; true }).unwrap();
        assert!(fs::read(dir.join("b")).unwrap() == bytes && last == 1.0);
        media.copy_to(&dir.join("c"), &mut |_| false).unwrap();
        assert_eq!(fs::metadata(dir.join("c")).unwrap().len(), 1 << 20);
        // Nothing is ever written over.
        assert!(media.copy_to(&dir.join("a"), &mut |_| true).is_err());
        assert!(fs::read(dir.join("a")).unwrap() == bytes);
        fs::remove_dir_all(dir).unwrap();
    }
}
