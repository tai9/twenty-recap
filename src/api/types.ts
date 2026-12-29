/** Contract between the Rust backend and the UI. Keep in sync with src-tauri/src/model.rs. */

export type Speaker = "me" | "others";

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
}

export interface Shot {
  /** Seconds from the start of the recording. */
  at: number;
  /** Path relative to the meeting folder, as written in recap.md: "shots/00-18-22.jpg". */
  file: string;
  path: string;
}

export interface ChatMessage {
  role: "user" | "assistant";
  text: string;
  at: string;
}

export interface MeetingDetail extends Meeting {
  segments: Segment[];
  /** Markdown. Has timestamps such as [12:40] or [1:02:40] and images such as ![](shots/00-18-22.jpg). */
  recap: string | null;
  chat: ChatMessage[];
  shots: Shot[];
  videoPath: string | null;
  /** True while Claude is running for this meeting (recap or chat). */
  busy: boolean;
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
  freeDiskBytes: number;
}

export interface Settings {
  /** Names, projects and terms, one per line or comma separated. Used by the recognizer and by Claude. */
  glossary: string;
  /** Days to keep videos; 0 keeps them forever. */
  videoRetentionDays: number;
}

export interface Events {
  /** About 5 times per second while recording. Levels are 0..1. */
  "recording:tick": { meetingId: string; elapsedSec: number; micLevel: number; systemLevel: number };
  /** The recording stopped by itself (display unplugged, permission revoked, disk full). What was captured is kept. */
  "recording:interrupted": { meetingId: string; message: string };
  "transcript:segment": { meetingId: string; segment: Segment };
  /** Status, title or duration changed, or the recap file changed. Refetch the detail if it is open. */
  "meeting:updated": Meeting;
  /** Text streamed by Claude. For "recap" this is progress talk, not the recap itself. */
  "claude:delta": { meetingId: string; kind: "recap" | "chat"; text: string };
  "claude:done": { meetingId: string; kind: "recap" | "chat"; error: string | null };
}

export interface Api {
  getStatus(): Promise<AppStatus>;
  /** Shows the system prompt the first time; later the user has to use the settings page. */
  requestPermission(kind: "screen" | "mic"): Promise<Permission>;
  openPrivacySettings(kind: "screen" | "mic"): Promise<void>;

  startRecording(displayId: number | null): Promise<Meeting>;
  /** Resolves once the video is closed; transcription and recap then continue in the background. */
  stopRecording(): Promise<Meeting>;
  /** Stops and moves the recording to the Trash. */
  discardRecording(): Promise<void>;

  listMeetings(): Promise<Meeting[]>;
  getMeeting(id: string): Promise<MeetingDetail>;
  renameMeeting(id: string, title: string): Promise<Meeting>;
  /** Moves the folder to the Trash. */
  deleteMeeting(id: string): Promise<void>;
  revealMeeting(id: string): Promise<void>;

  /** Writes the recap again from the transcript. */
  runRecap(id: string): Promise<void>;
  /** Claude answers, and edits the recap when asked to. */
  sendChat(id: string, text: string): Promise<void>;
  cancelClaude(id: string): Promise<void>;
  /** Opens a full Claude Code session on this meeting in the terminal, for what the chat may not do. */
  continueInClaude(id: string): Promise<void>;

  getSettings(): Promise<Settings>;
  saveSettings(settings: Settings): Promise<void>;

  /** Turns a local path into a URL the webview can load. */
  fileUrl(path: string): string;
  on<K extends keyof Events>(event: K, handler: (payload: Events[K]) => void): () => void;
}
