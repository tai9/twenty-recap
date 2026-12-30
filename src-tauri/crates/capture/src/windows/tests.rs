//! Needs a real Windows: cargo test -p recap-capture
use super::*;
use crate::shared::picture::Picture;
use crate::{Event, Track};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantToInt64;
use windows::core::GUID;

const SIZE: (usize, usize) = (1920, 1080);

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Dir {
        let dir = std::env::temp_dir().join(format!("recap-win-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }
}
impl Drop for Dir { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

struct Contents { duration: f64, frames: usize, last_frame: f64, sound: Vec<f32> }

fn read(path: &Path) -> Contents {
    let _foundation = movie::Foundation::new().unwrap();
    unsafe {
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path), None).unwrap();
        let duration = reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION).unwrap();
        let duration = PropVariantToInt64(&duration).unwrap() as f64 / 1e7;
        let decode = |stream: u32, major: &GUID, kind: &GUID| {
            let t = MFCreateMediaType().unwrap();
            t.SetGUID(&MF_MT_MAJOR_TYPE, major).unwrap();
            t.SetGUID(&MF_MT_SUBTYPE, kind).unwrap();
            reader.SetCurrentMediaType(stream, None, &t).unwrap();
            let mut samples = Vec::new();
            loop {
                let (mut flags, mut time, mut sample) = (0, 0, None);
                reader.ReadSample(stream, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample)).unwrap();
                if let Some(sample) = sample { samples.push((time as f64 / 1e7, sample)) }
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 { return samples }
            }
        };
        let video = decode(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, &MFMediaType_Video, &MFVideoFormat_NV12);
        let (frames, last_frame) = (video.len(), video.last().unwrap().0);
        drop(video);
        let mut sound = Vec::new();
        for (_, sample) in decode(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32, &MFMediaType_Audio, &MFAudioFormat_PCM) {
            let buffer = sample.ConvertToContiguousBuffer().unwrap();
            let (mut data, mut length) = (std::ptr::null_mut(), 0);
            buffer.Lock(&mut data, None, Some(&mut length)).unwrap();
            sound.extend(std::slice::from_raw_parts(data, length as usize).as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b) as f32 / 32768.0));
            buffer.Unlock().unwrap();
        }
        Contents { duration, frames, last_frame, sound }
    }
}

/// Every pixel block changes with `seed`.
fn picture(seed: u32) -> Picture {
    let mut picture = Picture::black(SIZE.0, SIZE.1);
    for (i, v) in picture.data[..SIZE.0 * SIZE.1].iter_mut().enumerate() {
        let block = (i / SIZE.0 / 16 * 120 + i % SIZE.0 / 16) as u32;
        *v = 16 + (block.wrapping_mul(2_654_435_761).wrapping_add(seed.wrapping_mul(40_503 << 12)) >> 24) as u8 / 2;
    }
    picture
}

fn tone(t: f64, hz: f64) -> Vec<f32> {
    (0..4800).map(|i| ((t + i as f64 / 48e3) * hz * std::f64::consts::TAU).sin() as f32 * 0.25).collect()
}

fn session(dir: &Dir) -> (Sender<Message>, Latest, JoinHandle<()>) {
    let (inbox, messages) = channel();
    let latest = Latest::default();
    let (path, slot) = (dir.0.clone(), latest.clone());
    let thread = std::thread::spawn(move || {
        let _com = Com::new().unwrap();
        let log = Arc::new(Log::open(&path.join("capture.log")));
        let movie = movie::Mp4::create(&path.join("video.mp4"), SIZE, log.clone()).unwrap();
        session::run(movie, SIZE, slot, path, Box::new(|_| {}), Arc::new(move |text| log.line(text)), messages);
    });
    (inbox, latest, thread)
}

