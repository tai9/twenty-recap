//! End to end: two synthetic Vietnamese tracks pushed in small chunks, as the capture does.
use recap_core::asr::Transcriber;
#[cfg(unix)]
use recap_core::model::{Segment, Speaker};
use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::process::Command;
#[cfg(unix)]
use std::sync::{Arc, Mutex};
#[cfg(unix)]
use std::time::Instant;

#[cfg(unix)]
const RATE: usize = 16_000;

#[cfg(unix)]
fn speak(dir: &Path, name: &str, text: &str) -> Vec<f32> {
    let (aiff, raw) = (dir.join(format!("{name}.aiff")), dir.join(format!("{name}.f32")));
    let ok = |c: &mut Command| assert!(c.status().unwrap().success(), "{c:?}");
    ok(Command::new("say").args(["-v", "Linh", "-o"]).arg(&aiff).arg(text));
    ok(Command::new("ffmpeg").args(["-v", "error", "-y", "-i"]).arg(&aiff).args(["-f", "f32le", "-ar", "16000", "-ac", "1"]).arg(&raw));
    std::fs::read(raw).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect()
}

#[cfg(unix)]
#[test]
fn transcribes_two_tracks_live() {
    let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/models");
    if !models.join("vi.tzf").exists() || !models.join("silero_vad.onnx").exists() {
        eprintln!("skipped: no model in {}", models.display());
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("asr-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let others = speak(&dir, "others", "Chiều nay chúng ta sẽ kiểm tra phần thanh toán trước khi phát hành.");
    let me = speak(&dir, "me", "Vâng, tôi sẽ gửi báo cáo cho khách hàng vào sáng thứ sáu.");
    std::fs::remove_dir_all(&dir).unwrap();

    // Others speak from 1 s; I answer 2 s after they are done. Both tracks have the same length.
    let me_at = RATE + others.len() + 2 * RATE;
    // 5 s of trailing silence: a sentence is closed after at most 3 s of it, plus 1 s of lookahead.
    let total = me_at + me.len() + 5 * RATE;
    let track = |speech: &[f32], at: usize| {
        let mut t = vec![0.0f32; total];
        t[at..at + speech.len()].copy_from_slice(speech);
        t
    };
    let (mic, system) = (track(&me, me_at), track(&others, RATE));

    let got = Arc::new(Mutex::new(Vec::<Segment>::new()));
    let sink = got.clone();
    let load = Instant::now();
    let t = Transcriber::start(&models, "thanh toán, khách hàng", move |s| sink.lock().unwrap().push(s)).unwrap();
    let load = load.elapsed();
    let run = Instant::now();
    for (a, b) in mic.chunks(1600).zip(system.chunks(1600)) {
        t.push(Speaker::Me, a);
        t.push(Speaker::Others, b);
    }
    let pushed = run.elapsed();
    // Sentences arrive while still recording, not only at the end.
    while got.lock().unwrap().len() < 2 {
        assert!(run.elapsed().as_secs() < 60, "reported before finish: {:?}", got.lock().unwrap());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let live = run.elapsed();
    let stop = Instant::now();
    t.finish().unwrap();
    let stopped = stop.elapsed();

    let mut segs = got.lock().unwrap().clone();
    segs.sort_by(|a, b| a.start.total_cmp(&b.start));
    for s in &segs {
        println!("[{:6.2} - {:6.2}] {:?}: {}", s.start, s.end, s.speaker, s.text);
    }
    println!("audio {:.1} s x2, load {load:?}, push {pushed:?}, both sentences after {live:?}, finish {stopped:?}", total as f64 / RATE as f64);

    let of = |who| segs.iter().filter(|s| s.speaker == who).collect::<Vec<_>>();
    let text = |v: &[&Segment]| v.iter().map(|s| s.text.to_lowercase()).collect::<Vec<_>>().join(" ");
    let (o, m) = (of(Speaker::Others), of(Speaker::Me));
    assert!(text(&o).contains("thanh toán"), "{o:?}");
    assert!(text(&m).contains("khách hàng"), "{m:?}");
    let secs = |n: usize| n as f64 / RATE as f64;
    for (v, at, len) in [(&o, RATE, others.len()), (&m, me_at, me.len())] {
        assert!(v.iter().all(|s| s.start >= secs(at) - 0.5 && s.end <= secs(at + len) + 0.5 && s.end > s.start), "{v:?}");
    }
}

#[test]
fn missing_model_is_a_vietnamese_error() {
    let e = Transcriber::start(Path::new("/nonexistent"), "", |_| {}).err().unwrap();
    assert!(e.to_string().contains("Không tải được mô hình"), "{e}");
}
