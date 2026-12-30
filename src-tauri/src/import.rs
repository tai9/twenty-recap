//! Turning an audio or video file the user already has into a meeting, as if it had been recorded. One at a time. His
//! file is only ever read: the meeting gets a copy, or a converted one when the app cannot play it.
use crate::applog::report;
use crate::jobs::{self, Counted};
use crate::recording::KeepAwake;
use crate::state::{self, App, Slot, emit, lock};
use crate::stopwatch::Stopwatch;
use crate::{export, os};
use anyhow::{Context, Result, anyhow, bail};
use chrono::{DateTime, Local};
use recap_capture::media::Media;
use recap_core::asr;
use recap_core::languages::{self, Language, ModelFolders};
use recap_core::model::{MediaKind, Meeting, MeetingStatus, Segment};
use recap_lang::{tr, trf};
use serde::Serialize;
use serde_json::json;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};
use tauri::AppHandle;

/// What the file dialog offers. Dropping any other file works too when the system can read it.
pub const EXTENSIONS: &[&str] = &[
    "mp4", "mov", "m4v", "m4a", "mp3", "wav", "aac", "flac", "avi", "3gp",
    #[cfg(target_os = "macos")]
    "aif",
    #[cfg(target_os = "macos")]
    "aiff",
    #[cfg(target_os = "macos")]
    "caf",
    #[cfg(target_os = "macos")]
    "ogg",
    #[cfg(windows)]
    "wma",
    #[cfg(windows)]
    "wmv",
    #[cfg(windows)]
    "mkv",
];

/// Left free after copying a large file.
const RESERVE: u64 = 1_000_000_000;

/// The running import, as the UI sees it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Import {
    pub meeting_id: String,
    /// How much is done, 0 to 1.
    pub fraction: f64,
    /// It waits for the end of a recording.
    pub paused: bool,
    /// Since when.
    #[serde(skip)]
    cancelled: Option<Instant>,
    /// Sound, picture.
    #[serde(skip)]
    parts: [f64; 2],
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    title: String,
    media_kind: MediaKind,
    duration_sec: f64,
}

/// Fails with the reason when the file cannot be imported.
pub fn inspect(path: &Path) -> Result<Info> {
    let media = Media::open(path)?;
    Ok(Info { title: title(path).unwrap_or_default(), media_kind: kind(&media), duration_sec: media.duration })
}

fn kind(media: &Media) -> MediaKind {
    if media.video { MediaKind::Video } else { MediaKind::Audio }
}

/// Returns once the file is accepted; the rest happens in the background.
pub fn start(app: &AppHandle, path: &Path, language: &str) -> Result<Meeting> {
    let state = state::get(app);
    let language = languages::find(language)?;
    state.models.require(language)?;
    // From before the file is looked at until the end, the slot is what quitting, an update and deleting go by. The import
    // is not `Counted`: a read can hang for good, and quitting waits for those without a limit.
    drop(enter(&state)?);
    let prepared = prepare(&state, path, language).and_then(|work| {
        let meeting = state.store.get(&work.id)?;
        Ok((work, meeting))
    });
    let (work, meeting) = match prepared {
        Ok(p) => p,
        Err(e) => {
            release(&state);
            return Err(e);
        }
    };
    if let Some(import) = lock(&state.import).as_mut() {
        import.meeting_id.clone_from(&work.id);
    }
    emit(app, "meeting:updated", &meeting);
    let app = app.clone();
    thread::spawn(move || {
        run(&app, &work);
    });
    Ok(meeting)
}

/// Takes the slot. An update cannot begin as long as the result is held, and later because of the slot.
fn enter(state: &App) -> Result<MutexGuard<'_, bool>> {
    let open = state.begin_work()?;
    if !matches!(*lock(&state.recording), Slot::Idle) {
        bail!(tr!("A meeting is being recorded. Import the file when it is over.", "Đang ghi một buổi họp. Hãy nhập tệp sau khi ghi xong."));
    }
    let mut slot = lock(&state.import);
    if slot.is_some() {
        bail!(tr!("Another file is being imported. Wait for it to finish, or cancel it.", "Đang nhập một tệp khác. Hãy đợi xong hoặc huỷ."));
    }
    *slot = Some(Import { meeting_id: String::new(), fraction: 0.0, paused: false, cancelled: None, parts: [0.0; 2] });
    Ok(open)
}

