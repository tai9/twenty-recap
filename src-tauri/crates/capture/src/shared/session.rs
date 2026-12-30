//! Puts pictures and sound from any source on one timeline and writes the outputs. Same rules as swift/Session.swift,
//! except that the video has a fixed 10 frames per second: the last picture is repeated while nothing changes.
//! Times are seconds since the start of the recording.
use super::{picture::Picture, shots, shots::Shots, timeline::*};
use crate::{Event, Track};
use anyhow::{Result, anyhow};
use recap_lang::trf;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

pub type OnEvent = Box<dyn Fn(Event) + Send + Sync>;
/// The newest picture of the screen. A slot and not a queue: pictures are large and only the newest counts.
pub type Latest = Arc<Mutex<Option<Arc<Picture>>>>;

pub const FRAMES_PER_SECOND: f64 = 10.0;
/// A source further behind than this counts as silent, so that it cannot hold up the file.
const PATIENCE: f64 = 1.0;
/// Sound is mixed in pieces of at least 0.1 s.
const PIECE: usize = 4_800;

/// The video file.
pub trait Movie {
    fn picture(&mut self, picture: &Picture, time: f64, duration: f64) -> Result<()>;
    /// 48 kHz mono, right after the previous piece.
    fn sound(&mut self, samples: &[f32]) -> Result<()>;
    fn close(self, duration: f64) -> Result<()>;
}

pub enum Message {
    /// 48 kHz mono. `source` tells the devices of one track apart; no samples: the device was just opened.
    Audio { track: Track, source: usize, time: f64, samples: Vec<f32> },
    /// Several times a second. The time is read before queueing: sound that arrived earlier is then always handled first.
    Tick(f64),
    Interrupt(String, f64),
    /// Replies with the duration, once the file is closed and every event was handled.
    Finish(f64, Sender<Result<f64>>),
}

enum Out { Audio(Track, Vec<f32>), Interrupted(String) }

/// Returns after `Finish`, or without closing the file properly when every sender is gone.
pub fn run<M: Movie>(movie: M, size: (usize, usize), latest: Latest, shots_dir: PathBuf, on_event: OnEvent, log: Arc<dyn Fn(String) + Send + Sync>, inbox: Receiver<Message>) {
    let mut session = Session::new(movie, size, latest, shots_dir, on_event, log);
    while let Ok(message) = inbox.recv() {
        match message {
            Message::Audio { track, source, time, samples } => session.audio(track, source, &samples, time),
            Message::Tick(time) => session.tick(time),
            Message::Interrupt(why, time) => session.interrupt(why, time),
            Message::Finish(time, reply) => {
                let _ = reply.send(session.finish(time));
                return;
            }
        }
    }
}

struct Session<M> {
    movie: M,
    /// The movie stopped working. It was reported, and the file is readable up to there.
    broken: bool,
    black: Arc<Picture>,
    latest: Latest,
    system: TrackTimeline,
    /// Exists once one was opened: a microphone can be connected in the middle of the meeting.
    mic: Option<TrackTimeline>,
    mixed: usize,
    frames: u64,
    frozen: Option<f64>,
    last_shot_check: f64,
    /// Events and screenshots leave on their own threads, so a slow receiver never holds up the recording.
    events: Sender<Out>,
    shots: Sender<(Arc<Picture>, f64)>,
    threads: Vec<JoinHandle<()>>,
    log: Arc<dyn Fn(String) + Send + Sync>,
}

impl<M: Movie> Session<M> {
    fn new(movie: M, (width, height): (usize, usize), latest: Latest, shots_dir: PathBuf, on_event: OnEvent, log: Arc<dyn Fn(String) + Send + Sync>) -> Self {
        let (events, outbox) = channel();
        let deliver = std::thread::spawn(move || {
            for out in outbox {
                // A panic in the receiver must not end the recording.
                let _ = catch_unwind(AssertUnwindSafe(|| match out {
                    Out::Audio(track, pcm) => on_event(Event::Audio { track, pcm: &pcm }),
                    Out::Interrupted(why) => on_event(Event::Interrupted(why)),
                }));
            }
        });
        let (shots, pictures) = channel::<(Arc<Picture>, f64)>();
        let shots_log = log.clone();
        let photograph = std::thread::spawn(move || {
            let mut shots = Shots::new(shots_dir);
            for (picture, time) in pictures {
                if let Err(e) = shots.check(&picture, time) {
                    shots_log(format!("screenshot: {e:#}"));
                }
            }
        });
        Session {
            movie,
            broken: false,
            black: Arc::new(Picture::black(width, height)),
            latest,
            system: timeline(Track::System, &events),
            mic: None,
            mixed: 0,
            frames: 0,
            frozen: None,
            last_shot_check: f64::NEG_INFINITY,
            events,
            shots,
            threads: vec![deliver, photograph],
            log,
        }
    }

