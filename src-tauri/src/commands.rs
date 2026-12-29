//! The commands of src/api/index.ts. All run off the main thread; errors are Vietnamese text for the user.
use crate::logic::{is_processing, open_with_fallback};
use crate::state::{self, lock};
use crate::{chat, files, jobs, recording, watch};
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use recap_capture::{Display, Kind, Permission};
use recap_claude::ClaudeState;
use recap_core::model::{ChatStep, Meeting, MeetingDetail, Settings};
use serde::Serialize;
use std::path::Path;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

type Reply<T> = Result<T, String>;

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Reply<T> {
    match tauri::async_runtime::spawn_blocking(f).await {
        Ok(result) => result.map_err(|e| format!("{e:#}")),
        Err(e) => Err(format!("Lỗi trong ứng dụng: {e}")),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatus {
    screen: Permission,
    mic: Permission,
    claude: ClaudeState,
    displays: Vec<Display>,
    active_meeting_id: Option<String>,
    free_disk_bytes: u64,
}

#[cfg(unix)]
fn free_bytes(path: &Path) -> u64 {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else { return 0 };
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut s) } != 0 {
        return 0;
    }
    s.f_bavail as u64 * s.f_frsize as u64
}

#[cfg(not(unix))]
fn free_bytes(_path: &Path) -> u64 {
    0
}

fn open(args: &[&std::ffi::OsStr]) -> Result<()> {
    let status = std::process::Command::new("open").args(args).status().context("Không mở được")?;
    if !status.success() {
        bail!("Không mở được.");
    }
    Ok(())
}

#[tauri::command]
pub async fn get_status(app: AppHandle) -> Reply<AppStatus> {
    blocking(move || {
        let state = state::get(&app);
        Ok(AppStatus {
            screen: recap_capture::permission(Kind::Screen),
            mic: recap_capture::permission(Kind::Mic),
            claude: recap_claude::state(),
            displays: recap_capture::displays().unwrap_or_else(|e| {
                eprintln!("displays: {e:#}");
                Vec::new()
            }),
            active_meeting_id: recording::active_id(&state),
            free_disk_bytes: free_bytes(&state.data_dir),
        })
    })
    .await
}

#[tauri::command]
pub async fn request_permission(kind: Kind) -> Reply<Permission> {
    blocking(move || Ok(recap_capture::request_permission(kind))).await
}

#[tauri::command]
pub async fn open_privacy_settings(kind: Kind) -> Reply<()> {
    let pane = match kind {
        Kind::Screen => "Privacy_ScreenCapture",
        Kind::Mic => "Privacy_Microphone",
    };
    let url = format!("x-apple.systempreferences:com.apple.preference.security?{pane}");
    blocking(move || open(&[url.as_ref()])).await
}

#[tauri::command]
pub async fn start_recording(app: AppHandle, display_id: Option<u32>) -> Reply<Meeting> {
    blocking(move || recording::start(&app, display_id)).await
}

#[tauri::command]
pub async fn stop_recording(app: AppHandle) -> Reply<Meeting> {
    blocking(move || recording::stop(&app, None)).await
}

#[tauri::command]
pub async fn discard_recording(app: AppHandle) -> Reply<()> {
    blocking(move || recording::discard(&app)).await
}

#[tauri::command]
pub async fn list_meetings(app: AppHandle) -> Reply<Vec<Meeting>> {
    blocking(move || state::get(&app).store.list().context("Không đọc được danh sách buổi họp")).await
}

/// A meeting as the UI shows it, including the chat turn in progress.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    #[serde(flatten)]
    meeting: MeetingDetail,
    chat_requests: Vec<recap_claude::Request>,
    chat_steps: Vec<ChatStep>,
    chat_text: String,
}

#[tauri::command]
pub async fn get_meeting(app: AppHandle, id: String) -> Reply<Detail> {
    blocking(move || {
        let state = state::get(&app);
        if !state.busy(&id) && !is_processing(state.store.get(&id).context("Không đọc được buổi họp")?.status) {
            // The title may have changed in Claude Desktop while this meeting was not being watched.
            state.refresh(&app, &id, false)?;
        }
        watch::watch(&state, &id);
        let meeting = state.store.detail(&id, state.busy(&id)).context("Không đọc được buổi họp")?;
        let (chat_requests, chat_steps, chat_text) = lock(&state.live)
            .get(&id)
            .map(|l| (l.requests.clone(), l.steps.clone(), l.text.clone()))
            .unwrap_or_default();
        Ok(Detail { meeting, chat_requests, chat_steps, chat_text })
    })
    .await
}