fn release(state: &App) {
    *lock(&state.import) = None;
    state.import_ended.notify_all();
}

/// How long to wait for a cancelled import. One that is stuck in a read, on a network disk that is gone for one, takes no
/// notice. What it leaves is removed at the next start, as after a crash.
const PATIENCE: Duration = Duration::from_secs(20);

/// Cancels and waits until nothing is left of it, or until it has had its time.
pub fn cancel(state: &App) {
    cancel_within(state, PATIENCE);
}

fn cancel_within(state: &App, patience: Duration) {
    let mut slot = lock(&state.import);
    if let Some(import) = slot.as_mut() {
        // Quitting can ask more than once, but the time is given once.
        let left = patience.saturating_sub(import.cancelled.get_or_insert_with(Instant::now).elapsed());
        let _ = state.import_ended.wait_timeout_while(slot, left, |i| i.is_some());
    }
}

/// Whether there is an import to cancel before quitting.
pub fn running(state: &App) -> bool {
    lock(&state.import).is_some()
}

/// How the meeting gets something to play.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Copying {
    /// It is there already and took no space.
    Cloned,
    Copy,
    Convert,
}

/// Everything an import needs; it knows nothing of the UI.
struct Work {
    media: Media,
    id: String,
    dir: PathBuf,
    copying: Copying,
    language: &'static Language,
    models: ModelFolders,
    glossary: String,
}

fn prepare(state: &App, path: &Path, language: &'static Language) -> Result<Work> {
    let media = Media::open(path)?;
    let recorded: DateTime<Local> = media.recorded_at().map_or_else(Local::now, Into::into);
    let meeting = state
        .store
        .create_with(language, |m| {
            m.started_at = recorded.to_rfc3339();
            m.imported_at = Some(Local::now().to_rfc3339());
            m.duration_sec = media.duration;
            m.media_kind = kind(&media);
            m.status = MeetingStatus::Transcribing;
            if let Some(title) = title(path) {
                m.title = title;
            }
        })
        .context(tr!("Could not create the meeting", "Không tạo được buổi họp"))?;
    let dir = state.store.dir(&meeting.id)?;
    let copying = clone_or_plan(&media, &dir, os::free_bytes(&state.data_dir)).inspect_err(|_| {
        let _ = fs::remove_dir_all(&dir);
    })?;
    Ok(Work { media, id: meeting.id, dir, copying, language, models: state.models.clone(), glossary: state.store.settings().glossary })
}

fn clone_or_plan(media: &Media, dir: &Path, free: u64) -> Result<Copying> {
    if media.plays && media.clone_to(&part(media, dir)) {
        fs::rename(part(media, dir), whole(media, dir)).context(tr!("Could not copy the file", "Không chép được tệp"))?;
        return Ok(Copying::Cloned);
    }
    plan(media, free)
}

/// `free` is 0 when it is not known.
fn plan(media: &Media, free: u64) -> Result<Copying> {
    let fits = |bytes: u64| free == 0 || bytes.saturating_add(RESERVE) <= free;
    if media.plays && fits(media.bytes) {
        return Ok(Copying::Copy);
    }
    // A smaller copy when there is no room for a large one.
    if fits(media.converted_bytes()) {
        return Ok(Copying::Convert);
    }
    let needed = media.converted_bytes().saturating_add(RESERVE).div_ceil(1_000_000_000);
    bail!(trf!("There is not enough free disk space. This file needs about {needed} GB.", "Không đủ dung lượng trống. Tệp này cần khoảng {needed} GB."))
}

fn whole(media: &Media, dir: &Path) -> PathBuf {
    dir.join(if media.video { "video.mp4" } else { "audio.m4a" })
}

/// What it is called while it is written.
fn part(media: &Media, dir: &Path) -> PathBuf {
    dir.join(if media.video { "video.part.mp4" } else { "audio.part.m4a" })
}

