//! The commands of src/api/index.ts. All run off the main thread; errors are text for the user, in the language of the UI.
use crate::logic::{is_processing, open_with_fallback, recap_wish, ui_language};
use crate::state::{self, lock};
use crate::applog::report;
use crate::{chat, export, files, import, jobs, languages, os, recording, setup, update, watch};
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use recap_capture::{Display, Kind, Permission};
use recap_claude::ClaudeState;
use recap_core::model::{ChatModel, ChatStep, Meeting, MeetingDetail, RecapEffort, Settings};
use recap_lang::{Lang, tr, trf};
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
        Err(e) => Err(trf!("Something went wrong in the app: {e}", "Lỗi trong ứng dụng: {e}")),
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
    importing: Option<import::Import>,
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
            // Not yet while the file is being checked.
            importing: lock(&state.import).clone().filter(|i| !i.meeting_id.is_empty()),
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
pub async fn start_recording(app: AppHandle, display_id: Option<u32>, language: String) -> Reply<Meeting> {
    blocking(move || recording::start(&app, display_id, &language)).await
}

#[tauri::command]
pub async fn stop_recording(app: AppHandle) -> Reply<Meeting> {
    blocking(move || recording::stop(&app, None)).await
}

#[tauri::command]
pub async fn discard_recording(app: AppHandle) -> Reply<()> {
    blocking(move || recording::discard(&app)).await
}

/// Picks the audio or video file to import. None when cancelled.
#[tauri::command]
pub async fn pick_media_file(app: AppHandle) -> Reply<Option<std::path::PathBuf>> {
    blocking(move || {
        let name = tr!("Audio and video", "Âm thanh và video");
        let picked = app.dialog().file().add_filter(name, import::EXTENSIONS).blocking_pick_file();
        picked.map(|f| f.into_path().context(tr!("Could not read the path you picked", "Không đọc được đường dẫn đã chọn"))).transpose()
    })
    .await
}

#[tauri::command]
pub async fn inspect_file(path: std::path::PathBuf) -> Reply<import::Info> {
    blocking(move || import::inspect(&path)).await
}

/// Returns the new meeting once the file is accepted; events tell the rest.
#[tauri::command]
pub async fn import_file(app: AppHandle, path: std::path::PathBuf, language: String) -> Reply<Meeting> {
    blocking(move || import::start(&app, &path, &language)).await
}

/// Returns when nothing is left of the import.
#[tauri::command]
pub async fn cancel_import(app: AppHandle) -> Reply<()> {
    blocking(move || {
        import::cancel(&state::get(&app));
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn list_meetings(app: AppHandle) -> Reply<Vec<Meeting>> {
    blocking(move || state::get(&app).store.list().context(tr!("Could not read the list of meetings", "Không đọc được danh sách buổi họp"))).await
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
        if !state.busy(&id) && !is_processing(state.store.get(&id).context(tr!("Could not read this meeting", "Không đọc được buổi họp"))?.status) {
            // The title may have changed in Claude Desktop while this meeting was not being watched.
            state.refresh(&app, &id, false)?;
        }
        watch::watch(&state, &id);
        let meeting = state.store.detail(&id, state.busy(&id)).context(tr!("Could not read this meeting", "Không đọc được buổi họp"))?;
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
            return Err(anyhow!(tr!("This meeting is still being recorded.", "Buổi này đang được ghi.")));
        }
        let status = state.store.get(&id).context(tr!("Could not read this meeting", "Không đọc được buổi họp"))?.status;
        let importing = lock(&state.import).as_ref().is_some_and(|i| i.meeting_id == id);
        if state.busy(&id) || importing || (is_processing(status) && *lock(&state.transcribing) > 0) {
            bail!(tr!("This meeting is still being processed. Wait until it is done, then delete it.", "Buổi này đang được xử lý, hãy đợi xong rồi xoá."));
        }
        let dir = state.store.dir(&id)?;
        let traces = recap_claude::traces(&dir);
        state::trash(&dir)?;
        lock(&state.saves).remove(&id);
        // The meeting is gone from the list by now, so what cannot be removed has to be said.
        for trace in traces {
            state::trash(&trace).context(tr!("The meeting was deleted, but not Claude's own copy of the chat", "Đã xoá cuộc họp, nhưng còn sót đoạn chat Claude giữ riêng"))?;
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
        os::reveal(&path.context(tr!("The saved folder is no longer there.", "Không còn thấy thư mục đã lưu."))?)
    })
    .await
}

#[tauri::command]
pub async fn run_recap(app: AppHandle, id: String) -> Reply<()> {
    blocking(move || jobs::run_recap(&app, &id, None)).await
}

/// As `run_recap`, with this model and effort instead of the ones in the settings.
#[tauri::command]
pub async fn rewrite_recap(app: AppHandle, id: String, model: ChatModel, effort: RecapEffort) -> Reply<()> {
    blocking(move || jobs::run_recap(&app, &id, Some(recap_wish(model, effort)))).await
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
        picked.into_iter().map(|f| f.into_path().context(tr!("Could not read the path you picked", "Không đọc được đường dẫn đã chọn"))).collect()
    })
    .await
}