#[tauri::command]
pub async fn rename_meeting(app: AppHandle, id: String, title: String) -> Reply<Meeting> {
    blocking(move || state::get(&app).rename(&app, &id, &title)).await
}

#[tauri::command]
pub async fn delete_meeting(app: AppHandle, id: String) -> Reply<()> {
    blocking(move || {
        let state = state::get(&app);
        if recording::active_id(&state).as_deref() == Some(id.as_str()) {
            return Err(anyhow!("Buổi này đang được ghi."));
        }
        let status = state.store.get(&id).context("Không đọc được buổi họp")?.status;
        if state.busy(&id) || (is_processing(status) && *lock(&state.transcribing) > 0) {
            bail!("Buổi này đang được xử lý, hãy đợi xong rồi xoá.");
        }
        state::trash(&state.store.dir(&id)?)
    })
    .await
}

#[tauri::command]
pub async fn reveal_meeting(app: AppHandle, id: String) -> Reply<()> {
    blocking(move || {
        let dir = state::get(&app).store.dir(&id)?;
        open(&["-R".as_ref(), dir.as_os_str()])
    })
    .await
}

#[tauri::command]
pub async fn run_recap(app: AppHandle, id: String) -> Reply<()> {
    blocking(move || jobs::run_recap(&app, &id)).await
}

#[tauri::command]
pub async fn send_chat(app: AppHandle, id: String, text: String, options: chat::Options) -> Reply<()> {
    blocking(move || chat::send(&app, &id, text, options)).await
}

#[tauri::command]
pub async fn answer_chat(app: AppHandle, id: String, request_id: String, answer: chat::Reply) -> Reply<()> {
    blocking(move || chat::answer(&state::get(&app), &id, &request_id, answer)).await
}

#[tauri::command]
pub async fn pick_files(app: AppHandle) -> Reply<Vec<std::path::PathBuf>> {
    blocking(move || {
        let picked = app.dialog().file().blocking_pick_files().unwrap_or_default();
        picked.into_iter().map(|f| f.into_path().context("Không đọc được đường dẫn đã chọn")).collect()
    })
    .await
}

/// Stores a pasted image and returns its path, to be sent as an attachment.
#[tauri::command]
pub async fn save_attachment(app: AppHandle, id: String, name: String, data: String) -> Reply<std::path::PathBuf> {
    blocking(move || {
        let state = state::get(&app);
        let status = state.store.get(&id).context("Không đọc được buổi họp")?.status;
        // Writing the recap removes whatever appears in the folder.
        if is_processing(status) {
            bail!("Hãy đợi biên bản viết xong.");
        }
        let data = base64::engine::general_purpose::STANDARD.decode(data).context("Tệp dán vào bị hỏng")?;
        files::attach(&state.store.dir(&id)?, &name, &data)
    })
    .await
}

#[tauri::command]
pub async fn open_file(app: AppHandle, id: String, path: std::path::PathBuf) -> Reply<()> {
    blocking(move || match files::openable(&state::get(&app).store.dir(&id)?, &path)? {
        files::Open::Launch(file) => open(&[file.as_os_str()]),
        files::Open::Reveal(file) => open(&["-R".as_ref(), file.as_os_str()]),
    })
    .await
}

#[tauri::command]
pub async fn cancel_claude(app: AppHandle, id: String) -> Reply<()> {
    blocking(move || {
        state::get(&app).cancel(&id);
        Ok(())
    })
    .await
}

/// Carries this meeting's conversation on in Claude Desktop.
#[tauri::command]
pub async fn open_in_claude(app: AppHandle, id: String) -> Reply<()> {
    blocking(move || {
        let state = state::get(&app);
        if is_processing(state.store.get(&id).context("Không đọc được buổi họp")?.status) {
            bail!("Hãy đợi biên bản viết xong.");
        }
        let dir = state.store.dir(&id)?;
        // One writer per session: held while it is handed over.
        state.claim(&id)?;
        let opened = open_with_fallback(
            || recap_claude::open_desktop(&dir),
            || open(&[recap_claude::desktop_link(&dir).as_ref()]),
        );
        state.release(&id);
        opened
    })
    .await
}

#[tauri::command]
pub async fn get_settings(app: AppHandle) -> Reply<Settings> {
    blocking(move || Ok(state::get(&app).store.settings())).await
}

#[tauri::command]
pub async fn save_settings(app: AppHandle, settings: Settings) -> Reply<()> {
    blocking(move || state::get(&app).store.save_settings(&settings).context("Không lưu được cài đặt")).await
}
