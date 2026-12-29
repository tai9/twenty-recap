//! The commands of src/api/index.ts. All run off the main thread; errors are Vietnamese text for the user.
use crate::logic::is_processing;
use crate::state::{self, lock};
use crate::{continue_in_claude as handoff, jobs, recording};
use anyhow::{Context, Result, anyhow, bail};
use recap_capture::{Display, Kind, Permission};
use recap_claude::ClaudeState;
use recap_core::model::{Meeting, MeetingDetail, Settings};
use serde::Serialize;
use std::path::Path;
use tauri::AppHandle;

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

#[tauri::command]
pub async fn get_meeting(app: AppHandle, id: String) -> Reply<MeetingDetail> {
    blocking(move || {
        let state = state::get(&app);
        state.store.detail(&id, state.busy(&id)).context("Không đọc được buổi họp")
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
pub async fn send_chat(app: AppHandle, id: String, text: String) -> Reply<()> {
    blocking(move || jobs::send_chat(&app, &id, text)).await
}

#[tauri::command]
pub async fn cancel_claude(app: AppHandle, id: String) -> Reply<()> {
    blocking(move || {
        state::get(&app).cancel(&id);
        Ok(())
    })
    .await
}

/// Opens a full Claude Code session on this meeting in the user's terminal.
#[tauri::command]
pub async fn continue_in_claude(app: AppHandle, id: String) -> Reply<()> {
    blocking(move || {
        let state = state::get(&app);
        state.store.get(&id).context("Không đọc được buổi họp")?;
        match recap_claude::state() {
            ClaudeState::Ready => {}
            ClaudeState::Missing => bail!("Không tìm thấy Claude Code trên máy này. Hãy cài Claude Code rồi thử lại."),
            ClaudeState::LoggedOut => bail!("Claude chưa đăng nhập. Mở Claude Code và đăng nhập lại."),
        }
        let cli = recap_claude::cli_path().context("Không tìm thấy Claude Code trên máy này.")?;
        let meetings = state.data_dir.join("meetings");
        let file = handoff::write(&state.data_dir, &handoff::script(&cli, &meetings, &id)?)?;
        open(&[file.as_os_str()])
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
