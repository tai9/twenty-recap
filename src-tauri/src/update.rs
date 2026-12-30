//! Finds a newer version on GitHub and puts it in place of this one. Only ever installs on the user's click, and never
//! while something is being recorded or written.
use crate::applog::{note, report};
use crate::os;
use crate::state::{self, App, Slot, emit, lock};
use anyhow::{Result, anyhow, bail};
use recap_lang::{Lang, tr, trf};
use serde::Serialize;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use tauri::AppHandle;
use tauri_plugin_updater::{Error, Update, UpdaterExt};

const DOWNLOAD_PAGE: &str = "https://github.com/tai9/twenty-recap/releases/latest";

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const HOUR: Duration = Duration::from_secs(60 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Step {
    Check,
    Download,
    Install,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Reason {
    Offline,
    Signature,
    /// Running from the disk image or another place that cannot be written to.
    Location,
    /// The new version did not get in place, and the old one could not be put back: it is here.
    Displaced(PathBuf),
    Other,
}

impl Reason {
    fn name(&self) -> &'static str {
        match self {
            Reason::Offline => "offline",
            Reason::Signature => "signature",
            Reason::Location => "location",
            Reason::Displaced(_) | Reason::Other => "other",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Release {
    version: String,
    notes: Option<String>,
    notes_vi: Option<String>,
}

impl Release {
    fn of(update: &Update) -> Self {
        let notes_vi = update.raw_json.get("notes_vi").and_then(|n| n.as_str()).map(String::from);
        Release { version: update.version.clone(), notes: update.body.clone(), notes_vi }
    }

    /// In the language of the interface; in English when there is no other.
    fn notes(&self) -> Option<String> {
        self.notes_in(recap_lang::get())
    }

    fn notes_in(&self, language: Lang) -> Option<String> {
        let vietnamese = self.notes_vi.as_ref().filter(|_| language == Lang::Vi);
        vietnamese.or(self.notes.as_ref()).filter(|n| !n.trim().is_empty()).cloned()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Phase {
    #[default]
    Idle,
    Checking,
    Available(Release),
    Downloading { release: Release, received: u64, total: Option<u64> },
    Ready(Release),
    Installing(Release),
    Failed { step: Step, reason: Reason, release: Option<Release> },
}

/// What a click on "install" leads to.
#[derive(Debug, PartialEq)]
enum Next {
    Download,
    Install,
}

impl Phase {
    /// Nothing is going on that a check would disturb, and nothing is waiting to be installed.
    fn may_check(&self) -> bool {
        matches!(self, Phase::Idle | Phase::Available(_) | Phase::Failed { .. })
    }

    /// Takes in what a check found. `quiet`: nobody asked for it, so a failure is not shown.
    fn checked(&mut self, found: Result<Option<Release>, Reason>, quiet: bool) {
        // A quiet check does not show itself, so a click may have come in between.
        if !(self.may_check() || !quiet && *self == Phase::Checking) {
            return;
        }
        *self = match found {
            Ok(Some(release)) => Phase::Available(release),
            Ok(None) => Phase::Idle,
            Err(_) if quiet => return,
            Err(reason) => Phase::Failed { step: Step::Check, reason, release: None },
        };
    }

    /// Starts on a click; the phase says so at once, so that a second click does nothing.
    fn install(&mut self) -> Result<Next> {
        match std::mem::take(self) {
            Phase::Available(release) | Phase::Failed { release: Some(release), .. } => {
                *self = Phase::Downloading { release, received: 0, total: None };
                Ok(Next::Download)
            }
            Phase::Ready(release) => {
                *self = Phase::Ready(release);
                Ok(Next::Install)
            }
            other => {
                let running = matches!(other, Phase::Checking | Phase::Downloading { .. } | Phase::Installing(_));
                *self = other;
                if running {
                    bail!(tr!("The update is already being worked on.", "Bản cập nhật đang được xử lý rồi."));
                }
                bail!(tr!("There is no update to install.", "Không có bản cập nhật nào để cài."))
            }
        }
    }

    fn release(&self) -> Option<&Release> {
        match self {
            Phase::Idle | Phase::Checking => None,
            Phase::Available(r) | Phase::Ready(r) | Phase::Installing(r) | Phase::Downloading { release: r, .. } => Some(r),
            Phase::Failed { release, .. } => release.as_ref(),
        }
    }

    fn fail(&mut self, step: Step, reason: Reason) {
        let release = self.release().cloned();
        *self = Phase::Failed { step, reason, release };
    }
}

fn message(step: Step, reason: &Reason) -> String {
    match (step, reason) {
        (_, Reason::Displaced(path)) => {
            let path = path.display();
            trf!(
                "The update could not be installed, and the app was moved to {path}. Download the new version and install it again. Your meetings are safe.",
                "Không cài được bản cập nhật và ứng dụng đã bị chuyển tới {path}. Hãy tải bản mới về và cài lại. Các buổi họp của bạn vẫn an toàn."
            )
        }
        (_, Reason::Location) => tr!(
            "Twenty Recap cannot be updated where it is now. Quit it, drag it to the Applications folder, open it from there and try again.",
            "Không cập nhật được Twenty Recap ở vị trí hiện tại. Hãy thoát ứng dụng, kéo vào thư mục Ứng dụng (Applications), mở từ đó rồi thử lại."
        )
        .into(),
        (_, Reason::Signature) => tr!(
            "The update that was downloaded is not genuine or is damaged, so it was not installed. The version you have still works.",
            "Bản cập nhật vừa tải không đúng bản gốc hoặc bị hỏng nên không được cài. Phiên bản bạn đang dùng vẫn chạy bình thường."
        )
        .into(),
        (Step::Check, Reason::Offline) => tr!(
            "Could not look for updates. Check your internet connection and try again.",
            "Không kiểm tra được bản cập nhật. Hãy kiểm tra kết nối mạng rồi thử lại."
        )
        .into(),
        (Step::Check, _) => tr!("Could not look for updates. Try again later.", "Không kiểm tra được bản cập nhật. Hãy thử lại sau.").into(),
        (_, Reason::Offline) => tr!(
            "The update was not downloaded completely. Check your internet connection and try again.",
            "Chưa tải xong bản cập nhật. Hãy kiểm tra kết nối mạng rồi thử lại."
        )
        .into(),
        (Step::Download, _) => tr!("Could not download the update. Try again later.", "Không tải được bản cập nhật. Hãy thử lại sau.").into(),
        (Step::Install, _) => tr!(
            "Could not install the update. The version you have still works. You can also download the new one and install it yourself.",
            "Không cài được bản cập nhật. Phiên bản bạn đang dùng vẫn chạy bình thường. Bạn cũng có thể tự tải bản mới về cài."
        )
        .into(),
    }
}

/// `UpdateState` of src/api/types.ts.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Shown {
    Idle,
    Checking,
    Available { version: String, notes: Option<String> },
    Downloading { version: String, received: u64, total: Option<u64> },
    Ready { version: String, notes: Option<String> },
    Installing { version: String },
    Error { step: Step, reason: &'static str, message: String, version: Option<String> },
}

/// The words are chosen here, so that they follow a change of language.
impl From<&Phase> for Shown {
    fn from(phase: &Phase) -> Self {
        match phase {
            Phase::Idle => Shown::Idle,
            Phase::Checking => Shown::Checking,
            Phase::Available(r) => Shown::Available { version: r.version.clone(), notes: r.notes() },
            Phase::Downloading { release, received, total } => {
                Shown::Downloading { version: release.version.clone(), received: *received, total: *total }
            }
            Phase::Ready(r) => Shown::Ready { version: r.version.clone(), notes: r.notes() },
            Phase::Installing(r) => Shown::Installing { version: r.version.clone() },
            Phase::Failed { step, reason, release } => Shown::Error {
                step: *step,
                reason: reason.name(),
                message: message(*step, reason),
                version: release.as_ref().map(|r| r.version.clone()),
            },
        }
    }
}

/// `UpdateInfo` of src/api/types.ts.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    current_version: String,
    checked_at: Option<String>,
    state: Shown,
}

#[derive(Default)]
struct Inner {
    phase: Phase,
    /// The last check that got an answer.
    checked_at: Option<String>,
    /// What the phase talks about, to download it.
    update: Option<Update>,
    /// The downloaded and verified file, while the phase is `Ready` or `Installing`.
    file: Option<Vec<u8>>,
}

#[derive(Default)]
pub struct Updates {
    inner: Mutex<Inner>,
    /// One conversation with the server at a time.
    asking: tauri::async_runtime::Mutex<()>,
    /// The new version is in place and is to be opened when this one has ended.
    installed: AtomicBool,
}

pub fn info(app: &AppHandle) -> Info {
    let state = state::get(app);
    let inner = lock(&state.updates.inner);
    Info {
        current_version: app.package_info().version.to_string(),
        checked_at: inner.checked_at.clone(),
        state: Shown::from(&inner.phase),
    }
}

/// Also after a change of language.
pub fn show(app: &AppHandle) {
    emit(app, "update:changed", info(app));
}

fn change<T>(app: &AppHandle, change: impl FnOnce(&mut Inner) -> T) -> T {
    let result = change(&mut lock(&state::get(app).updates.inner));
    show(app);
    result
}

fn reason(step: Step, error: &Error) -> Reason {
    match error {
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::SignedVersionMismatch { .. }
        | Error::MissingSignedVersion => Reason::Signature,
        // A download that breaks off counts as undecodable; an answer that is not what was asked for does too.
        Error::Reqwest(e) if step == Step::Download || !e.is_decode() => Reason::Offline,
        Error::TempDirNotOnSameMountPoint => Reason::Location,
        Error::Io(e) if e.kind() == ErrorKind::ReadOnlyFilesystem => Reason::Location,
        Error::PreviousAppNotRestored(path) => Reason::Displaced(path.clone()),
        _ => Reason::Other,
    }
}

fn failed(step: Step, error: &Error) -> Reason {
    let reason = reason(step, error);
    let what = match step {
        Step::Check => "update check",
        Step::Download => "update download",
        Step::Install => "update install",
    };
    report(what, error);
    note(&format!("{what}: {}", reason.name()));
    reason
}

/// Asks the server. `quiet` checks run by themselves: they show nothing but a new version.
pub async fn check(app: &AppHandle, quiet: bool) -> Info {
    let state = state::get(app);
    let started = {
        let mut inner = lock(&state.updates.inner);
        let may = inner.phase.may_check();
        if may && !quiet {
            inner.phase = Phase::Checking;
        }
        may
    };
    if !started {
        return info(app);
    }
    if !quiet {
        show(app);
    }
    let _asking = state.updates.asking.lock().await;
    let found = async { app.updater_builder().timeout(Duration::from_secs(30)).build()?.check().await }.await;
    let found = found.map_err(|e| failed(Step::Check, &e));
    change(app, |inner| {
        if found.is_ok() {
            inner.checked_at = Some(chrono::Local::now().to_rfc3339());
        }
        inner.phase.checked(found.as_ref().map(|u| u.as_ref().map(Release::of)).map_err(Clone::clone), quiet);
        if let (Phase::Available(_), Ok(Some(update))) = (&inner.phase, found) {
            inner.update = Some(update);
        }
    });
    info(app)
}

#[cfg(not(target_os = "macos"))]
fn replaceable(_program: &Path) -> bool {
    true
}

/// Whether the running app can be replaced where it is. The updater would find out only after the download.
#[cfg(target_os = "macos")]
fn replaceable(program: &Path) -> bool {
    bundle(program).is_some_and(|bundle| !os::read_only(bundle))
}

/// Downloads the update if that is still to be done, installs it and starts the new version. Fails only when it cannot
/// begin or has to wait; any other trouble is in the state.
pub async fn install(app: &AppHandle) -> Result<()> {
    if change(app, |inner| inner.phase.install())? == Next::Download && !download(app).await {
        return Ok(());
    }
    // From here on nothing new can start, unless the installation fails.
    if let Some(wait) = state::get(app).close_for_update() {
        bail!(wait);
    }
    let taken = change(app, |inner| {
        let release = inner.phase.release().cloned().unwrap_or_default();
        // Not there when a second click got here first.
        let taken = inner.update.clone().zip(inner.file.take());
        if taken.is_some() {
            inner.phase = Phase::Installing(release);
        }
        taken
    });
    let Some((update, file)) = taken else { return Ok(()) };
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        // Lets the window say what is happening before it goes away.
        thread::sleep(Duration::from_millis(400));
        // Work that ended just before leaves its last files in this time.
        state::get(&app).wait_until_saved();
        // On Windows the installer takes over here and this does not return.
        match update.install(file) {
            Ok(()) => {
                state::get(&app).updates.installed.store(true, Ordering::SeqCst);
                app.exit(0);
            }
            Err(e) => {
                let reason = failed(Step::Install, &e);
                state::get(&app).reopen();
                change(&app, |inner| inner.phase.fail(Step::Install, reason));
            }
        }
    })
    .await
    .map_err(|e| anyhow!(trf!("Something went wrong in the app: {e}", "Lỗi trong ứng dụng: {e}")))
}

/// The last thing this version does. Tauri's own restart would leave the new one behind the other windows, where the
/// user, who has just clicked, does not see it.
#[cfg(target_os = "macos")]
pub fn open_new_version(app: &AppHandle) {
    if !state::get(app).updates.installed.load(Ordering::SeqCst) {
        return;
    }
    // Lets go of the lock that allows one running app only.
    app.cleanup_before_exit();
    if let Some(bundle) = std::env::current_exe().ok().as_deref().and_then(bundle)
        && let Err(e) = std::process::Command::new("/usr/bin/open").arg("-n").arg(bundle).status()
    {
        report("open the new version", e);
    }
}

/// …/Twenty Recap.app/Contents/MacOS/twenty-recap. None for a developer's build, which has no bundle.
#[cfg(target_os = "macos")]
fn bundle(program: &Path) -> Option<&Path> {
    program.ancestors().nth(3).filter(|b| b.extension().is_some_and(|e| e == "app"))
}

/// Whether the file is there now.
async fn download(app: &AppHandle) -> bool {
    let fail = |step, reason| change(app, |inner| inner.phase.fail(step, reason));
    if !std::env::current_exe().is_ok_and(|program| replaceable(&program)) {
        fail(Step::Install, Reason::Location);
        return false;
    }
    let state = state::get(app);
    let _asking = state.updates.asking.lock().await;
    let Some(update) = lock(&state.updates.inner).update.clone() else {
        fail(Step::Download, Reason::Other);
        return false;
    };
    let mut shown = Instant::now();
    let on_chunk = |bytes: usize, size: Option<u64>| {
        if let Phase::Downloading { received, total, .. } = &mut lock(&state.updates.inner).phase {
            *received += bytes as u64;
            *total = size;
        }
        if shown.elapsed() >= Duration::from_millis(100) {
            shown = Instant::now();
            show(app);
        }
    };
    // Verifies the signature and the version it was made for.
    match update.download(on_chunk, || {}).await {
        Ok(file) => {
            change(app, |inner| {
                let release = inner.phase.release().cloned().unwrap_or_default();
                inner.phase = Phase::Ready(release);
                inner.file = Some(file);
            });
            true
        }
        Err(e) => {
            fail(Step::Download, failed(Step::Download, &e));
            false
        }
    }
}

pub fn open_download_page() -> Result<()> {
    os::open_url(DOWNLOAD_PAGE)
}

/// Whether the app should look by itself now. The times are how long ago it last tried and last got an answer.
fn due(allowed: bool, tried: Option<Duration>, answered: Option<Duration>) -> bool {
    allowed && tried.is_none_or(|t| t >= HOUR) && answered.is_none_or(|t| t >= DAY)
}

/// Looks for a new version shortly after the start and then once a day, unless the user turned that off.
pub fn spawn(app: AppHandle) {
    // A developer's build is not to be replaced.
    if cfg!(debug_assertions) {
        return;
    }
    thread::spawn(move || {
        // The wall clock: a monotonic one may stand still while the computer sleeps.
        let now = || std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap_or_default();
        let (mut tried, mut answered) = (None, None);
        thread::sleep(Duration::from_secs(10));
        loop {
            let since = |at: Option<Duration>| at.map(|at| now().saturating_sub(at));
            // Settings that cannot be read may hold a "no".
            let allowed = state::get(&app).store.read_settings().is_ok_and(|s| s.auto_update);
            if due(allowed, since(tried), since(answered)) {
                tried = Some(now());
                let before = info(&app).checked_at;
                if tauri::async_runtime::block_on(check(&app, true)).checked_at != before {
                    answered = tried;
                }
            }
            thread::sleep(Duration::from_secs(60));
        }
    });
}

/// What an update has to wait for, as a text for the user.
pub fn busy(state: &App) -> Option<&'static str> {
    // In the order the work of a meeting moves on, so that nothing slips through between two looks.
    if !matches!(*lock(&state.recording), Slot::Idle) {
        return Some(tr!(
            "A meeting is being recorded. Install the update when the recording has ended.",
            "Đang ghi một buổi họp. Hãy cài bản cập nhật sau khi ghi xong."
        ));
    }
    if *lock(&state.transcribing) > 0 {
        return Some(tr!(
            "A meeting is still being transcribed or saved. Install the update when that is done.",
            "Đang chép lời hoặc lưu một buổi họp. Hãy cài bản cập nhật sau khi xong."
        ));
    }
    if state.claude_running() {
        return Some(tr!(
            "Claude is still writing. Install the update when it is done.",
            "Claude đang viết. Hãy cài bản cập nhật sau khi xong."
        ));
    }
    if state.languages.running() {
        return Some(tr!(
            "A language is being downloaded. Install the update when that is done.",
            "Đang tải một ngôn ngữ. Hãy cài bản cập nhật sau khi tải xong."
        ));
    }
    if lock(&state.setup).working() {
        return Some(tr!(
            "Claude Code is being set up. Install the update when that is done.",
            "Đang cài đặt Claude Code. Hãy cài bản cập nhật sau khi xong."
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn release() -> Release {
        Release { version: "0.4.0".into(), notes: Some("New".into()), notes_vi: Some("Mới".into()) }
    }

    fn shown(phase: &Phase) -> Value {
        serde_json::to_value(Shown::from(phase)).unwrap()
    }

    #[test]
    fn a_click_downloads_once_and_a_second_one_installs() {
        let mut phase = Phase::Available(release());
        assert_eq!(phase.install().unwrap(), Next::Download);
        assert_eq!(shown(&phase), json!({ "kind": "downloading", "version": "0.4.0", "received": 0, "total": null }));
        assert!(phase.install().is_err(), "already downloading");
        phase = Phase::Ready(release());
        assert_eq!(phase.install().unwrap(), Next::Install);
        assert_eq!(phase, Phase::Ready(release()), "still there if the app turns out to be busy");
        for mut nothing in [Phase::Idle, Phase::Checking, Phase::Installing(release())] {
            let before = nothing.clone();
            assert!(nothing.install().is_err());
            assert_eq!(nothing, before);
        }
    }

    #[test]
    fn a_failed_update_can_be_tried_again_but_a_failed_check_has_nothing_to_install() {
        let mut phase = Phase::Downloading { release: release(), received: 5, total: Some(9) };
        phase.fail(Step::Download, Reason::Offline);
        assert_eq!(shown(&phase)["version"], "0.4.0");
        assert_eq!(phase.install().unwrap(), Next::Download);
        let mut phase = Phase::Checking;
        phase.checked(Err(Reason::Offline), false);
        let error = shown(&phase);
        assert_eq!((&error["kind"], &error["step"], &error["reason"], &error["version"]), (&json!("error"), &json!("check"), &json!("offline"), &Value::Null));
        assert!(phase.install().is_err());
        assert!(phase.may_check());
    }

    #[test]
    fn a_check_nobody_asked_for_shows_only_a_new_version() {
        for before in [Phase::Idle, Phase::Available(release())] {
            let mut phase = before.clone();
            phase.checked(Err(Reason::Offline), true);
            assert_eq!(phase, before);
        }
        let mut phase = Phase::Idle;
        phase.checked(Ok(Some(release())), true);
        assert_eq!(phase, Phase::Available(release()));
        // The user got further while it was asking.
        for busy in [Phase::Checking, Phase::Ready(release()), Phase::Installing(release())] {
            let mut phase = busy.clone();
            phase.checked(Ok(None), true);
            assert_eq!(phase, busy);
        }
        phase = Phase::Checking;
        phase.checked(Ok(None), false);
        assert_eq!(phase, Phase::Idle);
    }

    /// Does not switch the language, which other tests in this process read.
    #[test]
    fn notes_are_in_the_language_of_the_interface() {
        assert_eq!(release().notes_in(Lang::Vi).as_deref(), Some("Mới"));
        assert_eq!(release().notes_in(Lang::En).as_deref(), Some("New"));
        let only_english = Release { notes_vi: None, ..release() };
        assert_eq!(only_english.notes_in(Lang::Vi).as_deref(), Some("New"));
        assert_eq!(Release { notes: Some(" ".into()), ..only_english }.notes_in(Lang::En), None);
    }

    #[test]
    fn errors_are_sorted_into_the_reasons_the_ui_knows() {
        let io = |kind: ErrorKind| Error::Io(kind.into());
        let mismatch = Error::SignedVersionMismatch { signed: "0.1.0".into(), announced: "9.0.0".into() };
        assert_eq!(reason(Step::Download, &mismatch), Reason::Signature);
        assert_eq!(reason(Step::Download, &Error::MissingSignedVersion), Reason::Signature);
        assert_eq!(reason(Step::Install, &io(ErrorKind::ReadOnlyFilesystem)), Reason::Location);
        assert_eq!(reason(Step::Install, &io(ErrorKind::PermissionDenied)), Reason::Other);
        assert_eq!(reason(Step::Check, &Error::ReleaseNotFound), Reason::Other);
        let lost = reason(Step::Install, &Error::PreviousAppNotRestored("/x/old.app".into()));
        assert_eq!(lost.name(), "other");
        assert!(message(Step::Install, &lost).contains("/x/old.app"));
    }

    #[test]
    fn looks_once_a_day_and_an_hour_after_a_failure() {
        assert!(due(true, None, None));
        assert!(!due(false, None, None), "turned off");
        assert!(!due(true, Some(HOUR), Some(HOUR)));
        assert!(due(true, Some(DAY), Some(DAY)));
        assert!(!due(true, Some(HOUR / 2), None));
        assert!(due(true, Some(HOUR), None));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn only_an_app_bundle_on_a_writable_disk_is_replaced() {
        let root = std::env::temp_dir().join(format!("recap-bundle-{}", std::process::id()));
        let program = root.join("X.app/Contents/MacOS/x");
        std::fs::create_dir_all(&program).unwrap();
        assert!(replaceable(&program));
        assert!(!replaceable(&root.join("target/debug/x")), "a build folder");
        assert!(!replaceable(Path::new("/System/Applications/Calculator.app/Contents/MacOS/Calculator")));
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The window may only use the commands above: the plugin's own ones would take any address.
    #[test]
    fn the_window_cannot_reach_the_updater_and_the_shipped_one_asks_github_only() {
        assert!(!include_str!("../capabilities/default.json").contains("updater"));
        let config: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let updater = &config["plugins"]["updater"];
        assert_eq!(updater["endpoints"], json!([format!("{DOWNLOAD_PAGE}/download/latest.json")]));
        assert_eq!(updater["requireSignedVersion"], true);
        assert!(updater.as_object().unwrap().keys().all(|k| !k.starts_with("dangerous") && k != "allowDowngrades"));
    }
}