/// Stores a pasted image and returns its path, to be sent as an attachment.
#[tauri::command]
pub async fn save_attachment(app: AppHandle, id: String, name: String, data: String) -> Reply<std::path::PathBuf> {
    blocking(move || {
        let state = state::get(&app);
        let status = state.store.get(&id).context(tr!("Could not read this meeting", "Không đọc được buổi họp"))?.status;
        // Writing the recap removes whatever appears in the folder.
        if is_processing(status) {
            bail!(tr!("Wait until the recap is written.", "Hãy đợi biên bản viết xong."));
        }
        let data = base64::engine::general_purpose::STANDARD.decode(data).context(tr!("The pasted file is damaged", "Tệp dán vào bị hỏng"))?;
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
        let meeting = state.store.get(&id).context(tr!("Could not read this meeting", "Không đọc được buổi họp"))?;
        if is_processing(meeting.status) {
            bail!(tr!("Wait until the recap is written.", "Hãy đợi biên bản viết xong."));
        }
        let dir = state.store.dir(&id)?;
        // One writer per session: held while it is handed over.
        state.claim(&id)?;
        let opened = open_with_fallback(
            || recap_claude::open_desktop(&dir),
            || os::open_link_to_desktop(&recap_claude::desktop_link(&dir, Lang::from_locale(&meeting.language))),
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
    blocking(move || setup::start(&app, relogin)).await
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
    // An error, not the defaults: the UI sends back all it was given.
    blocking(move || state::get(&app).store.read_settings()).await
}

#[tauri::command]
pub async fn save_settings(app: AppHandle, settings: Settings) -> Reply<()> {
    blocking(move || {
        let language = ui_language(&settings);
        let saved = state::get(&app).store.update_settings(|current| *current = settings);
        saved.context(tr!("Could not save the settings", "Không lưu được cài đặt"))?;
        speak(&app, language);
        Ok(())
    })
    .await
}

/// Starts over from a settings file that is damaged. Does nothing to one that can be read.
#[tauri::command]
pub async fn reset_settings(app: AppHandle) -> Reply<()> {
    blocking(move || {
        let store = &state::get(&app).store;
        store.reset_settings().context(tr!("Could not save the settings", "Không lưu được cài đặt"))?;
        speak(&app, ui_language(&store.read_settings()?));
        Ok(())
    })
    .await
}

fn speak(app: &AppHandle, language: Lang) {
    if language != recap_lang::get() {
        recap_lang::set(language);
        setup::forget_error(app);
        update::show(app);
    }
}

#[tauri::command]
pub async fn get_update(app: AppHandle) -> Reply<update::Info> {
    Ok(update::info(&app))
}

/// Looks for a new version now. What it finds, or why it could not, is in the answer.
#[tauri::command]
pub async fn check_for_update(app: AppHandle) -> Reply<update::Info> {
    Ok(update::check(&app, false).await)
}

/// Downloads the new version if needed, installs it and restarts. Fails when the app is busy.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Reply<()> {
    update::install(&app).await.map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub async fn open_download_page() -> Reply<()> {
    blocking(update::open_download_page).await
}

/// The language the UI speaks: the user's choice, else the machine's.
#[tauri::command]
pub fn get_language() -> Lang {
    recap_lang::get()
}

/// The languages a meeting can be in, and whether each can be used at once.
#[tauri::command]
pub async fn list_meeting_languages(app: AppHandle) -> Reply<Vec<languages::Row>> {
    blocking(move || Ok(languages::list(&state::get(&app).models))).await
}

/// Downloads what a language needs and returns when it can be used; fails when cancelled.
#[tauri::command]
pub async fn prepare_language(app: AppHandle, code: String) -> Reply<()> {
    blocking(move || languages::prepare(&app, &code)).await
}

/// Returns when nothing is being downloaded any more.
#[tauri::command]
pub async fn cancel_language_download(app: AppHandle) -> Reply<()> {
    blocking(move || {
        state::get(&app).languages.stop();
        Ok(())
    })
    .await
}
