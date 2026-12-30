//! Windows 10 2004 and later. Threads, each with its own COM apartment membership:
//! - screen: Windows.Graphics.Capture, keeps the newest picture in a slot;
//! - system sound and microphone: WASAPI, queue what they hear;
//! - clock: queues a tick ten times a second and keeps the computer awake;
//! - session: owns the video file and does everything in `shared::session`.
mod displays;
pub mod media;
mod movie;
mod screen;
mod sound;
#[cfg(test)]
mod tests;

use crate::shared::session::{self, Latest, Message, OnEvent};
use crate::shared::timeline::AwakeClock;
use crate::{Display, Kind, Options, Permission, Track};
use anyhow::{Context, Result, anyhow, bail};
use recap_lang::{tr, trf};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;
use windows::core::{HSTRING, w};

/// For the user: what failed, then the reason given by Windows and its code.
fn explain(what: &str, e: windows::core::Error) -> anyhow::Error {
    anyhow!("{what}: {} (0x{:08X})", e.message().trim(), e.code().0)
}

/// COM for the current thread, as long as the value lives. Declare it first: everything else must be released before.
struct Com;
impl Com {
    fn new() -> Result<Com> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().map_err(|e| explain(tr!("Could not start COM", "Không khởi động được COM"), e))?;
        Ok(Com)
    }
}
impl Drop for Com {
    fn drop(&mut self) { unsafe { CoUninitialize() } }
}

/// Goes to stderr and to `capture.log` next to the video, so that a problem on another computer can be studied.
pub struct Log { file: Mutex<Option<File>>, start: Instant }
impl Log {
    fn open(path: &Path) -> Log {
        let file = File::options().create(true).append(true).open(path);
        Log { file: Mutex::new(file.ok()), start: Instant::now() }
    }
    fn line(&self, text: impl std::fmt::Display) {
        let text = format!("{:9.3} {text}", self.start.elapsed().as_secs_f64());
        eprintln!("capture: {text}");
        if let Some(file) = self.file.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = writeln!(file, "{text}");
        }
    }
}

/// Seconds since the start of the recording, without the time the computer spent asleep.
pub struct Clock { awake: Mutex<AwakeClock>, frequency: i64, zero: AtomicI64 }
impl Clock {
    fn new() -> Clock {
        let mut frequency = 0;
        // Cannot fail since Windows XP.
        let _ = unsafe { QueryPerformanceFrequency(&mut frequency) };
        let clock = Clock { awake: Mutex::default(), frequency: frequency.max(1), zero: AtomicI64::new(0) };
        clock.start();
        clock
    }
    fn start(&self) { self.zero.store(self.read(), Ordering::SeqCst) }
    fn read(&self) -> i64 {
        // Both clocks are read under the lock, so that they never go back.
        let mut state = self.awake.lock().unwrap_or_else(|e| e.into_inner());
        let (mut counter, mut awake) = (0, 0);
        let _ = unsafe { QueryPerformanceCounter(&mut counter) };
        let _ = unsafe { QueryUnbiasedInterruptTime(&mut awake) };
        state.advance((counter as i128 * 10_000_000 / self.frequency as i128) as i64, awake as i64)
    }
    fn now(&self) -> f64 { (self.read() - self.zero.load(Ordering::SeqCst)) as f64 / 1e7 }
    /// From the performance counter in units of 100 ns, as WASAPI gives it.
    fn at(&self, counter: u64) -> f64 {
        let awake = self.awake.lock().unwrap_or_else(|e| e.into_inner()).convert(counter as i64);
        (awake - self.zero.load(Ordering::SeqCst)) as f64 / 1e7
    }
}

/// What every capture thread needs.
#[derive(Clone)]
pub struct Shared { clock: Arc<Clock>, log: Arc<Log>, stop: Arc<AtomicBool> }
impl Shared {
    fn stopped(&self) -> bool { self.stop.load(Ordering::SeqCst) }
}

