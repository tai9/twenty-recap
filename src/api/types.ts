/** Contract between the Rust backend and the UI. Keep in sync with src-tauri/src/model.rs. */

/** Of the interface. */
export type Language = "en" | "vi";

/** Spoken in a meeting, as the recognizer names it: "en", "vi", "es", "uz-Cyrl". */
export type LanguageCode = string;

export interface SpokenLanguage {
  code: LanguageCode;
  /** In English. */
  name: string;
  nativeName: string;
  /** False: needs `prepareLanguage` first. */
  installed: boolean;
  /** Languages in the same file come with one download. */
  downloadBytes: number;
}

/** Bytes. */
export interface LanguageProgress {
  code: LanguageCode;
  received: number;
  total: number;
}

/** unknown: from an imported file, where everyone is on one track. Show no name at all. */
export type Speaker = "me" | "others" | "unknown";

export interface Segment {
  /** Seconds from the start of the recording. */
  start: number;
  end: number;
  speaker: Speaker;
  text: string;
}

export type MeetingStatus =
  | "recording"
  | "transcribing"
  | "recapping"
  | "ready"
  /** Transcript is safe, but Claude could not write the recap; see `error`. */
  | "recap_failed";

export type MediaKind = "video" | "audio";

export interface Meeting {
  id: string;
  title: string;
  /** ISO 8601 with offset. */
  startedAt: string;
  durationSec: number;
  status: MeetingStatus;
  error: string | null;
  /** False once the video was removed by the retention rule. */
  hasVideo: boolean;
  /** There is sound to play without a picture: only for `mediaKind` "audio". Never removed by the retention rule. */
  hasAudio: boolean;
  /** audio: there never was a video, so say nothing about one that is gone. */
  mediaKind: MediaKind;
  /** ISO 8601. Null: recorded by the app. Else made from a file, and `startedAt` is when that was recorded. */
  importedAt: string | null;
  /** Spoken in the meeting; the transcript and the recap use it. */
  language: LanguageCode;
}

export interface Shot {
  /** Seconds from the start of the recording. */
  at: number;
  /** Path relative to the meeting folder, as written in recap.md: "shots/00-18-22.jpg". */
  file: string;
  path: string;
}

export type ChatModel = "default" | "opus" | "sonnet" | "haiku";

/**
 * ask: approve everything that changes something.
 * edits: files in the meeting folder are free, the rest asks.
 * auto: Claude Code's own auto mode.
 */
export type ChatMode = "ask" | "edits" | "auto";

export interface ChatOptions {
  model: ChatModel;
  mode: ChatMode;
  /** Absolute paths. */
  attachments: string[];
}

/** One tool call, shown as a line while Claude works. The same id again is an update. */
export interface ChatStep {
  id: string;
  /** "Run a command", "Create file", "Gmail: List Labels". */
  label: string;
  /** Command or file name; may be empty. */
  detail: string;
  status: "running" | "ok" | "error";
}

/** A file created or changed in the meeting folder during the turn (not recap.md or app files). */
export interface ChatFile {
  name: string;
  path: string;
  bytes: number;
}

export interface ChatMessage {
  role: "user" | "assistant";
  text: string;
  at: string;
  /** File names, on user messages. */
  attachments: string[];
  /** On assistant messages. */
  steps: ChatStep[];
  /** On assistant messages. */
  files: ChatFile[];
  /** On answers that were finished, from 0.4.0 on. */
  run: ClaudeRun | null;
}

/** Of all requests of a run together. */
export interface Tokens {
  /** Read for the first time, without the two below. */
  input: number;
  cacheRead: number;
  cacheWrite: number;
  output: number;
}

/** What Claude Code reported about a run. Null: it did not say. */
export interface ClaudeRun {
  /** Without the time the computer slept or Claude waited for the user. */
  seconds: number;
  /** The one that answered: "claude-opus-5-6". */
  model: string | null;
  /** In Claude Code's own words: "low", "medium", "high", and maybe others later. */
  effort: string | null;
  tokens: Tokens | null;
}

