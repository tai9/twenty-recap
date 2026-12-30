//! Files made by ffmpeg, read back through macOS.
use crate::media::{Media, Sound};
use std::path::{Path, PathBuf};
use std::process::Command;

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Dir {
        let dir = std::env::temp_dir().join(format!("recap-media-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }
    fn make(&self, name: &str, args: &str) -> PathBuf {
        let path = self.0.join(name);
        let made = Command::new("ffmpeg").args(["-nostdin", "-v", "error", "-y"]).args(args.split(' ')).arg(&path).status().unwrap();
        assert!(made.success(), "{name}");
        path
    }
    fn names(&self, sub: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.0.join(sub)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }
}
impl Drop for Dir {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

fn hear(mut sound: Sound) -> Vec<f32> {
    let mut out = Vec::new();
    while let Some(pcm) = sound.next().unwrap() {
        assert!(pcm.len() < 40_000, "{} samples at once", pcm.len());
        out.extend(pcm);
    }
    out
}

/// Loudness between two times.
fn rms(pcm: &[f32], from: f64, to: f64) -> f32 {
    let part = &pcm[(from * 16e3) as usize..(to * 16e3) as usize];
    (part.iter().map(|s| s * s).sum::<f32>() / part.len() as f32).sqrt()
}

fn probe(path: &Path, stream: &str, entries: &str) -> String {
    let out = Command::new("ffprobe").args(["-v", "error", "-select_streams", stream, "-show_entries", entries, "-of", "csv=p=0"]).arg(path).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// 10 s: a tone from 4 s to 6 s.
const TONE: &str = "-f lavfi -i sine=f=440:r=44100:d=10,volume=2,volume=enable='not(between(t,4,6))':volume=0";
/// 24 s: a new picture every 8 s, light and dark in different places.
const SLIDES: &str = "-f lavfi -i color=white:s=640x360:r=25:d=24,drawbox=0:0:200:ih:black:fill:enable='lt(t,8)',\
drawbox=200:0:200:ih:black:fill:enable='between(t,8,15.99)',drawbox=400:0:200:ih:black:fill:enable='gte(t,16)'";

#[test]
fn an_avi_of_several_parts_is_refused() {
    let dir = Dir::new("avi");
    let path = dir.make("a.avi", &format!("{SLIDES} {TONE} -c:v mjpeg -c:a pcm_s16le"));
    assert!(Media::open(&path).is_ok());
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.extend(b"RIFF\x04\0\0\0AVIX");
    std::fs::write(&path, bytes).unwrap();
    assert!(Media::open(&path).unwrap_err().to_string().contains("only read the beginning"));
}

#[test]
fn every_common_kind_is_heard_at_the_right_time() {
    let dir = Dir::new("kinds");
    for (name, args, plays) in [
        ("a.wav", "-ac 2 -ar 44100", false),
        ("a.mp3", "-ac 2 -ar 48000 -b:a 128k", false),
        ("a.m4a", "-ac 1 -ar 16000 -c:a aac", true),
        ("lossless.m4a", "-ac 2 -c:a alac", false),
        ("a.aac", "-ac 2 -ar 44100", false),
        ("a.flac", "-ac 1 -ar 22050", false),
        ("phone.wav", "-ac 1 -ar 8000 -c:a pcm_mulaw", false),
        ("surround.m4a", "-ac 6 -ar 48000 -c:a aac", true),
    ] {
        let path = dir.make(name, &format!("{TONE} {args}"));
        let media = Media::open(&path).unwrap_or_else(|e| panic!("{name}: {e:#}"));
        assert!(!media.video && media.plays == plays && (media.duration - 10.0).abs() < 0.2, "{name}: {media:?}");
        let copy = dir.0.join(format!("{name}.copy.m4a"));
        let pcm = hear(media.sound(Some(&copy)).unwrap());
        assert!(pcm.len().abs_diff(160_000) < 3_200, "{name}: {} samples", pcm.len());
        assert!(rms(&pcm, 0.0, 3.85) < 0.005 && rms(&pcm, 6.15, 9.8) < 0.005 && rms(&pcm, 4.1, 5.9) > 0.05, "{name}");
        // The copy is heard at the same times.
        let copied = Media::open(&copy).unwrap();
        assert!(copied.plays && !copied.video, "{name}: {copied:?}");
        let again = hear(copied.sound(None).unwrap());
        assert!(rms(&again, 0.0, 3.85) < 0.005 && rms(&again, 4.1, 5.9) > 0.05 && again.len().abs_diff(pcm.len()) < 1_600, "{name}");
    }
}

#[test]
fn a_video_is_taken_as_it_is_when_the_app_can_play_it() {
    let dir = Dir::new("plays");
    let make = |name: &str, args: &str| Media::open(&dir.make(name, &format!("{SLIDES} {TONE} -pix_fmt yuv420p {args}"))).unwrap();
    for (name, args, video, plays) in [
        // WebKit would show it without its sound.
        ("camera.mov", "-c:v libx264 -c:a pcm_s16le", true, false),
        ("a.mp4", "-c:v libx264 -c:a aac", true, true),
        ("a.mov", "-c:v libx264 -c:a aac", true, true),
        ("a.ts", "-c:v libx264 -c:a aac", true, false),
        // macOS does not decode this way of storing HEVC. The sound is still worth having.
        ("a-hev1.mp4", "-c:v libx265 -x265-params log-level=error -tag:v hev1 -c:a aac", false, true),
    ] {
        let media = make(name, args);
        assert_eq!((media.video, media.plays), (video, plays), "{name}");
        assert!(rms(&hear(media.sound(None).unwrap()), 4.1, 5.9) > 0.05, "{name}");
    }
}

#[test]
fn sound_that_starts_late_keeps_its_place() {
    let dir = Dir::new("late");
    let media = Media::open(&dir.make("a.mp4", &format!("{SLIDES} -itsoffset 5 {TONE} -c:v libx264 -c:a aac"))).unwrap();
    let pcm = hear(media.sound(None).unwrap());
    assert!(rms(&pcm, 0.0, 8.85) < 0.005 && rms(&pcm, 9.1, 10.9) > 0.05 && pcm.len().abs_diff(240_000) < 3_200, "{}", pcm.len());
}

#[test]
fn screenshots_are_taken_when_the_slide_changes() {
    let dir = Dir::new("slides");
    let upright = dir.make("a.mp4", &format!("{SLIDES} {TONE} -pix_fmt yuv420p -c:v libx264 -c:a aac"));
    // As a phone held upright saves it.
    let turned = dir.0.join("turned.mov");
    assert!(Command::new("ffmpeg").args(["-v", "error", "-display_rotation", "90", "-i"]).arg(&upright).args(["-c", "copy"]).arg(&turned).status().unwrap().success());
    for (path, size) in [(&upright, "640,360"), (&turned, "360,640")] {
        let shots = dir.0.join(format!("shots-{size}"));
        std::fs::create_dir(&shots).unwrap();
        let mut done = Vec::new();
        Media::open(path).unwrap().screenshots(&shots, &mut |part| { done.push(part); true }).unwrap();
        // A new slide counts once it has stayed for 2 s.
        assert_eq!(dir.names(&format!("shots-{size}")), ["00-00-00.jpg", "00-00-10.jpg", "00-00-18.jpg"]);
        assert_eq!(probe(&shots.join("00-00-10.jpg"), "v", "stream=width,height"), size);
        assert!(done.is_sorted() && done.len() == 12 && *done.last().unwrap() > 0.9, "{done:?}");
    }
    std::fs::create_dir(dir.0.join("stopped")).unwrap();
    Media::open(&upright).unwrap().screenshots(&dir.0.join("stopped"), &mut |part| part < 0.2).unwrap();
    assert_eq!(dir.names("stopped").len(), 1);
}

#[test]
fn a_video_the_app_cannot_play_is_converted() {
    let dir = Dir::new("convert");
    let media = Media::open(&dir.make("a.avi", &format!("{} {TONE} -c:v mjpeg -c:a pcm_s16le", SLIDES.replace("640x360", "2560x1440")))).unwrap();
    assert!(media.video && !media.plays);
    let to = dir.0.join("video.mp4");
    let mut done = 0.0;
    media.convert(&to, &mut |part| { done = part; true }).unwrap();
    assert!(done > 0.95, "{done}");
    assert_eq!(probe(&to, "v", "stream=codec_name,width,height"), "hevc,1920,1080");
    let made = Media::open(&to).unwrap();
    assert!(made.plays && (made.duration - 24.0).abs() < 0.1, "{made:?}");
    let pcm = hear(made.sound(None).unwrap());
    assert!(rms(&pcm, 0.0, 3.85) < 0.005 && rms(&pcm, 4.1, 5.9) > 0.05 && rms(&pcm, 6.15, 9.8) < 0.005);
    assert!(std::fs::metadata(&to).unwrap().len() < media.converted_bytes());
    // Stopped halfway: nothing is left.
    let stopped = dir.0.join("stopped.mp4");
    media.convert(&stopped, &mut |part| part < 0.5).unwrap();
    assert!(!stopped.exists());
}

#[test]
fn a_file_without_sound_or_that_is_damaged_is_explained() {
    let dir = Dir::new("bad");
    let error = |path: &Path| Media::open(path).unwrap_err().to_string();
    assert!(error(&dir.make("silent.mp4", &format!("{SLIDES} -c:v libx264 -pix_fmt yuv420p"))).starts_with("This file has no sound"));
    for (name, text) in [("notes.mp3", "not music"), ("notes.txt", "x"), ("notes.mp4", "ftyp")] {
        std::fs::write(dir.0.join(name), text.repeat(1000)).unwrap();
        assert!(error(&dir.0.join(name)).starts_with("This file cannot be opened"), "{name}: {}", error(&dir.0.join(name)));
    }
    // The index is at the end, so a download that was cut off has none.
    let half = |from: PathBuf, name: &str| {
        let bytes = std::fs::read(&from).unwrap();
        std::fs::write(dir.0.join(name), &bytes[..bytes.len() / 2]).unwrap();
        dir.0.join(name)
    };
    let noise = "-f lavfi -i anoisesrc=d=60:a=0.1:r=48000";
    let cut = half(dir.make("a.m4a", &format!("{noise} -c:a aac")), "cut.m4a");
    assert!(error(&cut).starts_with("This file cannot be opened"));
    // The index is at the start: it opens, but the second half is missing.
    let cut = half(dir.make("b.m4a", &format!("{noise} -c:a aac -movflags +faststart")), "cut-late.m4a");
    match Media::open(&cut) {
        Err(e) => println!("refused: {e:#}"),
        Ok(media) => {
            let mut sound = media.sound(None).unwrap();
            let end = loop { match sound.next() { Ok(Some(_)) => {} end => break end } };
            println!("{media:?} heard {} s, then {end:?}", sound.seconds());
            assert!(end.unwrap_err().to_string().contains("cannot be read past 00:00:"));
        }
    }
}

#[test]
fn a_copy_of_a_locked_file_can_be_deleted_and_the_original_is_untouched() {
    let dir = Dir::new("clone");
    let path = dir.make("a.m4a", &format!("{TONE} -c:a aac"));
    let before = (std::fs::read(&path).unwrap(), std::fs::metadata(&path).unwrap().modified().unwrap());
    let run = |command: &str, arg: &str| assert!(Command::new(command).arg(arg).arg(&path).status().unwrap().success());
    run("chmod", "444");
    run("chflags", "uchg");
    let copy = dir.0.join("audio.m4a");
    let cloned = Media::open(&path).unwrap().clone_to(&copy);
    if cloned {
        std::fs::write(&copy, "changed").unwrap();
        std::fs::remove_file(&copy).unwrap();
    } else {
        eprintln!("this disk cannot clone files");
    }
    assert!(before == (std::fs::read(&path).unwrap(), std::fs::metadata(&path).unwrap().modified().unwrap()));
    run("chflags", "nouchg");
}
#[test]
fn a_webm_or_mkv_is_named_whatever_it_is_called() {
    let dir = Dir::new("ebml");
    let error = |path: &Path| Media::open(path).unwrap_err().to_string();
    let webm = dir.make("a.webm", &format!("{SLIDES} {TONE} -c:v libvpx -c:a libopus -shortest"));
    let renamed = dir.0.join("renamed.mp4");
    std::fs::copy(&webm, &renamed).unwrap();
    for path in [webm, renamed, dir.make("b.mkv", &format!("{TONE} -c:a aac"))] {
        let error = error(&path);
        assert!(error.contains("WebM and MKV") && error.contains("Convert it to MP4"), "{error}");
    }
}
#[test]
fn silence_noted_as_one_long_packet_keeps_its_length() {
    let dir = Dir::new("gaps");
    // The tone from 4 s to 6 s, without the packets in some of the silence around it.
    let make = |name: &str, drop: &str| dir.make(name, &format!("{SLIDES} {TONE} -pix_fmt yuv420p -c:v libx264 -c:a aac -bsf:a noise=drop='{}'", drop.replace(',', "\\,")));
    for (name, drop) in [
        ("one.mp4", "between(pts*tb,1,3)"),
        ("one.mov", "between(pts*tb,1,3)"),
        ("many.mp4", "lt(mod(pts*tb,1),0.4)*gt(pts*tb,0.5)*(lt(pts*tb,3.5)+gt(pts*tb,6.5))"),
        ("after.mp4", "between(pts*tb,7,9)"),
    ] {
        let copy = dir.0.join(format!("{name}.m4a"));
        let mut sound = Media::open(&make(name, drop)).unwrap().sound(Some(&copy)).unwrap();
        let mut pcm = Vec::new();
        while let Some(piece) = sound.next().unwrap() { pcm.extend(piece) }
        sound.finish().unwrap();
        assert!(pcm.len().abs_diff(160_000) < 3_200, "{name}: {}", pcm.len());
        assert!(rms(&pcm, 0.0, 3.85) < 0.005 && rms(&pcm, 4.1, 5.9) > 0.05 && rms(&pcm, 6.15, 9.8) < 0.005, "{name}");
        assert!(rms(&hear(Media::open(&copy).unwrap().sound(None).unwrap()), 4.1, 5.9) > 0.05, "{name}");
    }
}

#[test]
fn a_long_silence_comes_in_pieces() {
    let dir = Dir::new("long-gap");
    let path = dir.make("a.m4a", "-f lavfi -i sine=f=440:r=48000:d=400 -c:a aac -bsf:a noise=drop='between(pts*tb\\,5\\,395)'");
    // Checks the size of each.
    let pcm = hear(Media::open(&path).unwrap().sound(None).unwrap());
    assert!(pcm.len().abs_diff(6_400_000) < 3_200 && rms(&pcm, 6.0, 394.0) < 0.005 && rms(&pcm, 395.5, 399.5) > 0.05, "{}", pcm.len());
}

#[test]
fn the_copy_of_a_file_with_a_torn_end_can_be_played() {
    let dir = Dir::new("torn");
    let path = dir.make("a.mov", "-f lavfi -i anoisesrc=d=600:a=0.1:r=48000 -c:a pcm_s16le -movflags +faststart");
    let bytes = std::fs::read(&path).unwrap();
    std::fs::write(&path, &bytes[..bytes.len() - 100]).unwrap();
    let copy = dir.0.join("copy.m4a");
    let mut sound = Media::open(&path).unwrap().sound(Some(&copy)).unwrap();
    while sound.next().unwrap().is_some() {}
    let heard = sound.seconds();
    sound.finish().unwrap();
    let copied = Media::open(&copy).unwrap();
    assert!((588.0..599.99).contains(&heard) && copied.plays && (copied.duration - heard).abs() < 0.5, "{heard} {copied:?}");
}
