//! Records 10 real seconds: cargo run -p recap-capture --example record -- [folder] [seconds]
//! The terminal needs the Screen Recording and Microphone permissions. Talk and play some sound meanwhile.
use recap_capture::*;
use std::sync::{Arc, Mutex};
use std::{path::PathBuf, time::Duration};

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let dir = args.next().map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join(format!("recap-record-{}", std::process::id())));
    let seconds = args.next().and_then(|s| s.parse().ok()).unwrap_or(10);
    println!("screen: {:?}, mic: {:?}", request_permission(Kind::Screen), request_permission(Kind::Mic));
    for d in displays()? {
        println!("{d:?}");
    }
    let pcm = Arc::new(Mutex::new([Vec::<f32>::new(), Vec::new()]));
    let sink = pcm.clone();
    let options = Options { display_id: None, video_path: dir.join("video.mp4"), shots_dir: dir.join("shots") };
    let recorder = Recorder::start(options, move |event| match event {
        Event::Audio { track, pcm } => sink.lock().unwrap()[(track == Track::System) as usize].extend_from_slice(pcm),
        Event::Interrupted(why) => println!("interrupted: {why}"),
    })?;
    println!("recording {seconds} s to {}", dir.display());
    std::thread::sleep(Duration::from_secs(seconds));
    let duration = recorder.stop()?;
    println!("video: {duration:.2} s, {} KB", std::fs::metadata(dir.join("video.mp4"))?.len() / 1000);
    for (name, samples) in ["mic", "system"].iter().zip(pcm.lock().unwrap().iter()) {
        let peak = samples.iter().fold(0f32, |m, s| m.max(s.abs()));
        println!("{name}: {:.2} s at 16 kHz, peak {peak:.3}", samples.len() as f64 / 16_000.0);
    }
    for shot in std::fs::read_dir(dir.join("shots"))? {
        println!("shot: {}", shot?.path().display());
    }
    Ok(())
}