/** For the curious. Null: not measured, as in meetings from before 0.4.0. */
export interface Measurements {
  /** From Stop to the finished transcript; for a file, all of its transcription. */
  transcriptSec: number | null;
  /** Of the last recap that succeeded. `screenshots`: how many different ones Claude opened. */
  recap: (ClaudeRun & { screenshots: number; /** The wish could not be met; Claude Code's own choice wrote it. */ note: string | null }) | null;
  /** Seconds. Null while there is no finished transcript, and when nobody is told apart. */
  speaking: { me: number; others: number } | null;
  /** What the app keeps now; 0 when it is gone. */
  disk: { mediaBytes: number; shotsBytes: number };
}

export interface ChatQuestion {
  question: string;
  header: string;
  multiSelect: boolean;
  options: { label: string; description: string }[];
}

/** Claude waits until it is answered. */
export type ChatRequest =
  | {
      id: string;
      kind: "permission";
      title: string;
      /** Full command or readable input. */
      detail: string;
      canAlways: boolean;
    }
  | { id: string; kind: "question"; questions: ChatQuestion[] };

export type ChatAnswer =
  /** always: for this meeting's chat only, while the app runs. */
  | { kind: "permission"; decision: "allow" | "always" | "deny" }
  /** Question text -> chosen label(s) joined by ", ", or free text. */
  | { kind: "question"; answers: Record<string, string> };

/** The last copy saved to a folder of the user's choice while the app runs. */
export interface SavedCopy {
  path: string;
  /** The transcript or the recap is still being written; it is added when done. */
  pending: boolean;
  error: string | null;
}

export interface MeetingDetail extends Meeting {
  segments: Segment[];
  /** Markdown. Has timestamps such as [12:40] or [1:02:40] and images such as ![](shots/00-18-22.jpg). */
  recap: string | null;
  chat: ChatMessage[];
  shots: Shot[];
  videoPath: string | null;
  /** For an <audio> element; timestamps seek in it as in the video. */
  audioPath: string | null;
  /** True while Claude is running for this meeting (recap or chat). */
  busy: boolean;
  /** Unanswered requests, steps and text of the running turn, to restore the view. */
  chatRequests: ChatRequest[];
  chatSteps: ChatStep[];
  chatText: string;
  saved: SavedCopy | null;
  measurements: Measurements;
}

export interface Display {
  id: number;
  name: string;
  width: number;
  height: number;
  isMain: boolean;
}

export type Permission = "granted" | "denied" | "undetermined";

export interface AppStatus {
  screen: Permission;
  mic: Permission;
  claude: "ready" | "missing" | "logged_out";
  displays: Display[];
  /** The meeting being recorded, if any. */
  activeMeetingId: string | null;
  /** The file being imported, if any. */
  importing: ImportProgress | null;
  freeDiskBytes: number;
}

/** While a file is imported its meeting has the status "transcribing"; the recap follows by itself, as after a recording. */
export interface ImportProgress {
  meetingId: string;
  /** 0..1, of the transcript, the copy and the screenshots together. */
  fraction: number;
  /** It waits for the end of a recording and then goes on by itself. */
  paused: boolean;
}

export interface MediaFile {
  /** From the file name; empty when that says nothing. */
  title: string;
  mediaKind: MediaKind;
  durationSec: number;
}

/** Files dragged over the window from the Finder or Explorer. Absolute paths. */
export type FileDrag = { kind: "enter" | "drop"; paths: string[] } | { kind: "leave" };

/** The one-button setup of Claude Code. */
export interface ClaudeSetup {
  phase: "idle" | "checking" | "installing" | "signing_in" | "done" | "error";
  /** Why it failed, in the user's words. */
  message: string | null;
  /** The sign-in page can be opened again. */
  canReopen: boolean;
}

/** A new version of the app. `notes` are Markdown in the language of the interface; `message` is already translated. */
export type UpdateState =
  /** Up to date, or not checked yet. */
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "available"; version: string; notes: string | null }
  | { kind: "downloading"; version: string; received: number; total: number | null }
  /** Downloaded and verified, not installed. */
  | { kind: "ready"; version: string; notes: string | null }
  /** The app is about to restart. */
  | { kind: "installing"; version: string }
  | {
      kind: "error";
      step: "check" | "download" | "install";
      /** location: the app runs from the disk image or a place that cannot be written to. */
      reason: "offline" | "signature" | "location" | "other";
      message: string;
      version: string | null;
    };