/// Settings > Privacy > Microphone. The switches for this computer, for this user, and for apps outside the Store.
fn microphone_blocked() -> bool {
    let denied = |root: HKEY, sub: &str| {
        let key = HSTRING::from(format!(r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone{sub}"));
        let mut value = [0u16; 16];
        let mut size = size_of_val(&value) as u32;
        let result = unsafe { RegGetValueW(root, &key, w!("Value"), RRF_RT_REG_SZ, None, Some(value.as_mut_ptr().cast()), Some(&mut size)) };
        // A missing value means that nobody blocked it.
        result.is_ok() && String::from_utf16_lossy(&value).trim_end_matches('\0') == "Deny"
    };
    denied(HKEY_LOCAL_MACHINE, "") || denied(HKEY_CURRENT_USER, "") || denied(HKEY_CURRENT_USER, r"\NonPackaged")
}

pub fn permission(kind: Kind) -> Permission {
    if kind == Kind::Mic && microphone_blocked() { Permission::Denied } else { Permission::Granted }
}
/// Windows has no prompt for desktop apps.
pub fn request_permission(kind: Kind) -> Permission { permission(kind) }
pub fn displays() -> Result<Vec<Display>> { displays::list() }

pub struct Recorder {
    shared: Shared,
    inbox: Sender<Message>,
    /// Joined on stop, before the file is closed.
    sources: Vec<JoinHandle<()>>,
    session: Option<JoinHandle<()>>,
}

impl Recorder {
    pub fn start(o: Options, on_event: OnEvent) -> Result<Recorder> {
        if o.video_path.exists() {
            bail!(tr!("There is already a video where this meeting is saved, so it was not overwritten.", "Đã có sẵn một video ở chỗ lưu cuộc họp này, nên không ghi đè."));
        }
        let dir = o.video_path.parent().context(tr!("The folder for saving this meeting is not valid.", "Đường dẫn lưu cuộc họp không hợp lệ."))?;
        std::fs::create_dir_all(dir).and_then(|_| std::fs::create_dir_all(&o.shots_dir)).context(tr!("Could not create the meeting folder", "Không tạo được thư mục cuộc họp"))?;
        let log = Arc::new(Log::open(&dir.join("capture.log")));
        let shared = Shared { clock: Arc::new(Clock::new()), log: log.clone(), stop: Arc::default() };
        let (inbox, messages) = channel();
        let mut recorder = Recorder { shared: shared.clone(), inbox: inbox.clone(), sources: Vec::new(), session: None };
        // On an error `recorder` is dropped, which stops the threads that already run.
        let result = recorder.run(o.display_id, &o.video_path, o.shots_dir, on_event, messages);
        if let Err(e) = result {
            log.line(format!("start failed: {e:#}"));
            drop(recorder);
            let _ = std::fs::remove_file(&o.video_path);
            return Err(e);
        }
        Ok(recorder)
    }

    fn run(&mut self, display: Option<u32>, video: &Path, shots_dir: PathBuf, on_event: OnEvent, messages: std::sync::mpsc::Receiver<Message>) -> Result<()> {
        let (shared, inbox) = (self.shared.clone(), self.inbox.clone());
        let log = shared.log.clone();
        log.line(format!("microphone permission: {:?}, displays: {:?}", permission(Kind::Mic), displays::list()));

        let latest = Latest::default();
        let (ready, started) = channel();
        self.sources.push({
            let (shared, inbox, latest) = (shared.clone(), inbox.clone(), latest.clone());
            spawn("recap-screen", move || screen::run(display, &shared, &latest, &inbox, ready))?
        });
        let size = started.recv_timeout(Duration::from_secs(15)).context(tr!("Windows did not respond to the screen recording request. Try again.", "Windows không phản hồi khi ghi màn hình. Hãy thử lại."))??;

        let (ready, started) = channel();
        let path = video.to_path_buf();
        self.session = Some(spawn("recap-session", move || {
            let com = match Com::new() { Ok(com) => com, Err(e) => { let _ = ready.send(Err(e)); return } };
            match movie::Mp4::create(&path, size, log.clone()) {
                Ok(movie) => {
                    let _ = ready.send(Ok(()));
                    session::run(movie, size, latest, shots_dir, on_event, Arc::new(move |text| log.line(text)), messages);
                }
                Err(e) => { let _ = ready.send(Err(e)); }
            }
            drop(com);
        })?);
        started.recv_timeout(Duration::from_secs(15)).context(tr!("Could not create the video file: Windows did not respond.", "Không tạo được file video: Windows không phản hồi."))??;

        shared.clock.start();
        for track in [Track::System, Track::Mic] {
            let (shared, inbox) = (shared.clone(), inbox.clone());
            self.sources.push(spawn("recap-sound", move || sound::run(track, &shared, &inbox))?);
        }
        self.sources.push(spawn("recap-clock", move || {
            // The computer must not sleep in the middle of a meeting. The request ends with the thread.
            unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED) };
            while !shared.stopped() && inbox.send(Message::Tick(shared.clock.now())).is_ok() {
                std::thread::sleep(Duration::from_millis(100));
            }
            unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
        })?);
        self.shared.log.line(format!("recording {}x{}", size.0, size.1));
        Ok(())
    }

    pub fn stop(mut self) -> Result<f64> { self.close() }

    fn close(&mut self) -> Result<f64> {
        let end = self.shared.clock.now();
        self.shared.stop.store(true, Ordering::SeqCst);
        // They hand over what they still hold. A driver that hangs must not keep the file open.
        let limit = Instant::now() + Duration::from_secs(3);
        for source in self.sources.drain(..) {
            while !source.is_finished() && Instant::now() < limit {
                std::thread::sleep(Duration::from_millis(5));
            }
            if !source.is_finished() {
                self.shared.log.line(format!("{:?} does not stop", source.thread().name()));
            }
        }
        let Some(session) = self.session.take() else { return Ok(0.0) };
        let (reply, closed) = channel();
        let _ = self.inbox.send(Message::Finish(end, reply));
        let result = match closed.recv_timeout(Duration::from_secs(120)) {
            Ok(result) => {
                let _ = session.join();
                result
            }
            Err(e) => Err(anyhow!(trf!("Could not close the video file ({e}).", "Không đóng được file video ({e})."))),
        };
        self.shared.log.line(format!("stopped: {result:?}"));
        result
    }
}

impl Drop for Recorder {
    /// Closes the file when the recorder is dropped without `stop`.
    fn drop(&mut self) {
        if self.session.is_some() || !self.sources.is_empty() {
            let _ = self.close();
        }
    }
}

fn spawn(name: &str, body: impl FnOnce() + Send + 'static) -> Result<JoinHandle<()>> {
    std::thread::Builder::new().name(name.into()).spawn(body).context(tr!("Could not start the recording thread", "Không tạo được luồng ghi"))
}