/// The file's name without what is only there for computers. None when nothing is left.
fn title(path: &Path) -> Option<String> {
    let name = path.file_stem()?.to_string_lossy();
    let words: String = name.chars().map(|c| if c == '_' || c.is_control() || c.is_whitespace() { ' ' } else { c }).collect();
    let title: String = words.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect();
    let title = title.trim_matches(|c| c == ' ' || c == '-' || c == '.');
    title.chars().any(char::is_alphanumeric).then(|| title.to_string())
}

/// The two halves of the work, which run side by side.
#[derive(Clone, Copy)]
enum Part {
    Sound,
    Picture,
}

/// Of the sound, in seconds.
#[derive(Clone, Copy, Debug, Default)]
struct Heard {
    seconds: f64,
    /// To transcribe it all, without the time it waited for a recording to end.
    took: f64,
}

/// What the work tells while it runs.
struct Tell<'a> {
    /// How much of a half is done. False: stop.
    go_on: &'a (dyn Fn(Part, f64) -> bool + Sync),
    segment: &'a (dyn Fn(Segment) + Sync),
    /// The meeting can be played from now on.
    playable: &'a (dyn Fn() + Sync),
}

/// When stopped it returns early, with an error or without.
fn work(w: &Work, tell: &Tell) -> Result<Heard> {
    // The first failure is the reason; it stops the other half, which then fails for no reason of its own.
    let failure = Mutex::new(None);
    let go_on = |part, done| lock(&failure).is_none() && (tell.go_on)(part, done);
    let fail = |e| {
        lock(&failure).get_or_insert(e);
    };
    let heard = thread::scope(|s| {
        s.spawn(|| caught(|| picture(w, &go_on, tell.playable)).unwrap_or_else(fail));
        caught(|| sound(w, &go_on, tell)).map_err(fail).unwrap_or_default()
    });
    match failure.into_inner().unwrap_or_else(|e| e.into_inner()) {
        Some(e) => Err(e),
        None => Ok(heard),
    }
}

fn caught<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| Err(anyhow!(tr!("Something went wrong while reading this file.", "Có lỗi khi đọc tệp này."))))
}

fn sound(w: &Work, go_on: &(dyn Fn(Part, f64) -> bool + Sync), tell: &Tell) -> Result<Heard> {
    let mut watch = Stopwatch::start();
    let writes_copy = !w.media.video && w.copying == Copying::Convert;
    let copy = part(&w.media, &w.dir);
    let mut sound = w.media.sound(writes_copy.then_some(copy.as_path()))?;
    let audio = || {
        // It waits in there while a meeting is recorded.
        watch.pause();
        let wanted = go_on(Part::Sound, (sound.seconds() / w.media.duration).min(1.0));
        watch.go_on();
        if !wanted {
            bail!("stopped");
        }
        sound.next()
    };
    asr::transcribe(&w.models, w.language, &w.glossary, audio, tell.segment)?;
    let heard = Heard { seconds: sound.seconds(), took: watch.seconds() };
    sound.finish()?;
    if writes_copy {
        fs::rename(copy, whole(&w.media, &w.dir)).context(tr!("Could not save the sound", "Không lưu được âm thanh"))?;
        (tell.playable)();
    }
    go_on(Part::Sound, 1.0);
    Ok(heard)
}

/// The copy to play, and the screenshots of a video.
fn picture(w: &Work, go_on: &(dyn Fn(Part, f64) -> bool + Sync), playable: &(dyn Fn() + Sync)) -> Result<()> {
    let (media, copy) = (&w.media, part(&w.media, &w.dir));
    // For a video, the screenshots are the second half.
    let half = if media.video { 0.5 } else { 1.0 };
    let mut copied = true;
    let mut copying = |done: f64| {
        copied = go_on(Part::Picture, done * half);
        copied
    };
    match w.copying {
        Copying::Cloned => {}
        Copying::Copy => media.copy_to(&copy, &mut copying)?,
        // The sound writes its own.
        Copying::Convert if !media.video => {
            go_on(Part::Picture, 1.0);
            return Ok(());
        }
        Copying::Convert => media.convert(&copy, &mut copying)?,
    }
    if !copied {
        return Ok(());
    }
    if w.copying != Copying::Cloned {
        fs::rename(copy, whole(media, &w.dir)).context(tr!("Could not copy the file", "Không chép được tệp"))?;
        playable();
    }
    if media.video {
        let shots = w.dir.join("shots");
        let start = if w.copying == Copying::Cloned { 0.0 } else { half };
        let taken = fs::create_dir_all(&shots).map_err(Into::into).and_then(|()| {
            media.screenshots(&shots, &mut |done| go_on(Part::Picture, start + done * (1.0 - start)))
        });
        // As when recording: a transcript without pictures is better than none.
        if let Err(e) = taken {
            report("screenshots of a file", e);
        }
    }
    go_on(Part::Picture, 1.0);
    Ok(())
}