export interface UpdateInfo {
  currentVersion: string;
  /** Of the last check that got an answer. */
  checkedAt: string | null;
  state: UpdateState;
}

export type RecapModel = "default" | "opus" | "sonnet" | "haiku";
export type RecapEffort = "default" | "low" | "medium" | "high";

export interface Settings {
  /** Names, projects and terms, one per line or comma separated. Used by the recognizer and by Claude. */
  glossary: string;
  /** Days to keep videos; 0 keeps them forever. */
  videoRetentionDays: number;
  /** Last used in the chat. */
  chatModel: ChatModel;
  chatMode: ChatMode;
  /** For every new recap; "default" leaves it to Claude Code. */
  recapModel: RecapModel;
  recapEffort: RecapEffort;
  /** Every recording is also copied here; null: only kept in the app. */
  saveFolder: string | null;
  /** Of the interface; null follows the machine. */
  language: Language | null;
  /** False: Record starts at once in `meetingLanguage`. */
  askLanguage: boolean;
  /** Of the last recording, or the one chosen for all. Also set by the backend when one starts. */
  meetingLanguage: LanguageCode | null;
  /** Looks for a new version about once a day. Installing always takes a click. */
  autoUpdate: boolean;
}

export interface Events {
  /** About 5 times per second while recording. Levels are 0..1. */
  "recording:tick": { meetingId: string; elapsedSec: number; micLevel: number; systemLevel: number };
  /** The recording stopped by itself (display unplugged, permission revoked, disk full). What was captured is kept. */
  "recording:interrupted": { meetingId: string; message: string };
  "import:progress": ImportProgress;
  /** done: the meeting goes on to its recap. cancelled, failed: the meeting is gone, so leave its page and refresh the list. */
  "import:ended": { meetingId: string; outcome: "done" | "cancelled" | "failed"; error: string | null };
  "transcript:segment": { meetingId: string; segment: Segment };
  /** Status, title or duration changed, or the recap file changed. Refetch the detail if it is open. */
  "meeting:updated": Meeting;
  /** Text streamed by Claude. For "recap" this is progress talk, not the recap itself. */
  "claude:delta": { meetingId: string; kind: "recap" | "chat"; text: string };
  "claude:done": { meetingId: string; kind: "recap" | "chat"; error: string | null };
  "claude:setup": ClaudeSetup;
  "language:progress": LanguageProgress;
  "update:changed": UpdateInfo;
  "chat:step": { meetingId: string; step: ChatStep };
  "chat:request": { meetingId: string; request: ChatRequest };
  /** Answered, cancelled, or the turn ended. */
  "chat:request-closed": { meetingId: string; requestId: string };
}

export interface Api {
  getStatus(): Promise<AppStatus>;
  /** Shows the system prompt the first time; later the user has to use the settings page. */
  requestPermission(kind: "screen" | "mic"): Promise<Permission>;
  openPrivacySettings(kind: "screen" | "mic"): Promise<void>;

  /** `language` is what will be spoken and has to be installed; remembered as `Settings.meetingLanguage`. */
  startRecording(displayId: number | null, language: LanguageCode): Promise<Meeting>;
  /** Resolves once the video is closed; transcription and recap then continue in the background. */
  stopRecording(): Promise<Meeting>;
  /** Stops and moves the recording to the Trash. */
  discardRecording(): Promise<void>;

  /** Native open dialog for one audio or video file; null when cancelled. */
  pickMediaFile(): Promise<string | null>;
  /** Looks into a file before anything is asked about it. Rejects with the reason when it cannot be imported. */
  inspectFile(path: string): Promise<MediaFile>;
  /** Makes a meeting from a file, which is only read. `language` has to be installed. Resolves once the file is accepted;
   * `transcript:segment`, `import:progress` and `import:ended` tell the rest. One at a time, and not during a recording. */
  importFile(path: string, language: LanguageCode): Promise<Meeting>;
  /** Resolves when nothing is left of it. Does nothing when there is no import. */
  cancelImport(): Promise<void>;
  onFileDrag(handler: (drag: FileDrag) => void): () => void;

