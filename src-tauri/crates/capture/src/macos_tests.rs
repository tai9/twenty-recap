//! Feeds synthetic frames and sound to the Swift session, then checks the files with ffprobe and ffmpeg.
use super::*;
use std::process::Command;
use std::path::PathBuf;
use std::sync::Mutex;

unsafe extern "C" {
    fn recap_session_new(video: *const c_char, shots: *const c_char, width: usize, height: usize, mic: bool, context: *mut c_void, callback: Callback, error: *mut *mut c_char) -> *mut c_void;
    fn recap_session_frame(handle: *mut c_void, time: f64, luma: *const u8, width: usize, height: usize);
    fn recap_session_audio(handle: *mut c_void, mic: bool, time: f64, rate: f64, channels: u32, pcm: *const i16, frames: usize);
    fn recap_session_tick(handle: *mut c_void, time: f64);
    fn recap_session_interrupt(handle: *mut c_void, time: f64, message: *const c_char);
    fn recap_session_finish(handle: *mut c_void, time: f64, error: *mut *mut c_char) -> f64;
}

const W: usize = 1920;
const H: usize = 1240;

#[derive(Default)]
struct Got { mic: Vec<f32>, system: Vec<f32>, interrupted: Vec<String> }

struct Rig { handle: *mut c_void, got: &'static Mutex<Got>, dir: PathBuf }

impl Rig {
    fn new(name: &str, mic: bool) -> Rig {
        let dir = std::env::temp_dir().join(format!("recap-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let got: &'static Mutex<Got> = Box::leak(Box::default());
        let callback: OnEvent = Box::new(|event| {
            let mut got = got.lock().unwrap();
            match event {
                Event::Audio { track: Track::Mic, pcm } => got.mic.extend_from_slice(pcm),
                Event::Audio { track: Track::System, pcm } => got.system.extend_from_slice(pcm),
                Event::Interrupted(why) => got.interrupted.push(why),
            }
        });
        let (video, shots) = (c_path(&dir.join("video.mp4")).unwrap(), c_path(&dir.join("shots")).unwrap());
        let context = Box::into_raw(Box::new(callback));
        let mut error = null_mut();
        let handle = unsafe { recap_session_new(video.as_ptr(), shots.as_ptr(), W, H, mic, context.cast(), on_event, &mut error) };
        assert!(!handle.is_null(), "{:?}", take(error));
        Rig { handle, got, dir }
    }
    fn video(&self) -> PathBuf { self.dir.join("video.mp4") }
    fn frame(&self, t: f64, luma: &[u8]) { unsafe { recap_session_frame(self.handle, t, luma.as_ptr(), W, H) } }
    fn tick(&self, t: f64) { unsafe { recap_session_tick(self.handle, t) } }
    /// 20 ms of a sine wave starting at `t`, plus `late` seconds of error on the timestamp.
    fn tone(&self, mic: bool, t: f64, hz: f64, rate: f64, channels: u32, late: f64) {
        let frames = (rate * 0.02) as usize;
        let first = (t * rate).round();
        let pcm: Vec<i16> = (0..frames)
            .flat_map(|i| {
                let s = ((first + i as f64) / rate * hz * std::f64::consts::TAU).sin() * 8000.0;
                vec![s as i16; channels as usize]
            })
            .collect();
        unsafe { recap_session_audio(self.handle, mic, t + late, rate, channels, pcm.as_ptr(), frames) }
    }
    fn finish(&self, t: f64) -> Result<f64> {
        let mut error = null_mut();
        let seconds = unsafe { recap_session_finish(self.handle, t, &mut error) };
        if seconds < 0.0 { Err(failure(error)) } else { Ok(seconds) }
    }
    fn shots(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.dir.join("shots")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }
}
impl Drop for Rig {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); }
}

/// A light page with rows of "text"; `seed` changes the text.
fn slide(seed: usize) -> Vec<u8> {
    let mut page = vec![225u8; W * H];
    for y in 0..H {
        for x in 0..W {
            let (row, col) = (y / 24, x / 8);
            if y % 24 < 14 && x > 100 && x < 1500 && (row * 31 + col * 17 + seed * 7919) % (3 + (row + seed) % 4) == 0 {
                page[y * W + x] = 40;
            }
        }
    }
    page
}

fn probe(video: &Path, entries: &str, stream: &str) -> String {
    let out = Command::new("ffprobe").args(["-v", "error", "-select_streams", stream, "-show_entries", entries, "-of", "csv=p=0"]).arg(video).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn decode(video: &Path) -> Vec<f32> {
    let out = Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(video).args(["-vn", "-ac", "1", "-ar", "16000", "-f", "f32le", "-"]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    out.stdout.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect()
}

/// Strength of one frequency (Goertzel) between two times, 1.0 = full-scale sine.
fn level(pcm: &[f32], from: f64, to: f64, hz: f64) -> f64 {
    let part = &pcm[(from * 16000.0) as usize..(to * 16000.0) as usize];
    let (mut re, mut im) = (0.0, 0.0);
    for (i, s) in part.iter().enumerate() {
        let a = i as f64 / 16000.0 * hz * std::f64::consts::TAU;
        re += *s as f64 * a.cos();
        im += *s as f64 * a.sin();
    }
    (re * re + im * im).sqrt() * 2.0 / part.len() as f64
}

#[test]
fn a_meeting_with_gaps_keeps_both_sources_in_time() {
    let rig = Rig::new("meeting", true);
    let (a, b) = (slide(1), slide(2));
    // 30 s. Frames only at 0.3 s and 14 s. System 440 Hz except 5..10 s. Mic (44.1 kHz stereo) 1 kHz from 3 s to 20 s.
    for step in 0..1500 {
        let t = step as f64 * 0.02;
        if step == 15 { rig.frame(t, &a) }
        if step == 700 { rig.frame(t, &b) }
        let jitter = if step % 2 == 0 { 0.003 } else { -0.003 };
        if !(5.0..10.0).contains(&t) { rig.tone(false, t, 440.0, 48000.0, 2, jitter) }
        if (3.0..20.0).contains(&t) { rig.tone(true, t, 1000.0, 44100.0, 2, jitter) }
        if step % 5 == 0 { rig.tick(t + 0.02) }
    }
    assert_eq!(rig.finish(30.0).unwrap(), 30.0);

    let video = rig.video();
    assert_eq!(probe(&video, "stream=codec_name,codec_tag_string,width,height", "v"), "hevc,hvc1,1920,1240");
    assert_eq!(probe(&video, "stream=codec_name,sample_rate,channels", "a"), "aac,48000,1");
    for stream in ["v", "a"] {
        let seconds: f64 = probe(&video, "stream=duration", stream).parse().unwrap();
        assert!((seconds - 30.0).abs() < 0.05, "{stream}: {seconds}");
    }
    let got = rig.got.lock().unwrap();
    let mixed = decode(&video);
    for (name, pcm) in [("mic", &got.mic), ("system", &got.system), ("mixed", &mixed)] {
        assert!(pcm.len().abs_diff(480_000) < 400, "{name}: {} samples", pcm.len());
    }
    // Each source is heard at its own time, and nothing during its gaps.
    let loud = 0.2..0.3;
    assert!(loud.contains(&level(&got.system, 1.0, 4.9, 440.0)) && loud.contains(&level(&got.system, 10.1, 29.0, 440.0)));
    assert!(loud.contains(&level(&got.mic, 3.1, 19.9, 1000.0)));
    assert!(level(&got.mic, 0.0, 2.95, 1000.0) < 0.001 && level(&got.mic, 20.05, 29.9, 1000.0) < 0.001);
    assert!(got.system[(5.05 * 16000.0) as usize..(9.95 * 16000.0) as usize].iter().all(|s| s.abs() < 1e-4));
    assert!(loud.contains(&level(&mixed, 11.0, 19.0, 440.0)) && loud.contains(&level(&mixed, 11.0, 19.0, 1000.0)));
    assert!(level(&mixed, 5.1, 9.9, 440.0) < 0.01 && loud.contains(&level(&mixed, 5.1, 9.9, 1000.0)));
    let onset = got.mic.iter().position(|s| s.abs() > 0.05).unwrap() as f64 / 16000.0;
    assert!((onset - 3.0).abs() < 0.02, "mic starts at {onset}");

    let shots = rig.shots();
    assert_eq!(shots.len(), 2, "{shots:?}");
    assert_eq!(shots[0], "00-00-00.jpg");
    assert!(("00-00-14.jpg"..="00-00-19.jpg").contains(&shots[1].as_str()), "{shots:?}");
    assert_eq!(probe(&rig.dir.join("shots").join(&shots[1]), "stream=codec_name,width,height", "v"), "mjpeg,1600,1033");
}

#[test]
fn without_mic_or_any_input_the_file_is_still_complete() {
    let rig = Rig::new("silent", false);
    for step in 0..80 { rig.tick(step as f64 * 0.1) }
    assert_eq!(rig.finish(8.0).unwrap(), 8.0);
    let got = rig.got.lock().unwrap();
    assert!(got.mic.is_empty());
    assert_eq!(got.system.len(), 128_000);
    for stream in ["v", "a"] {
        let seconds: f64 = probe(&rig.video(), "stream=duration", stream).parse().unwrap();
        assert!((seconds - 8.0).abs() < 0.05, "{stream}: {seconds}");
    }
}

#[test]
fn an_interrupted_recording_ends_there_and_closes() {
    let rig = Rig::new("interrupted", true);
    rig.frame(0.0, &slide(1));
    for step in 0..60 { rig.tick(step as f64 * 0.1) }
    unsafe { recap_session_interrupt(rig.handle, 6.0, c"mất màn hình".as_ptr()) };
    for step in 60..600 { rig.tick(step as f64 * 0.1) }
    assert_eq!(rig.finish(60.0).unwrap(), 6.0);
    assert_eq!(rig.got.lock().unwrap().interrupted, ["mất màn hình"]);
    let seconds: f64 = probe(&rig.video(), "format=duration", "v").parse().unwrap();
    assert!((seconds - 6.0).abs() < 0.05, "{seconds}");
}

/// What a crash leaves on disk is the file as it is before `finish`.
#[test]
fn an_unfinished_file_is_playable() {
    let rig = Rig::new("crash", true);
    let page = slide(1);
    for step in 0..1500 {
        let t = step as f64 * 0.02;
        if step % 50 == 0 { rig.frame(t, &page) }
        rig.tone(false, t, 440.0, 48000.0, 2, 0.0);
        if step % 5 == 0 { rig.tick(t + 0.02) }
    }
    std::thread::sleep(std::time::Duration::from_millis(500));
    let copy = rig.dir.join("crashed.mp4");
    std::fs::copy(rig.video(), &copy).unwrap();
    let frames = Command::new("ffprobe").args(["-v", "error", "-select_streams", "v", "-count_frames", "-show_entries", "stream=nb_read_frames", "-of", "csv=p=0"]).arg(&copy).output().unwrap();
    assert!(String::from_utf8_lossy(&frames.stdout).trim().parse::<u32>().unwrap() > 20);
    let pcm = decode(&copy);
    assert!(pcm.len() > 20 * 16000, "only {} s", pcm.len() / 16000);
    assert!(level(&pcm, 2.0, 19.0, 440.0) > 0.2);
    rig.finish(30.0).unwrap();
}

#[test]
fn displays_are_listed_without_any_permission() {
    let list = displays().unwrap();
    println!("{list:?} screen {:?} mic {:?}", permission(Kind::Screen), permission(Kind::Mic));
    assert_eq!(list.iter().filter(|d| d.is_main).count(), 1);
    assert!(list.iter().all(|d| d.width > 0 && d.height > 0 && !d.name.is_empty()));
}

/// Worst case for the size: noise that never repeats, in every frame. cargo test -p recap-capture -- --ignored
#[test]
#[ignore = "slow"]
fn constant_motion_stays_under_450_mb_an_hour() {
    let rig = Rig::new("size", true);
    let mut seed = 1u32;
    let mut page = vec![0u8; W * H];
    for step in 0..1200 {
        let t = step as f64 * 0.1;
        for block in 0..(W / 8) * (H / 8) {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let (x, y) = (block % (W / 8) * 8, block / (W / 8) * 8);
            for row in y..y + 8 { page[row * W + x..][..8].fill(16 + (seed >> 24) as u8 / 2) }
        }
        rig.frame(t, &page);
        for i in 0..5 { rig.tone(false, t + i as f64 * 0.02, 440.0, 48000.0, 2, 0.0) }
        rig.tick(t + 0.1);
    }
    rig.finish(120.0).unwrap();
    let hour = std::fs::metadata(rig.video()).unwrap().len() as f64 * 30.0 / 1e6;
    println!("{hour:.0} MB an hour, {} frames", probe(&rig.video(), "stream=nb_frames", "v"));
    assert!(hour < 450.0, "{hour:.0} MB an hour");
}

/// The only test that changes the language Swift speaks.
#[test]
fn swift_messages_follow_the_language() {
    let dir = std::env::temp_dir().join(format!("recap-language-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("video.mp4"), "").unwrap();
    let path = |name: &str| c_path(&dir.join(name)).unwrap();
    let (video, shots) = (path("video.mp4"), path("shots"));
    // A video that is already there is refused before anything else happens.
    let refused = |vietnamese| {
        unsafe { recap_set_vietnamese(vietnamese) };
        let mut error = null_mut();
        let handle = unsafe { recap_session_new(video.as_ptr(), shots.as_ptr(), 64, 64, false, null_mut(), on_event, &mut error) };
        assert!(handle.is_null());
        take(error).unwrap()
    };
    let (vi, en) = (refused(true), refused(false));
    std::fs::remove_dir_all(dir).unwrap();
    assert!(en.starts_with("There is already a video"), "{en}");
    assert!(vi.starts_with("Đã có sẵn một video"), "{vi}");
}

/// Asks for a screen that does not exist, which fails before macOS is asked for any permission.
#[test]
fn a_recording_that_cannot_start_is_an_error_and_not_a_crash() {
    let dir = std::env::temp_dir().join(format!("recap-no-start-{}", std::process::id()));
    let options = Options { display_id: Some(u32::MAX - 1), video_path: dir.join("video.mp4"), shots_dir: dir.join("shots") };
    assert!(Recorder::start(options, Box::new(|_| {})).is_err());
    assert!(!dir.join("video.mp4").exists());
}