fn run(app: &AppHandle, w: &Work) {
    let (state, id) = (state::get(app), w.id.as_str());
    #[cfg(windows)]
    os::keep_awake();
    let awake = KeepAwake::new();
    let result = work(w, &Tell {
        go_on: &|part, done| go_on(app, part, done),
        segment: &|segment| {
            if let Err(e) = state.store.append_segment(id, &segment) {
                report("append segment", e);
            }
            emit(app, "transcript:segment", json!({ "meetingId": id, "segment": segment }));
        },
        playable: &|| {
            if let Err(e) = state.edit(app, id, |_| {}) {
                report("imported file", e);
            }
        },
    });
    drop(awake);
    // From here on it is too late to cancel, and quitting waits for what has to be saved.
    let counted = Counted::new(app);
    let cancelled = lock(&state.import).take().is_some_and(|i| i.cancelled.is_some());
    let (outcome, error) = match result {
        _ if cancelled => ("cancelled", None),
        Err(e) => {
            report("import", &e);
            ("failed", Some(format!("{e:#}")))
        }
        Ok(heard) => {
            finish(app, w, heard);
            ("done", None)
        }
    };
    if outcome != "done" {
        lock(&state.saves).remove(id);
        if let Err(e) = fs::remove_dir_all(&w.dir) {
            report("remove a stopped import", e);
        }
    }
    drop(counted);
    state.import_ended.notify_all();
    emit(app, "import:ended", json!({ "meetingId": id, "outcome": outcome, "error": error }));
}

/// The same as when a recording ends.
fn finish(app: &AppHandle, w: &Work, heard: Heard) {
    // The length in an audio file may be a guess.
    if !w.media.video && heard.seconds > 0.0
        && let Err(e) = state::get(app).edit(app, &w.id, |m| m.duration_sec = heard.seconds)
    {
        report("length of a file", e);
    }
    jobs::spawn_transcript(app.clone(), w.id.clone(), None, true, move || heard.took);
    let (counted, app, id) = (Counted::new(app), app.clone(), w.id.clone());
    thread::spawn(move || {
        export::save_recording(&app, &id);
        drop(counted);
    });
}

/// Takes note of the progress. Waits while a meeting is being recorded: that one cannot be done again.
fn go_on(app: &AppHandle, part: Part, done: f64) -> bool {
    let state = state::get(app);
    while let Some((wait, told)) = note(&state, part, done) {
        if let Some(import) = told {
            emit(app, "import:progress", &import);
        }
        if !wait {
            return true;
        }
        thread::sleep(Duration::from_millis(200));
    }
    false
}

/// Whether to wait, and the progress if there is something new to show. None: stop.
fn note(state: &App, part: Part, done: f64) -> Option<(bool, Option<Import>)> {
    // Going on after a pause is a start like any other.
    let paused = lock(&state.import).as_ref().is_some_and(|i| i.paused);
    let open = if paused { state.begin_work().ok() } else { None };
    let wait = paused && open.is_none() || !matches!(*lock(&state.recording), Slot::Idle);
    let mut slot = lock(&state.import);
    let import = slot.as_mut().filter(|i| i.cancelled.is_none())?;
    Some((wait, advance(import, part, done, wait).then(|| import.clone())))
}