  listMeetings(): Promise<Meeting[]>;
  getMeeting(id: string): Promise<MeetingDetail>;
  renameMeeting(id: string, title: string): Promise<Meeting>;
  /** Moves the folder to the Trash. */
  deleteMeeting(id: string): Promise<void>;
  revealMeeting(id: string): Promise<void>;
  /** Copies the video, transcript, recap and files to the remembered folder; asks when there is none yet. False when cancelled. */
  saveMeeting(id: string): Promise<boolean>;
  /** Asks for the folder recordings are copied to and remembers it. Null when cancelled. */
  pickSaveFolder(): Promise<string | null>;
  revealSaved(id: string): Promise<void>;

  /** Writes the recap again from the transcript. */
  runRecap(id: string): Promise<void>;
  /** The present recap is kept and comes back if it fails or is stopped. */
  rewriteRecap(id: string, model: RecapModel, effort: RecapEffort): Promise<void>;
  /** Claude answers with every tool the user's Claude Code has, and edits the recap when asked to. */
  sendChat(id: string, text: string, options: ChatOptions): Promise<void>;
  answerChat(id: string, requestId: string, answer: ChatAnswer): Promise<void>;
  /** Stopping a chat turn closes open requests and keeps the partial answer, steps and files. */
  cancelClaude(id: string): Promise<void>;
  /** Native open dialog; an empty list when cancelled. */
  pickFiles(): Promise<string[]>;
  /** Stores a pasted image and returns its path. */
  saveAttachment(id: string, name: string, dataBase64: string): Promise<string>;
  /** Only opens files inside the meeting folder. */
  openFile(id: string, path: string): Promise<void>;
  /** Opens the same conversation in Claude Desktop. Refused while a turn runs here. */
  openInClaude(id: string): Promise<void>;

  /** Where a setup is, so that a reloaded window shows it. */
  getClaudeSetup(): Promise<ClaudeSetup>;
  /** Installs Claude Code if it is missing and signs in through the browser; progress comes as `claude:setup`.
   * `relogin`: sign in even when the CLI says it already is. Never signs out. */
  setupClaude(relogin: boolean): Promise<void>;
  cancelClaudeSetup(): Promise<void>;
  /** The code the sign-in page shows. */
  submitClaudeCode(code: string): Promise<void>;
  reopenClaudeLogin(): Promise<void>;
  openDesktopDownload(): Promise<void>;

  /** English, Vietnamese, then the others by English name. */
  listMeetingLanguages(): Promise<SpokenLanguage[]>;
  /** Downloads what the language needs; resolves when it can be used. Progress comes as `language:progress`. */
  prepareLanguage(code: LanguageCode): Promise<void>;
  /** The running `prepareLanguage` then rejects. */
  cancelLanguageDownload(): Promise<void>;

  /** Language of the interface in force: the saved choice, else the machine's. */
  getLanguage(): Promise<Language>;
  /** Fails when they cannot be read: defaults would be saved over them. */
  getSettings(): Promise<Settings>;
  /** A new language is in force once this resolves. */
  saveSettings(settings: Settings): Promise<void>;
  /** Starts over when the saved settings are damaged, keeping every video; does nothing when they can be read. */
  resetSettings(): Promise<void>;

  getUpdate(): Promise<UpdateInfo>;
  /** Also works with `autoUpdate` off. A failure is in the state. */
  checkForUpdate(): Promise<UpdateInfo>;
  /** Downloads if needed, installs and restarts. While the app is busy it stops at "ready" and rejects with the reason. */
  installUpdate(): Promise<void>;
  openDownloadPage(): Promise<void>;

  /** Turns a local path into a URL the webview can load. */
  fileUrl(path: string): string;
  on<K extends keyof Events>(event: K, handler: (payload: Events[K]) => void): () => void;
}