    fn audio(&mut self, track: Track, source: usize, samples: &[f32], time: f64) {
        if self.frozen.is_some() {
            return;
        }
        let line = match track {
            Track::System => &mut self.system,
            Track::Mic => {
                let (events, mixed) = (&self.events, self.mixed);
                self.mic.get_or_insert_with(|| {
                    let mut line = timeline(Track::Mic, events);
                    line.fill(mixed);
                    line.unmixed.clear();
                    line
                })
            }
        };
        line.push(source, samples, time);
        self.mix(PIECE, time);
    }

    fn tick(&mut self, now: f64) {
        if self.frozen.is_some() {
            return;
        }
        // Negative times become 0.
        let due = ((now - PATIENCE) * MIX_RATE) as usize;
        self.system.fill(due);
        if let Some(mic) = &mut self.mic {
            mic.fill(due);
        }
        self.mix(PIECE, now);

        let picture = self.latest.lock().unwrap_or_else(|e| e.into_inner()).clone();
        // The first picture can be late; it then also stands for the time before it.
        if picture.is_some() || now > 1.0 {
            self.show(picture.as_ref().unwrap_or(&self.black.clone()), now);
        }
        if let Some(picture) = picture && now - self.last_shot_check >= shots::INTERVAL {
            self.last_shot_check = now;
            let _ = self.shots.send((picture, now));
        }
    }

    /// Writes the frames that are over at `now`.
    fn show(&mut self, picture: &Picture, now: f64) {
        while !self.broken && (self.frames + 1) as f64 / FRAMES_PER_SECOND <= now + 1e-6 {
            let result = self.movie.picture(picture, self.frames as f64 / FRAMES_PER_SECOND, 1.0 / FRAMES_PER_SECOND);
            self.frames += 1;
            self.check(result, now);
        }
    }

    fn check(&mut self, result: Result<()>, now: f64) {
        if let Err(e) = result && !self.broken {
            self.broken = true;
            (self.log)(format!("movie: {e:#}"));
            self.interrupt(trf!("Recording stopped because the video could not be written: {e:#}", "Không ghi tiếp được video nên đã dừng: {e:#}"), now);
        }
    }

    /// The recording ends here; `finish` still has to close the file.
    fn interrupt(&mut self, why: String, now: f64) {
        if self.frozen.is_none() {
            (self.log)(format!("interrupted at {now:.1} s: {why}"));
            self.frozen = Some(now);
            let _ = self.events.send(Out::Interrupted(why));
        }
    }

    fn finish(mut self, now: f64) -> Result<f64> {
        let end = self.frozen.unwrap_or(now).max(0.1);
        let samples = (end * MIX_RATE).round() as usize;
        for line in [Some(&mut self.system), self.mic.as_mut()].into_iter().flatten() {
            line.fill(samples);
            line.unmixed.truncate(samples.saturating_sub(self.mixed));
        }
        self.mix(1, end);
        let picture = self.latest.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or(self.black.clone());
        self.show(&picture, end);
        // A shorter last frame, so that the video ends with the meeting.
        let last = self.frames as f64 / FRAMES_PER_SECOND;
        if !self.broken && end - last > 0.001 {
            let result = self.movie.picture(&picture, last, end - last);
            self.check(result, end);
        }
        let closed = self.movie.close(end);
        drop((self.events, self.shots, self.system, self.mic));
        for thread in self.threads {
            let _ = thread.join();
        }
        match closed {
            Err(e) => {
                (self.log)(format!("closing the movie: {e:#}"));
                // An earlier failure was already reported.
                if self.broken { Ok(end) } else { Err(anyhow!(trf!("Could not close the video file: {e:#}", "Không đóng được file video: {e:#}"))) }
            }
            Ok(()) => Ok(end),
        }
    }

    fn mix(&mut self, minimum: usize, now: f64) {
        let count = self.system.unmixed.len().min(self.mic.as_ref().map_or(usize::MAX, |m| m.unmixed.len()));
        if count < minimum {
            return;
        }
        let mut out: Vec<f32> = self.system.unmixed.drain(..count).collect();
        if let Some(mic) = &mut self.mic {
            for (s, m) in out.iter_mut().zip(mic.unmixed.drain(..count)) {
                *s = (*s + m).clamp(-1.0, 1.0);
            }
        }
        self.mixed += count;
        if !self.broken {
            let result = self.movie.sound(&out);
            self.check(result, now);
        }
    }
}