/// Tells whether the user would see a difference.
fn advance(import: &mut Import, part: Part, done: f64, paused: bool) -> bool {
    let i = part as usize;
    import.parts[i] = import.parts[i].max(done);
    // It ends when the slower half does.
    let fraction = import.parts[0].min(import.parts[1]);
    let changed = import.paused != paused || fraction - import.fraction >= 0.002 || (fraction == 1.0 && import.fraction < 1.0);
    if changed {
        (import.fraction, import.paused) = (fraction, paused);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use recap_core::store::Store;

    #[test]
    fn the_title_is_the_files_name_without_its_clutter() {
        let title = |name: &str| title(&Path::new("/x").join(name));
        assert_eq!(title("Standup_with  the_team.final.mp4").unwrap(), "Standup with the team.final");
        assert_eq!(title("Họp tuần 12/ghi âm.m4a").unwrap(), "ghi âm");
        assert_eq!(title(" - New Recording 7 -.m4a").unwrap(), "New Recording 7");
        assert_eq!(title("___.mp3"), None);
        assert_eq!(title(&"ệ".repeat(80)).unwrap().chars().count(), 80);
        assert_eq!(title(&"a ".repeat(100)).unwrap().chars().count(), 119);
    }

    #[test]
    fn quitting_waits_for_a_stuck_import_once_and_not_for_long() {
        let root = std::env::temp_dir().join(format!("recap-import-stuck-{}", std::process::id()));
        let app = App::new(Store::open(&root).unwrap(), root.clone(), ModelFolders { bundled: root.clone(), downloaded: root.clone() });
        let patience = Duration::from_millis(300);
        let took = || {
            let since = Instant::now();
            cancel_within(&app, patience);
            since.elapsed()
        };
        assert!(took() < patience, "nothing to wait for");
        // Stuck in a read: it never looks at the slot.
        drop(enter(&app).unwrap());
        assert!(running(&app));
        assert!((patience..patience * 5).contains(&took()));
        assert!(took() < patience / 2, "it had its time");
        // Nothing else keeps the app from ending.
        app.wait_until_saved();
        // The read came back after all: it gives up at the first chance.
        assert!(note(&app, Part::Sound, 0.0).is_none());
        // One that takes notice is not waited for any longer than it needs.
        release(&app);
        drop(enter(&app).unwrap());
        thread::scope(|s| {
            s.spawn(|| {
                while note(&app, Part::Sound, 0.0).is_some() {
                    thread::sleep(Duration::from_millis(5));
                }
                release(&app);
            });
            let since = Instant::now();
            cancel_within(&app, Duration::from_secs(20));
            assert!(since.elapsed() < Duration::from_secs(5) && !running(&app));
        });
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_import_and_an_update_wait_for_each_other() {
        let root = std::env::temp_dir().join(format!("recap-import-update-{}", std::process::id()));
        let app = App::new(Store::open(&root).unwrap(), root.clone(), ModelFolders { bundled: root.clone(), downloaded: root.clone() });
        let refused = |what: &str| {
            let reason = app.close_for_update().unwrap_or_default();
            assert!(reason.contains(what), "{what}: {reason}");
        };
        // While the file is looked at, long before there is a meeting.
        drop(enter(&app).unwrap());
        refused("being imported");
        assert!(enter(&app).is_err(), "one at a time");
        // While it waits for a recording, and between that and going on.
        *lock(&app.recording) = Slot::Starting;
        assert!(note(&app, Part::Sound, 0.1).unwrap().0);
        refused("being imported");
        *lock(&app.recording) = Slot::Idle;
        refused("being imported");
        assert!(!note(&app, Part::Sound, 0.1).unwrap().0);
        assert!(!lock(&app.import).as_ref().unwrap().paused);
        release(&app);

        *lock(&app.recording) = Slot::Starting;
        assert!(enter(&app).is_err() && lock(&app.import).is_none(), "not during a recording");
        *lock(&app.recording) = Slot::Idle;
        assert_eq!(app.close_for_update(), None);
        assert!(enter(&app).is_err() && lock(&app.import).is_none());
        // Cannot happen as long as an update waits for the import; it would stay paused.
        *lock(&app.import) = Some(Import { meeting_id: "a".into(), fraction: 0.0, paused: true, cancelled: None, parts: [0.0; 2] });
        assert!(note(&app, Part::Sound, 0.1).unwrap().0);
        app.reopen();
        assert!(!note(&app, Part::Sound, 0.1).unwrap().0);
        lock(&app.import).as_mut().unwrap().cancelled = Some(Instant::now());
        assert!(note(&app, Part::Sound, 0.1).is_none());
        fs::remove_dir_all(root).unwrap();
    }

    /// Whoever comes first wins, and never both.
    #[test]
    fn an_import_and_an_update_never_begin_together() {
        let root = std::env::temp_dir().join(format!("recap-import-race-{}", std::process::id()));
        let app = App::new(Store::open(&root).unwrap(), root.clone(), ModelFolders { bundled: root.clone(), downloaded: root.clone() });
        for _ in 0..500 {
            let start = std::sync::Barrier::new(2);
            let (closed, entered) = thread::scope(|s| {
                let work = s.spawn(|| {
                    start.wait();
                    enter(&app).is_ok()
                });
                start.wait();
                (app.close_for_update().is_none(), work.join().unwrap())
            });
            assert!(closed != entered, "closed {closed}, entered {entered}");
            release(&app);
            app.reopen();
        }
        fs::remove_dir_all(root).unwrap();
    }

    fn media(plays: bool, video: bool, bytes: u64, hours: f64) -> Media {
        Media { path: "/x".into(), bytes, video, duration: hours * 3600.0, plays }
    }

    #[test]
    fn the_disk_is_never_filled_up() {
        const GB: u64 = 1_000_000_000;
        assert_eq!(plan(&media(true, true, 5 * GB, 1.0), 7 * GB).unwrap(), Copying::Copy);
        // No room for the file itself, but for a smaller one.
        assert_eq!(plan(&media(true, true, 5 * GB, 1.0), 4 * GB).unwrap(), Copying::Convert);
        assert_eq!(plan(&media(false, true, 1, 1.0), 4 * GB).unwrap(), Copying::Convert);
        assert_eq!(plan(&media(false, false, 1, 1.0), 2 * GB).unwrap(), Copying::Convert);
        let error = plan(&media(true, true, 5 * GB, 3.0), 2 * GB).unwrap_err().to_string();
        assert_eq!(error, "There is not enough free disk space. This file needs about 3 GB.");
        // Not known: try.
        assert_eq!(plan(&media(true, true, 5 * GB, 1.0), 0).unwrap(), Copying::Copy);
    }

    #[test]
    fn progress_follows_the_slower_half_and_never_goes_back() {
        let mut import = Import { meeting_id: "a".into(), fraction: 0.0, paused: false, cancelled: None, parts: [0.0; 2] };
        assert!(!advance(&mut import, Part::Picture, 1.0, false));
        assert!(advance(&mut import, Part::Sound, 0.5, false));
        assert!(!advance(&mut import, Part::Sound, 0.501, false), "too little to show");
        assert!(advance(&mut import, Part::Sound, 0.4, true), "a pause is told at once");
        assert_eq!(serde_json::to_value(&import).unwrap(), json!({ "meetingId": "a", "fraction": 0.501, "paused": true }));
        assert!(!advance(&mut import, Part::Sound, 0.501, true));
        assert!(advance(&mut import, Part::Sound, 1.0, false));
        assert_eq!(import.fraction, 1.0);
    }
}

/// Files spoken by macOS and made by ffmpeg, from the file to the meeting.
#[cfg(all(test, target_os = "macos"))]
mod end_to_end {
    use super::*;
    use recap_core::model::Speaker;
    use recap_core::store::Store;
    use std::process::Command;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const TEXT: &str = "Good morning everyone. Please check the payment before the release. I will send the report to the customer on Friday.";

    struct Place {
        root: PathBuf,
        app: App,
    }

    impl Place {
        fn new(name: &str) -> Place {
            let root = std::env::temp_dir().join(format!("recap-import-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/models");
            let data = root.join("data");
            let app = App::new(Store::open(&data).unwrap(), data, ModelFolders { bundled: models, downloaded: root.join("none") });
            let said = Command::new("say").args(["-v", "Samantha", "-o"]).arg(root.join("said.aiff")).arg(TEXT).status().unwrap();
            assert!(said.success());
            Place { root, app }
        }

        /// `args` go between the inputs, the voice being the last one, and the output.
        fn make(&self, name: &str, before: &str, args: &str) -> PathBuf {
            let path = self.root.join(name);
            let made = Command::new("ffmpeg").args(["-nostdin", "-v", "error", "-y"]).args(before.split_whitespace()).arg("-i").arg(self.root.join("said.aiff"))
                .args(args.split_whitespace()).arg(&path).status().unwrap();
            assert!(made.success(), "{name}");
            path
        }

        fn import(&self, path: &Path) -> Result<(Meeting, Vec<Segment>)> {
            let work = prepare(&self.app, path, languages::find("en")?)?;
            let (heard, playable) = (Mutex::new(Vec::new()), AtomicUsize::new(0));
            let result = super::work(&work, &Tell {
                go_on: &|_, done| {
                    assert!((0.0..=1.0).contains(&done));
                    true
                },
                segment: &|s| lock(&heard).push(s),
                playable: &|| {
                    assert!(whole(&work.media, &work.dir).is_file());
                    playable.fetch_add(1, Ordering::SeqCst);
                },
            });
            let meeting = self.app.store.get(&work.id)?;
            assert!(result.is_err() || playable.into_inner() == usize::from(work.copying != Copying::Cloned));
            result.map(|_| (meeting, heard.into_inner().unwrap()))
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    const SLIDES: &str = "-f lavfi -i color=white:s=640x360:r=25:d=16,drawbox=0:0:200:ih:black:fill:enable='lt(t,8)',drawbox=400:0:200:ih:black:fill:enable='gte(t,8)'";

    #[test]
    fn every_kind_of_file_becomes_a_meeting_and_stays_as_it_was() {
        let place = Place::new("kinds");
        for (name, before, args) in [
            ("Voice_memo 1.m4a", "", "-c:a aac"),
            ("stereo.mp3", "", "-ac 2 -ar 44100"),
            ("cd.wav", "", "-ac 2 -ar 44100"),
            ("raw.aac", "", "-ac 2 -ar 48000"),
            ("zoom.mp4", SLIDES, "-pix_fmt yuv420p -c:v h264 -c:a aac -ac 2 -ar 48000 -metadata creation_time=2025-03-04T05:06:07Z"),
            ("phone.mov", SLIDES, "-pix_fmt yuv420p -c:v h264 -c:a aac -ar 44100"),
            ("old.avi", SLIDES, "-pix_fmt yuv420p -c:v mjpeg -c:a pcm_s16le"),
        ] {
            let path = place.make(name, before, args);
            let original = fs::read(&path).unwrap();
            let (meeting, heard) = place.import(&path).unwrap_or_else(|e| panic!("{name}: {e:#}"));
            let said: String = heard.iter().map(|s| s.text.to_lowercase() + " ").collect();
            assert!(["check the payment", "report to the customer"].iter().all(|p| said.contains(p)), "{name}: {said}");
            assert!(heard.iter().all(|s| s.speaker == Speaker::Unknown), "{name}");

            let video = !before.is_empty();
            assert_eq!((meeting.has_video, meeting.has_audio), (video, !video), "{name}");
            assert_eq!(meeting.media_kind, if video { MediaKind::Video } else { MediaKind::Audio });
            assert_eq!(meeting.status, MeetingStatus::Transcribing);
            let dir = place.app.store.dir(&meeting.id).unwrap();
            let shots = fs::read_dir(dir.join("shots")).map_or(0, |d| d.count());
            assert!(if video { (2..=3).contains(&shots) } else { shots == 0 }, "{name}: {shots} screenshots");
            assert!(fs::read_dir(&dir).unwrap().flatten().all(|f| !f.file_name().to_string_lossy().contains(".part")), "{name}");
            // What the app plays is whole, and it is not the user's file.
            let copy = Media::open(&dir.join(if video { "video.mp4" } else { "audio.m4a" })).unwrap();
            assert!(copy.plays && (copy.duration - meeting.duration_sec).abs() < 0.3, "{name}: {copy:?}");
            fs::remove_dir_all(dir).unwrap();
            assert!(fs::read(&path).unwrap() == original, "{name}");
            if name == "zoom.mp4" {
                assert!(DateTime::parse_from_rfc3339(&meeting.started_at).unwrap() == DateTime::parse_from_rfc3339("2025-03-04T05:06:07Z").unwrap());
            }
            if name == "Voice_memo 1.m4a" {
                assert_eq!(meeting.title, "Voice memo 1");
            }
        }
    }

    #[test]
    fn what_cannot_be_imported_is_said_and_leaves_no_meeting() {
        let place = Place::new("refused");
        let silent = place.make("silent.mp4", SLIDES, "-map 0:v -c:v h264");
        let cut = place.make("cut.mp4", SLIDES, "-pix_fmt yuv420p -c:v h264 -c:a aac");
        let bytes = fs::read(&cut).unwrap();
        fs::write(&cut, &bytes[..bytes.len() / 2]).unwrap();
        fs::write(place.root.join("text.mp3"), "not a sound").unwrap();
        for (path, reason) in [(silent, "has no sound"), (cut, "cannot be opened"), (place.root.join("text.mp3"), "cannot be opened")] {
            let error = place.import(&path).unwrap_err().to_string();
            assert!(error.contains(reason), "{error}");
        }
        assert!(place.app.store.list().unwrap().is_empty());
    }

    #[test]
    fn it_stops_when_asked_and_when_one_half_fails() {
        let place = Place::new("stop");
        let path = place.make("long.avi", "-f lavfi -i testsrc2=s=1280x720:r=25:d=120", "-c:v mjpeg -c:a pcm_s16le");
        let quiet = |_: Segment| {};
        for after in [1, 5, 40] {
            let work = prepare(&place.app, &path, languages::find("en").unwrap()).unwrap();
            let calls = AtomicUsize::new(0);
            let since = std::time::Instant::now();
            // An error or not: what is there is thrown away.
            let _ = super::work(&work, &Tell { go_on: &|_, _| calls.fetch_add(1, Ordering::SeqCst) < after, segment: &quiet, playable: &|| {} });
            assert!(since.elapsed() < Duration::from_secs(10), "{:?}", since.elapsed());
            fs::remove_dir_all(&work.dir).unwrap();
        }
        // The copy cannot be written: the sound does not go on alone, and the reason is the real one.
        let mut work = prepare(&place.app, &path, languages::find("en").unwrap()).unwrap();
        work.copying = Copying::Copy;
        fs::write(part(&work.media, &work.dir), "in the way").unwrap();
        let error = super::work(&work, &Tell { go_on: &|_, _| true, segment: &quiet, playable: &|| {} }).unwrap_err();
        assert!(error.to_string().starts_with("Could not copy the file"), "{error:#}");
    }

    #[test]
    fn waiting_for_a_recording_is_not_time_spent_on_the_transcript() {
        let place = Place::new("took");
        let path = place.make("short.wav", "", "");
        let work = prepare(&place.app, &path, languages::find("en").unwrap()).unwrap();
        let (since, waited) = (std::time::Instant::now(), AtomicUsize::new(0));
        let go_on = |part, _| {
            if matches!(part, Part::Sound) && waited.fetch_add(1, Ordering::SeqCst) == 0 {
                thread::sleep(Duration::from_secs(3));
            }
            true
        };
        let heard = super::work(&work, &Tell { go_on: &go_on, segment: &|_| {}, playable: &|| {} }).unwrap();
        assert!(heard.took > 0.0 && heard.took < since.elapsed().as_secs_f64() - 2.9, "{heard:?}");
    }

    /// `IMPORT=/a/file cargo test --release a_file_of_your_own -- --ignored --nocapture` under `/usr/bin/time -l`.
    #[test]
    #[ignore = "needs IMPORT"]
    fn a_file_of_your_own() {
        let place = Place::new("own");
        let since = std::time::Instant::now();
        let (meeting, heard) = place.import(Path::new(&std::env::var_os("IMPORT").unwrap())).unwrap();
        println!("{:.0} s of {:?} in {:.1} s, {} sentences", meeting.duration_sec, meeting.media_kind, since.elapsed().as_secs_f64(), heard.len());
    }
}