fn kinds(path: &Path) -> String {
    let bytes = std::fs::read(path).unwrap();
    let (mut at, mut out) = (0, String::new());
    while at + 8 <= bytes.len() {
        out += &format!("{} ", String::from_utf8_lossy(&bytes[at + 4..at + 8]));
        let size = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        at += if size == 1 { u64::from_be_bytes(bytes[at + 8..at + 16].try_into().unwrap()) as usize } else { size.max(8) };
    }
    out
}

#[test]
fn a_synthetic_meeting_reads_back_whole() {
    let _com = Com::new().unwrap();
    let dir = Dir::new("meeting");
    let (inbox, latest, thread) = session(&dir);
    for step in 0..200 {
        let t = step as f64 * 0.1;
        if step % 30 == 0 { *latest.lock().unwrap() = Some(Arc::new(picture(step))) }
        if t < 10.0 { inbox.send(Message::Audio { track: Track::System, source: 0, time: t, samples: tone(t, 440.0) }).unwrap() }
        inbox.send(Message::Audio { track: Track::Mic, source: 0, time: t, samples: tone(t, 1000.0) }).unwrap();
        inbox.send(Message::Tick(t + 0.1)).unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    let (reply, closed) = channel();
    inbox.send(Message::Finish(20.05, reply)).unwrap();
    assert_eq!(closed.recv().unwrap().unwrap(), 20.05);
    thread.join().unwrap();

    let path = dir.0.join("video.mp4");
    println!("{}\n{}", kinds(&path), std::fs::read_to_string(dir.0.join("capture.log")).unwrap());
    let got = read(&path);
    println!("{} s, {} frames, last at {}, {} samples, {} KB", got.duration, got.frames, got.last_frame, got.sound.len(), std::fs::metadata(&path).unwrap().len() / 1000);
    assert!((got.duration - 20.05).abs() < 0.15);
    assert_eq!(got.frames, 201);
    assert!((got.last_frame - 20.0).abs() < 0.05);
    assert!(got.sound.len().abs_diff(962_400) < 4_800);
    let peak = |from: usize, to: usize| got.sound[from * 48_000..to * 48_000].iter().fold(0f32, |m, s| m.max(s.abs()));
    assert!(peak(1, 9) > 0.4 && (0.2..0.3).contains(&peak(11, 19)));
    // The index was written, so the browser can seek.
    assert!(!kinds(&path).contains("moof") && kinds(&path).trim_end().ends_with("moov"));
}

/// A recording given back to the app as a file.
#[test]
fn a_file_is_heard_seen_and_converted() {
    use crate::media::Media;
    let _com = Com::new().unwrap();
    let dir = Dir::new("file");
    let (inbox, latest, thread) = session(&dir);
    for step in 0..300 {
        let t = step as f64 * 0.1;
        if step % 100 == 0 { *latest.lock().unwrap() = Some(Arc::new(picture(step))) }
        if t >= 10.0 { inbox.send(Message::Audio { track: Track::System, source: 0, time: t, samples: tone(t, 440.0) }).unwrap() }
        inbox.send(Message::Tick(t + 0.1)).unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    let (reply, closed) = channel();
    inbox.send(Message::Finish(30.0, reply)).unwrap();
    closed.recv().unwrap().unwrap();
    thread.join().unwrap();

    let file = Media::open(&dir.0.join("video.mp4")).unwrap();
    println!("{file:?}");
    assert!(file.video && file.plays && (file.duration - 30.0).abs() < 0.2);
    let converted = dir.0.join("converted.mp4");
    file.convert(&converted, &mut |_| true).unwrap();
    for path in [dir.0.join("video.mp4"), converted] {
        let file = Media::open(&path).unwrap();
        let (copy, shots) = (path.with_extension("m4a"), path.with_extension("shots"));
        std::fs::create_dir(&shots).unwrap();
        file.screenshots(&shots, &mut |_| true).unwrap();
        let shots = std::fs::read_dir(shots).unwrap().count();
        assert!((3..=4).contains(&shots), "{shots} screenshots");
        let (mut sound, mut heard) = (file.sound(Some(&copy)).unwrap(), Vec::new());
        while let Some(pcm) = sound.next().unwrap() { heard.extend(pcm) }
        drop(sound);
        assert!(heard.len().abs_diff(480_000) < 8_000, "{} samples", heard.len());
        let peak = |from: usize, to: usize| heard[from * 16_000..to * 16_000].iter().fold(0f32, |m, s| m.max(s.abs()));
        assert!(peak(1, 9) < 0.01 && (0.2..0.3).contains(&peak(11, 29)));
        let copy = Media::open(&copy).unwrap();
        assert!(!copy.video && copy.plays && (copy.duration - file.duration).abs() < 0.2, "{copy:?}");
    }
}

/// What a crash leaves on disk is the file as it is before the end.
#[test]
fn an_unfinished_file_is_readable() {
    let _com = Com::new().unwrap();
    let dir = Dir::new("crash");
    let (inbox, latest, thread) = session(&dir);
    *latest.lock().unwrap() = Some(Arc::new(picture(1)));
    for step in 0..300 {
        let t = step as f64 * 0.1;
        inbox.send(Message::Audio { track: Track::System, source: 0, time: t, samples: tone(t, 440.0) }).unwrap();
        inbox.send(Message::Tick(t + 0.1)).unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_secs(1));
    let copy = dir.0.join("crashed.mp4");
    std::fs::copy(dir.0.join("video.mp4"), &copy).unwrap();
    let (reply, closed) = channel();
    inbox.send(Message::Finish(30.0, reply)).unwrap();
    closed.recv().unwrap().unwrap();
    thread.join().unwrap();
    println!("{}", kinds(&copy));
    let got = read(&copy);
    assert!(got.frames > 150 && got.sound.len() > 15 * 48_000, "{} frames, {} samples", got.frames, got.sound.len());
}

/// Noise that never repeats. The size of an hour must stay near 450 MB.
#[test]
#[ignore = "slow"]
fn constant_motion_stays_small() {
    let _com = Com::new().unwrap();
    let dir = Dir::new("size");
    let (inbox, latest, thread) = session(&dir);
    for step in 0..1200 {
        *latest.lock().unwrap() = Some(Arc::new(picture(step)));
        inbox.send(Message::Tick(step as f64 * 0.1 + 0.1)).unwrap();
        std::thread::sleep(Duration::from_millis(30));
    }
    let (reply, closed) = channel();
    inbox.send(Message::Finish(120.0, reply)).unwrap();
    closed.recv().unwrap().unwrap();
    thread.join().unwrap();
    let hour = std::fs::metadata(dir.0.join("video.mp4")).unwrap().len() as f64 * 30.0 / 1e6;
    println!("{hour:.0} MB an hour");
    assert!(hour < 470.0);
}

/// Records the real screen and sound for 5 s. A remote session without a screen cannot run it.
#[test]
#[ignore = "needs a desktop"]
fn five_real_seconds() {
    let dir = Dir::new("real");
    let system = Arc::new(Mutex::new(0));
    let count = system.clone();
    let options = Options { display_id: None, video_path: dir.0.join("video.mp4"), shots_dir: dir.0.join("shots") };
    let recorder = Recorder::start(options, Box::new(move |event| {
        if let Event::Audio { track: Track::System, pcm } = event { *count.lock().unwrap() += pcm.len() }
    })).unwrap();
    std::thread::sleep(Duration::from_secs(5));
    let seconds = recorder.stop().unwrap();
    println!("{}", std::fs::read_to_string(dir.0.join("capture.log")).unwrap());
    assert!((5.0..5.5).contains(&seconds));
    assert!((*system.lock().unwrap() as f64 / 16e3 - seconds).abs() < 0.1);
    let _com = Com::new().unwrap();
    assert!((read(&dir.0.join("video.mp4")).duration - seconds).abs() < 0.15);
    assert!(std::fs::read_dir(dir.0.join("shots")).unwrap().count() >= 1);
}
