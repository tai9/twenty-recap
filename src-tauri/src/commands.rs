//! The commands of src/api/index.ts. All run off the main thread; errors are Vietnamese text for the user.
use crate::logic::{is_processing, open_with_fallback};
use crate::state::{self, lock};
use crate::applog::report;
use crate::{chat, export, files, jobs, os, recording, setup, watch};
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use recap_capture::{Display, Kind, Permission};
use recap_claude::ClaudeState;
use recap_core::model::{ChatStep, Meeting, MeetingDetail, Settings};
use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

type Reply<T> = Result<T, String>;

async fn blocking<T: Send + 'static, F: FnOnce() -> Result<T> + Send + 'static>(f: F) -> Reply<T> {
    match tauri::async_runtime::spawn_blocking(f).await {
        Ok(result) => result.map_err(|e| {
            let message = format!("{e:#}");
            report(std::any::type_name::<F>(), &message);
            message
        }),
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

#[tauri::command]
pub async fn get_status(app: AppHandle) -> Reply<AppStatus> {
    blocking(move || {
        let state = state::get(&app);
        Ok(AppStatus {
            screen: recap_capture::permission(Kind::Screen),
            mic: recap_capture::permission(Kind::Mic),
            claude: recap_claude::state(),
            displays: recap_capture::displays().unwrap_or_else(|e| {
                report("displays", e);
                Vec::new()
            }),
            active_meeting_id: recording::active_id(&state),
            free_disk_bytes: os::free_bytes(&state.data_dir),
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
    blocking(move || os::open_privacy_settings(kind)).await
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
    saved: Option<export::Saved>,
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
        // Not waited for: a large video may be on its way to a slow disk.
        let saved = state.saves.try_lock().ok().and_then(|s| s.get(&id).cloned());
        Ok(Detail { meeting, chat_requests, chat_steps, chat_text, saved })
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
        let dir = state.store.dir(&id)?;
        let traces = recap_claude::traces(&dir);
        state::trash(&dir)?;
        lock(&state.saves).remove(&id);
        // The meeting is gone from the list by now, so what cannot be removed has to be said.
        for trace in traces {
            state::trash(&trace).context("Đã xoá cuộc họp, nhưng còn sót đoạn chat Claude giữ riêng")?;
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn reveal_meeting(app: AppHandle, id: String) -> Reply<()> {
    blocking(move || {
        let dir = state::get(&app).store.dir(&id)?;
        os::reveal(&dir)
    })
    .await
}

/// Copies the meeting to the remembered folder, asking for one first if needed. False when cancelled.
#[tauri::command]
pub async fn save_meeting(app: AppHandle, id: String) -> Reply<bool> {
    blocking(move || export::save(&app, &id)).await
}

/// Picks the folder that recordings are copied to. None when cancelled.
#[tauri::command]
pub async fn pick_save_folder(app: AppHandle) -> Reply<Option<std::path::PathBuf>> {
    blocking(move || export::pick_folder(&app)).await
}

#[tauri::command]
pub async fn reveal_saved(app: AppHandle, id: String) -> Reply<()> {
    blocking(move || {
        let path = lock(&state::get(&app).saves).get(&id).map(|s| s.path.clone()).filter(|p| p.is_dir());
        os::reveal(&path.context("Không còn thấy thư mục đã lưu.")?)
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
        files::Open::Launch(file) => os::open(&file),
        files::Open::Reveal(file) => os::reveal(&file),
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
            || os::open_link_to_desktop(&recap_claude::desktop_link(&dir)),
        );
        state.release(&id);
        opened
    })
    .await
}

#[tauri::command]
pub async fn claude_setup_status(app: AppHandle) -> Reply<setup::Status> {
    Ok(setup::status(&app))
}

/// Installs Claude Code if needed and signs in. Only ever run on the user's click.
#[tauri::command]
pub async fn setup_claude(app: AppHandle, relogin: bool) -> Reply<()> {
    blocking(move || {
        setup::start(&app, relogin);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn cancel_claude_setup(app: AppHandle) -> Reply<()> {
    blocking(move || {
        setup::cancel(&app);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn submit_claude_code(app: AppHandle, code: String) -> Reply<()> {
    blocking(move || setup::submit_code(&app, &code)).await
}

#[tauri::command]
pub async fn reopen_claude_login(app: AppHandle) -> Reply<()> {
    blocking(move || setup::reopen_login(&app)).await
}

#[tauri::command]
pub async fn open_desktop_download() -> Reply<()> {
    blocking(|| os::open_url("https://claude.com/download")).await
}

#[tauri::command]
pub async fn get_settings(app: AppHandle) -> Reply<Settings> {
    blocking(move || Ok(state::get(&app).store.settings())).await
}

#[tauri::command]
pub async fn save_settings(app: AppHandle, settings: Settings) -> Reply<()> {
    blocking(move || state::get(&app).store.save_settings(&settings).context("Không lưu được cài đặt")).await
}