fn timeline(track: Track, events: &Sender<Out>) -> TrackTimeline {
    let events = events.clone();
    TrackTimeline::new(Box::new(move |pcm| {
        let _ = events.send(Out::Audio(track, pcm));
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::bail;

    #[derive(Default)]
    struct Got { mic: Vec<f32>, system: Vec<f32>, interrupted: Vec<String>, mixed: Vec<f32>, frames: Vec<(f64, f64, u8)>, closed: Option<f64> }

    struct Fake { got: Arc<Mutex<Got>>, breaks_at: f64 }
    impl Movie for Fake {
        fn picture(&mut self, p: &Picture, time: f64, duration: f64) -> Result<()> {
            if time >= self.breaks_at { bail!("hết dung lượng") }
            self.got.lock().unwrap().frames.push((time, duration, p.data[0]));
            Ok(())
        }
        fn sound(&mut self, samples: &[f32]) -> Result<()> { self.got.lock().unwrap().mixed.extend(samples); Ok(()) }
        fn close(self, duration: f64) -> Result<()> { self.got.lock().unwrap().closed = Some(duration); Ok(()) }
    }

    struct Rig { got: Arc<Mutex<Got>>, latest: Latest, session: Session<Fake>, dir: PathBuf }
    impl Drop for RigDir { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
    struct RigDir(PathBuf);

    fn rig(name: &str, breaks_at: f64) -> (Rig, RigDir) {
        let dir = std::env::temp_dir().join(format!("recap-shared-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (got, latest) = (Arc::new(Mutex::new(Got::default())), Latest::default());
        let sink = got.clone();
        let on_event: OnEvent = Box::new(move |event| {
            let mut got = sink.lock().unwrap();
            match event {
                Event::Audio { track: Track::Mic, pcm } => got.mic.extend(pcm),
                Event::Audio { track: Track::System, pcm } => got.system.extend(pcm),
                Event::Interrupted(why) => got.interrupted.push(why),
            }
        });
        let session = Session::new(Fake { got: got.clone(), breaks_at }, (640, 360), latest.clone(), dir.clone(), on_event, Arc::new(|_| {}));
        (Rig { got, latest, session, dir: dir.clone() }, RigDir(dir))
    }

    fn page(seed: usize) -> Arc<Picture> {
        let mut page = Picture::black(640, 360);
        for (i, v) in page.data[..640 * 360].iter_mut().enumerate() {
            *v = if (i / 640 / 20 + i % 640 / 40 * seed).is_multiple_of(3) { 40 } else { 200 + seed as u8 };
        }
        Arc::new(page)
    }

    /// 20 ms of a sine wave.
    fn tone(t: f64, hz: f64) -> Vec<f32> {
        (0..960).map(|i| ((t + i as f64 / MIX_RATE) * hz * std::f64::consts::TAU).sin() as f32 * 0.25).collect()
    }

    fn peak(pcm: &[f32], rate: f64, from: f64, to: f64) -> f32 {
        pcm[(from * rate) as usize..(to * rate) as usize].iter().fold(0.0, |m, s| m.max(s.abs()))
    }

    #[test]
    fn a_meeting_with_gaps_keeps_both_sources_in_time() {
        let (mut rig, _dir) = rig("meeting", f64::INFINITY);
        // 30.05 s. Pictures at 0.3 s and 14 s. System sound except 5..10 s. A microphone connected at 13 s and removed at 20 s.
        for step in 0..1502 {
            let t = step as f64 * 0.02;
            if step == 15 { *rig.latest.lock().unwrap() = Some(page(1)) }
            if step == 700 { *rig.latest.lock().unwrap() = Some(page(2)) }
            let jitter = if step % 2 == 0 { 0.003 } else { -0.003 };
            if !(5.0..10.0).contains(&t) { rig.session.audio(Track::System, 0, &tone(t, 440.0), t + jitter) }
            if (13.0..20.0).contains(&t) { rig.session.audio(Track::Mic, 0, &tone(t, 1000.0), t + jitter) }
            rig.session.tick(t + 0.02);
        }
        assert_eq!(rig.session.finish(30.05).unwrap(), 30.05);
        let got = rig.got.lock().unwrap();
        assert_eq!(got.closed, Some(30.05));
        assert_eq!(got.mixed.len(), 1_442_400);
        for (name, pcm) in [("mic", &got.mic), ("system", &got.system)] {
            assert!(pcm.len().abs_diff(480_800) < 400, "{name}: {}", pcm.len());
        }
        assert!(peak(&got.system, 16e3, 5.05, 9.95) < 1e-4 && peak(&got.system, 16e3, 10.05, 30.0) > 0.24);
        assert!(peak(&got.mic, 16e3, 0.0, 12.95) < 1e-4 && peak(&got.mic, 16e3, 13.05, 19.9) > 0.24 && peak(&got.mic, 16e3, 20.05, 30.0) < 1e-4);
        assert!(peak(&got.mixed, 48e3, 5.05, 9.95) == 0.0 && peak(&got.mixed, 48e3, 1.0, 4.0) < 0.26 && peak(&got.mixed, 48e3, 13.1, 19.9) > 0.4);
        let onset = got.mic.iter().position(|s| s.abs() > 0.05).unwrap() as f64 / 16e3;
        assert!((onset - 13.0).abs() < 0.15, "mic starts at {onset}");

        // One frame every 0.1 s without holes, and the last one ends with the meeting.
        assert_eq!(got.frames.len(), 301);
        for (i, f) in got.frames.iter().enumerate() { assert!((f.0 - i as f64 * 0.1).abs() < 1e-6) }
        let last = got.frames.last().unwrap();
        assert!((last.0 + last.1 - 30.05).abs() < 1e-6);
        assert_ne!(got.frames[0].2, 16, "the first picture stands for the time before it");

        let mut shots: Vec<String> = std::fs::read_dir(&rig.dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        shots.sort();
        assert_eq!(shots.len(), 2, "{shots:?}");
        assert_eq!(shots[0], "00-00-00.jpg");
        assert!(("00-00-14.jpg"..="00-00-19.jpg").contains(&shots[1].as_str()), "{shots:?}");
    }

    #[test]
    fn without_any_input_the_file_is_still_complete() {
        let got = Arc::new(Mutex::new(Got::default()));
        let sink = got.clone();
        let on_event: OnEvent = Box::new(move |event| {
            if let Event::Audio { pcm, .. } = event { sink.lock().unwrap().system.extend(pcm) }
            // The recording goes on whatever the receiver does.
            panic!("expected in this test");
        });
        let (inbox, messages) = channel();
        for step in 0..80 { inbox.send(Message::Tick(step as f64 * 0.1)).unwrap() }
        inbox.send(Message::Audio { track: Track::System, source: 0, time: 7.98, samples: vec![0.0; 960] }).unwrap();
        inbox.send(Message::Interrupt("hết".into(), 8.0)).unwrap();
        let (reply, closed) = channel();
        inbox.send(Message::Finish(9.0, reply)).unwrap();
        run(Fake { got: got.clone(), breaks_at: f64::INFINITY }, (640, 360), Latest::default(), std::env::temp_dir(), on_event, Arc::new(|_| {}), messages);
        assert_eq!(closed.recv().unwrap().unwrap(), 8.0);
        let got = got.lock().unwrap();
        assert_eq!((got.mic.len(), got.system.len(), got.mixed.len(), got.frames.len()), (0, 128_000, 384_000, 80));
    }

    #[test]
    fn an_interrupted_recording_ends_there_and_closes() {
        let (mut rig, _dir) = rig("interrupted", f64::INFINITY);
        for step in 0..60 { rig.session.tick(step as f64 * 0.1) }
        rig.session.interrupt("mất màn hình".into(), 6.0);
        for step in 60..600 { rig.session.tick(step as f64 * 0.1) }
        assert_eq!(rig.session.finish(60.0).unwrap(), 6.0);
        let got = rig.got.lock().unwrap();
        assert_eq!(got.interrupted, ["mất màn hình"]);
        assert_eq!((got.closed, got.frames.len()), (Some(6.0), 60));
    }

    #[test]
    fn a_broken_file_is_reported_once_and_closed() {
        let (mut rig, _dir) = rig("broken", 3.0);
        for step in 0..100 { rig.session.tick(step as f64 * 0.1) }
        let end = rig.session.finish(10.0).unwrap();
        assert!((3.0..3.2).contains(&end), "{end}");
        let got = rig.got.lock().unwrap();
        assert_eq!(got.interrupted.len(), 1);
        assert!(got.closed.is_some());
    }
}
