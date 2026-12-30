import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { createMockApi } from "./mock";
import type { Api } from "./types";

export type * from "./types";

const tauriApi: Api = {
  getStatus: () => invoke("get_status"),
  requestPermission: (kind) => invoke("request_permission", { kind }),
  openPrivacySettings: (kind) => invoke("open_privacy_settings", { kind }),
  startRecording: (displayId, language) => invoke("start_recording", { displayId, language }),
  stopRecording: () => invoke("stop_recording"),
  discardRecording: () => invoke("discard_recording"),
  pickMediaFile: () => invoke("pick_media_file"),
  inspectFile: (path) => invoke("inspect_file", { path }),
  importFile: (path, language) => invoke("import_file", { path, language }),
  cancelImport: () => invoke("cancel_import"),
  onFileDrag: (handler) => {
    const pending = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === "leave") handler({ kind: "leave" });
      else if (payload.type !== "over") handler({ kind: payload.type, paths: payload.paths });
    });
    return () => void pending.then((off) => off());
  },
  listMeetings: () => invoke("list_meetings"),
  getMeeting: (id) => invoke("get_meeting", { id }),
  renameMeeting: (id, title) => invoke("rename_meeting", { id, title }),
  deleteMeeting: (id) => invoke("delete_meeting", { id }),
  revealMeeting: (id) => invoke("reveal_meeting", { id }),
  saveMeeting: (id) => invoke("save_meeting", { id }),
  pickSaveFolder: () => invoke("pick_save_folder"),
  revealSaved: (id) => invoke("reveal_saved", { id }),
  runRecap: (id) => invoke("run_recap", { id }),
  rewriteRecap: (id, model, effort) => invoke("rewrite_recap", { id, model, effort }),
  sendChat: (id, text, options) => invoke("send_chat", { id, text, options }),
  answerChat: (id, requestId, answer) => invoke("answer_chat", { id, requestId, answer }),
  cancelClaude: (id) => invoke("cancel_claude", { id }),
  pickFiles: () => invoke("pick_files"),
  saveAttachment: (id, name, dataBase64) => invoke("save_attachment", { id, name, data: dataBase64 }),
  openFile: (id, path) => invoke("open_file", { id, path }),
  openInClaude: (id) => invoke("open_in_claude", { id }),
  getClaudeSetup: () => invoke("claude_setup_status"),
  setupClaude: (relogin) => invoke("setup_claude", { relogin }),
  cancelClaudeSetup: () => invoke("cancel_claude_setup"),
  submitClaudeCode: (code) => invoke("submit_claude_code", { code }),
  reopenClaudeLogin: () => invoke("reopen_claude_login"),
  openDesktopDownload: () => invoke("open_desktop_download"),
  listMeetingLanguages: () => invoke("list_meeting_languages"),
  prepareLanguage: (code) => invoke("prepare_language", { code }),
  cancelLanguageDownload: () => invoke("cancel_language_download"),
  getLanguage: () => invoke("get_language"),
  getSettings: () => invoke("get_settings"),
  saveSettings: (settings) => invoke("save_settings", { settings }),
  resetSettings: () => invoke("reset_settings"),
  getUpdate: () => invoke("get_update"),
  checkForUpdate: () => invoke("check_for_update"),
  installUpdate: () => invoke("install_update"),
  openDownloadPage: () => invoke("open_download_page"),
  fileUrl: (path) => convertFileSrc(path),
  on: (event, handler) => {
    const pending = listen(event, (e) => handler(e.payload as never));
    return () => void pending.then((off) => off());
  },
};

/** In a plain browser (`pnpm dev`) the UI runs on fake data, so screens can be built without the app. */
export const api: Api = isTauri() ? tauriApi : createMockApi();
