/**
 * Fake backend for `pnpm dev` in a plain browser. Pick a case with ?scenario=
 * In the chat: "excel" asks to run a command and makes a file, "email" asks a question, "edit" edits the recap.
 * empty | no-permission | no-mic | no-claude | logged-out | setup-error | failed | low-disk | load-error | saves | save-error | no-ask
 * no-ask: Record starts without asking for the language.
 * last-spanish: the last meeting was in Spanish. | fixed-missing: always German, which is not on this computer.
 * download-error: the first download of a language fails halfway. | scripts: meetings in Arabic, Urdu, Japanese, Chinese and Thai.
 * update-available | update-ready | update-busy | update-no-total: a new version. It fails with
 * update-check-error (in Settings) | update-download-error | update-signature | update-location | update-install-error.
 * ?lang=vi shows the Vietnamese interface; what the backend says stays in English.
 * Importing: every file is an audio file; `import-video` makes it a video, `import-error` refuses it, `import-fail` fails halfway.
 * Connecting Claude succeeds by itself after a few seconds; the code "wrong" is refused.
 */
import type {
  Api, AppStatus, ChatAnswer, ChatFile, ChatMessage, ChatOptions, ChatRequest, ChatStep, ClaudeRun, Events, Language, Measurements, RecapEffort, RecapModel, Meeting, MeetingDetail, Segment,
  Settings, Shot, ClaudeSetup, ImportProgress,
} from "./types";
import { EN, VI, EXPORT_COMMAND, SCRIPTS, type Line } from "./mock-content";
import { createMockUpdates } from "./mock-update";
import { install, isInstalled, spokenLanguages } from "./mock-languages";

const wait = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

const toSegments = (lines: Line[]): Segment[] =>
  lines.map(([start, speaker, text]) => ({ start, end: start + Math.max(3, text.length / 14), speaker, text }));

const slide = (title: string, rows: [string, number][]) =>
  "data:image/svg+xml," +
  encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720" font-family="Helvetica, Arial"><rect width="1280" height="720" fill="#12263f"/><text x="80" y="120" font-size="48" font-weight="700" fill="#fff">${title}</text>${rows
      .map(
        ([label, value], i) =>
          `<text x="80" y="${222 + i * 110}" font-size="26" fill="#c9d6e6">${label}</text><rect x="400" y="${190 + i * 110}" width="${value * 7}" height="46" fill="#35b5a2"/><text x="${416 + value * 7}" y="${223 + i * 110}" font-size="26" fill="#fff">${value}%</text>`,
      )
      .join("")}</svg>`,
  );

const FILES: Record<string, string> = {
  "mock/a.jpg": slide("Checkout funnel, December", [["Cart", 100], ["Address", 62], ["Payment", 50], ["Order placed", 46]]),
  "mock/b.jpg": slide("checkout_v2 rollout", [["January 14", 20], ["January 18", 50], ["January 21", 100]]),
  // Served by the dev server only, so it never ships with the app.
  "mock/video.mp4": "/src/api/mock-assets/demo.mp4",
};
const SHOTS: Shot[] = [
  { at: 250, file: "shots/00-04-10.jpg", path: "mock/a.jpg" },
  { at: 2005, file: "shots/00-33-25.jpg", path: "mock/b.jpg" },
];

function daysAgo(days: number, hour: number, minute: number): string {
  const date = new Date();
  date.setDate(date.getDate() - days);
  date.setHours(hour, minute, 0, 0);
  return date.toISOString();
}

const CHAT_RUN: ClaudeRun = { seconds: 8.4, model: "claude-opus-5-6", effort: "medium", tokens: { input: 6, cacheRead: 41_880, cacheWrite: 1_204, output: 312 } };
const RECAP_RUN: Measurements["recap"] = {
  seconds: 74.2, model: "claude-opus-5-6", effort: "medium", tokens: { input: 14, cacheRead: 118_530, cacheWrite: 31_472, output: 3_906 }, screenshots: 2, note: null,
};
const MEASURED: Measurements = {
  transcriptSec: 6.8, recap: RECAP_RUN, speaking: { me: 604, others: 1_731 }, disk: { mediaBytes: 412_300_000, shotsBytes: 6_840_000 },
};
/** As in a meeting from before 0.4.0. */
const UNMEASURED: Measurements = { transcriptSec: null, recap: null, speaking: null, disk: { mediaBytes: 0, shotsBytes: 0 } };

function makeMeeting(id: string, title: string, startedAt: string, durationSec: number, extra: Partial<MeetingDetail> = {}): MeetingDetail {
  return {
    id, title, startedAt, durationSec,
    status: "ready", error: null, hasVideo: true, hasAudio: false, mediaKind: "video", importedAt: null,
    language: "en", segments: toSegments(EN.lines), recap: EN.recap, chat: [], shots: SHOTS,
    videoPath: "mock/video.mp4", audioPath: null, busy: false,
    chatRequests: [], chatSteps: [], chatText: "", saved: null, measurements: MEASURED,
    ...extra,
  };
}

const message = (role: ChatMessage["role"], text: string, extra: Partial<ChatMessage> = {}): ChatMessage => ({
  role, text, at: new Date().toISOString(), attachments: [], steps: [], files: [], run: null, ...extra,
});

const CLAUDE_ERROR = "Claude has reached its usage limit. Try again after 15:00.";

function seed(): MeetingDetail[] {
  return [
    makeMeeting("m1", "Sprint planning 2.4: new checkout", daysAgo(0, 9, 32), 2832, {
      chat: [
        { role: "user", text: "What do I need to do, and by when?", at: daysAgo(0, 10, 30), attachments: [], steps: [], files: [], run: null },
        { role: "assistant", text: "You have **two things** to do:\n\n- Write the plan for turning the flag off and decide who is on call, due Friday, January 8 [36:45].\n- Ask the support team who answers tickets during the first two days of the rollout [41:15]. No date was set for this one.", at: daysAgo(0, 10, 31), attachments: [], steps: [], files: [], run: CHAT_RUN },
      ],
    }),
    makeMeeting("m2", "1:1 with Ingrid", daysAgo(1, 16, 0), 1710),
    makeMeeting("m3", "Customer demo: Halden Freight", daysAgo(1, 10, 5), 4380, { status: "recap_failed", error: CLAUDE_ERROR, recap: null, measurements: { ...MEASURED, recap: null } }),
    makeMeeting("m4", VI.title, daysAgo(4, 14, 0), 1260, { language: "vi", segments: toSegments(VI.lines), recap: VI.recap, shots: [] }),
    makeMeeting("m5", "Senior Flutter interview: Oluwaseun Adeyemi-Lindqvist, technical round", daysAgo(6, 9, 0), 3660),
    makeMeeting("m6", "Apple Pay contract with the payment provider", daysAgo(38, 15, 30), 2460, { hasVideo: false, videoPath: null, measurements: { ...UNMEASURED, speaking: MEASURED.speaking } }),
    makeMeeting("m7", "November retro", daysAgo(40, 17, 0), 2940, { hasVideo: false, videoPath: null, measurements: UNMEASURED }),
  ];
}

const scripts = () =>
  SCRIPTS.map(({ language, title, lines, recap }, i) =>
    makeMeeting(`s${i}`, title, daysAgo(0, 15 + i, 0), 900, { language, segments: toSegments(lines), recap, shots: [] }),
  );

export function createMockApi(): Api {
  const query = new URLSearchParams(window.location.search);
  const scenario = query.get("scenario") ?? "";
  const machine: Language = query.get("lang") === "vi" ? "vi" : "en";
  const store = new Map((scenario === "empty" ? [] : [...seed(), ...(scenario === "scripts" ? scripts() : [])]).map((m) => [m.id, m]));
  const listeners = new Map<string, Set<(payload: never) => void>>();
  const cancelled = new Set<string>();
  /** Open requests, by request id; null means the turn was stopped. */
  const waiting = new Map<string, (answer: ChatAnswer | null) => void>();
  const always = new Set<string>();
  let settings: Settings = { glossary: "PostHog\nHalden Freight\ncheckout_v2, p95, Priya Raman", videoRetentionDays: 30, chatModel: "default", chatMode: "edits", recapModel: "default", recapEffort: "default", saveFolder: scenario === "saves" || scenario === "save-error" ? "/Users/demo/Documents/Meetings" : null, language: null, askLanguage: scenario !== "no-ask" && scenario !== "fixed-missing", meetingLanguage: scenario === "empty" ? null : scenario === "last-spanish" ? "es" : scenario === "fixed-missing" ? "de" : "en", autoUpdate: true };
  let active: MeetingDetail | null = null;
  let timer = 0;
  let importing: ImportProgress | null = null;
  let importCancelled = false;
  let stopDownload: (() => void) | null = null;
  let downloads = 0;

  const status: AppStatus = {
    screen: scenario === "no-permission" ? "undetermined" : "granted",
    mic: scenario === "no-permission" || scenario === "no-mic" ? "undetermined" : "granted",
    claude: scenario === "no-claude" || scenario === "setup-error" ? "missing" : scenario === "logged-out" ? "logged_out" : "ready",
    displays: [
      { id: 1, name: "MacBook display", width: 1512, height: 982, isMain: true },
      { id: 2, name: "DELL U2723QE", width: 2560, height: 1440, isMain: false },
    ],
    activeMeetingId: null,
    importing: null,
    freeDiskBytes: scenario === "low-disk" ? 1.8e9 : 84e9,
  };

  function emit<K extends keyof Events>(event: K, payload: Events[K]) {
    listeners.get(event)?.forEach((handler) => handler(payload as never));
  }
  const language = () => settings.language ?? machine;
  const { refresh: refreshUpdate, ...updates } = createMockUpdates(scenario, language, () => active !== null, (info) => emit("update:changed", info));
  const summary = ({ id, title, startedAt, durationSec, status, error, hasVideo, hasAudio, mediaKind, importedAt, language }: MeetingDetail): Meeting => ({
    id, title, startedAt, durationSec, status, error, hasVideo, hasAudio, mediaKind, importedAt, language,
  });
  const find = (id: string) => {
    const meeting = store.get(id);
    if (!meeting) throw "This meeting could not be found.";
    return meeting;
  };
  const update = (meeting: MeetingDetail, patch: Partial<MeetingDetail>) => {
    Object.assign(meeting, patch);
    emit("meeting:updated", summary(meeting));
  };

  let setup: ClaudeSetup = { phase: "idle", message: null, canReopen: false };
  /** A newer run or a cancel makes older timers give up. */
  let setupRun = 0;
  const show = (phase: ClaudeSetup["phase"], extra: Partial<ClaudeSetup> = {}) => {
    setup = { phase, message: null, canReopen: false, ...extra };
    emit("claude:setup", { ...setup });
  };
  const connected = () => {
    status.claude = "ready";
    show("done");
  };

  async function connect() {
    const run = ++setupRun;
    const stale = () => run !== setupRun;
    show("checking");
    await wait(300);
    if (status.claude === "missing") {
      if (stale()) return;
      show("installing");
      await wait(2500);
      if (scenario === "setup-error" && !stale()) return show("error", { message: "Could not reach Claude. Check your connection and try again." });
    }
    if (stale()) return;
    show("signing_in");
    await wait(600);
    if (stale()) return;
    show("signing_in", { canReopen: true });
    await wait(9000);
    if (!stale()) connected();
  }

  async function stream(id: string, kind: "recap" | "chat", text: string): Promise<string> {
    let sent = "";
    for (const piece of text.match(/\S+\s*/g) ?? []) {
      if (cancelled.has(id)) break;
      await wait(45);
      sent += piece;
      if (kind === "chat") find(id).chatText += piece;
      emit("claude:delta", { meetingId: id, kind, text: piece });
    }
    return sent;
  }

  const recapRun = (model: RecapModel, effort: RecapEffort): Measurements["recap"] =>
    scenario === "recap-note"
      ? { ...RECAP_RUN!, note: "Your Claude plan does not include this model, so Claude Code chose one." }
      : { ...RECAP_RUN!, model: { default: "claude-opus-5-6", opus: "claude-opus-5-6", sonnet: "claude-sonnet-4-6", haiku: "claude-haiku-4-5" }[model], effort: effort === "default" ? "medium" : effort };

  async function writeRecap(meeting: MeetingDetail, model = settings.recapModel, effort = settings.recapEffort) {
    cancelled.delete(meeting.id);
    update(meeting, { status: "recapping", busy: true, error: null });
    await wait(600);
    await stream(meeting.id, "recap", "Reading the transcript. There are three main topics: the checkout funnel, the one-page design, and the rollout plan. Looking at two screenshots for the numbers. Checking the timestamps, then writing the recap.");
    const error = cancelled.has(meeting.id)
      ? "Stopped, as you asked."
      : status.claude === "missing"
        ? "Claude Code was not found on this computer."
        : scenario === "failed" || status.claude === "logged_out"
          ? CLAUDE_ERROR
          : null;
    update(meeting, error
      ? { status: "recap_failed", error, busy: false }
      : { status: "ready", recap: (meeting.language === "vi" ? VI : EN).recap.replace(/^# .*$/m, `# ${meeting.title}`), busy: false, measurements: { ...meeting.measurements, recap: recapRun(model, effort) } });
    emit("claude:done", { meetingId: meeting.id, kind: "recap", error });
  }

  function saveCopy(meeting: MeetingDetail) {
    if (!settings.saveFolder) return;
    if (scenario === "save-error") return update(meeting, { saved: { path: settings.saveFolder, pending: false, error: `The folder ${settings.saveFolder} could not be found.` } });
    const pending = meeting.status === "transcribing" || meeting.status === "recapping";
    const path = `${settings.saveFolder}/2026-12-30 09-32 ${meeting.title.replace(/[:/]/g, "_")}`;
    update(meeting, { saved: { path, pending, error: null } });
    if (pending) void wait(6000).then(() => update(meeting, { saved: { path, pending: false, error: null } }));
  }

  const inspect = (path: string) => {
    if (scenario === "import-error") throw "This file has no sound that can be read, so there is nothing to transcribe.";
    const title = (path.split("/").pop() ?? "").replace(/\.[^.]*$/, "").replaceAll("_", " ");
    return { title, mediaKind: scenario === "import-video" ? "video" as const : "audio" as const, durationSec: 2832 };
  };

  async function runImport(meeting: MeetingDetail, now: ImportProgress) {
    const segments = toSegments((meeting.language === "vi" ? VI : EN).lines).map((s): Segment => ({ ...s, speaker: "unknown" }));
    const stopAt = scenario === "import-fail" ? Math.ceil(segments.length / 2) : segments.length;
    for (const [i, segment] of segments.entries()) {
      // A recording goes first.
      do {
        await wait(400);
        if (now.paused !== !!active) emit("import:progress", { ...Object.assign(now, { paused: !!active }) });
      } while (now.paused && !importCancelled);
      if (importCancelled || i >= stopAt) break;
      meeting.segments.push(segment);
      emit("transcript:segment", { meetingId: meeting.id, segment });
      now.fraction = (i + 1) / segments.length;
      emit("import:progress", { ...now });
    }
    const outcome = importCancelled ? "cancelled" : scenario === "import-fail" ? "failed" : "done";
    importing = null;
    if (outcome !== "done") store.delete(meeting.id);
    emit("import:ended", { meetingId: meeting.id, outcome, error: outcome === "failed" ? "This file is damaged: it cannot be read past 00:21:40" : null });
    if (outcome === "done") {
      meeting.measurements = { ...meeting.measurements, transcriptSec: 96.5 };
      void wait(300).then(() => saveCopy(meeting));
      void writeRecap(meeting);
    }
  }

  function putStep(meeting: MeetingDetail, step: ChatStep) {
    meeting.chatSteps = [...meeting.chatSteps.filter((s) => s.id !== step.id), step];
    emit("chat:step", { meetingId: meeting.id, step });
  }
  async function doStep(meeting: MeetingDetail, label: string, detail: string, ms = 900) {
    if (cancelled.has(meeting.id)) return;
    const step = { id: crypto.randomUUID(), label, detail };
    putStep(meeting, { ...step, status: "running" });
    await wait(ms);
    putStep(meeting, { ...step, status: cancelled.has(meeting.id) ? "error" : "ok" });
  }
  async function ask(meeting: MeetingDetail, request: ChatRequest): Promise<ChatAnswer | null> {
    if (cancelled.has(meeting.id)) return null;
    meeting.chatRequests = [...meeting.chatRequests, request];
    emit("chat:request", { meetingId: meeting.id, request });
    const answer = await new Promise<ChatAnswer | null>((resolve) => waiting.set(request.id, resolve));
    waiting.delete(request.id);
    meeting.chatRequests = meeting.chatRequests.filter((r) => r.id !== request.id);
    emit("chat:request-closed", { meetingId: meeting.id, requestId: request.id });
    return answer;
  }

  async function runTurn(meeting: MeetingDetail, text: string, options: ChatOptions) {
    const { id } = meeting;
    const files: ChatFile[] = [];
    const say = (words: string) => stream(id, "chat", words);
    let recap = meeting.recap;
    await wait(700);
    if (/excel|xlsx/i.test(text)) {
      await doStep(meeting, "Read file", "recap.md", 600);
      await doStep(meeting, "Read file", "transcript.md", 600);
      const step = { id: crypto.randomUUID(), label: "Run a command", detail: EXPORT_COMMAND };
      if (!cancelled.has(id)) putStep(meeting, { ...step, status: "running" });
      const free = options.mode === "auto" || always.has(id);
      const answer: ChatAnswer | null = free
        ? { kind: "permission", decision: "allow" }
        : await ask(meeting, { id: crypto.randomUUID(), kind: "permission", title: "Run a command", detail: EXPORT_COMMAND, canAlways: true });
      const allowed = answer?.kind === "permission" && answer.decision !== "deny" && !cancelled.has(id);
      if (allowed) await wait(900);
      if (answer) putStep(meeting, { ...step, status: allowed ? "ok" : "error" });
      if (allowed) {
        await doStep(meeting, "Read file", "action-items.xlsx", 600);
        files.push({ name: "action-items.xlsx", path: "/Users/demo/meeting/action-items.xlsx", bytes: 8_640 });
        await say("Exported **4 action items** to Excel.\n\n| Task | Owner | Due |\n| --- | --- | --- |\n| Filter duplicate events | Priya | Dec 31 |\n| Update the prototype | Ingrid | Jan 4 |\n| Cache shipping rates | Mateo | Jan 6 |\n| Plan for turning the flag off | Me | Jan 8 |\n\nTo use it in Google Sheets, paste this formula:\n\n```\n=IMPORTRANGE(\"action-items\"; \"A1:C5\")\n```\n");
      } else if (answer) {
        await say("You didn’t allow the command, so I haven’t made the file. I can put the action items in a table in the recap instead, which needs no command.");
      }
    } else if (/email/i.test(text)) {
      await doStep(meeting, "Read file", "recap.md");
      const answer = await ask(meeting, {
        id: crypto.randomUUID(),
        kind: "question",
        questions: [
          { question: "Who is this email for?", header: "Recipients", multiSelect: false, options: [
            { label: "The project team", description: "Priya, Mateo, Ingrid" },
            { label: "Leadership", description: "Shorter, with a focus on the release date and the risks" },
          ] },
          { question: "What should it include?", header: "Content", multiSelect: true, options: [
            { label: "Decisions", description: "" },
            { label: "Action items", description: "" },
            { label: "Open questions", description: "" },
          ] },
        ],
      });
      if (answer?.kind === "question") {
        const [to, parts] = Object.values(answer.answers);
        await say(`**Subject:** Sprint 2.4: what we decided\n\nFor: ${to}\n\nThe one-page checkout ships on January 14, to 20% of users for the first two days [33:20]. Included: ${parts}.`);
      }
    } else if (/\b(edit|change|shorten|add|fix)\b/i.test(text)) {
      await doStep(meeting, "Read file", "recap.md");
      await doStep(meeting, "Edit file", "recap.md");
      await say("I edited the recap: the release is now **Thursday, January 14 at 10:00**, and you are named as the one who settles the support schedule [41:15].");
      recap = recap
        ?.replace("**Thursday, January 14**", "**Thursday, January 14 at 10:00**")
        .replace("- Who answers support tickets during the first two days of the rollout [41:15].", "- Who answers support tickets during the first two days of the rollout. You will settle it [41:15].") ?? null;
    } else {
      await say("**Two things** are still open:\n\n- Who answers support tickets during the first two days of the rollout [41:15].\n- Whether to announce the new checkout with a push notification [43:00].\n\nAlso, the shipping cache does not yet handle rates that change during the day [21:48].");
    }
    const steps = meeting.chatSteps.map((s): ChatStep => (s.status === "running" ? { ...s, status: "error" } : s));
    if (meeting.chatText || steps.length > 0) meeting.chat.push(message("assistant", meeting.chatText, { steps, files, run: cancelled.has(id) ? null : CHAT_RUN }));
    Object.assign(meeting, { busy: false, chatText: "", chatSteps: [], chatRequests: [] });
    if (recap !== meeting.recap && !cancelled.has(id)) update(meeting, { recap });
    emit("claude:done", { meetingId: id, kind: "chat", error: null });
  }

  return {
    getStatus: async () => {
      await wait(150);
      return { ...status, activeMeetingId: active?.id ?? null, importing: importing && { ...importing } };
    },
    requestPermission: async (kind) => {
      await wait(500);
      status[kind] = kind === "screen" ? "denied" : "granted";
      return status[kind];
    },
    openPrivacySettings: async (kind) => {
      await wait(800);
      status[kind] = "granted";
    },

    startRecording: async (_displayId, language) => {
      await wait(500);
      if (!isInstalled(language)) throw "This language has not been downloaded yet.";
      settings = { ...settings, meetingLanguage: language };
      const { lines, untitled } = language === "vi" ? VI : EN;
      const now = new Date();
      const meeting = makeMeeting(`r${now.getTime()}`, `${untitled} ${now.getHours()}:${String(now.getMinutes()).padStart(2, "0")}`, now.toISOString(), 0, {
        language, status: "recording", segments: [], recap: null, shots: [], videoPath: null, hasVideo: false, measurements: UNMEASURED,
      });
      store.set(meeting.id, meeting);
      active = meeting;
      const started = performance.now();
      let next = 0;
      timer = window.setInterval(() => {
        const elapsedSec = (performance.now() - started) / 1000;
        meeting.durationSec = elapsedSec;
        const mine = lines[next % lines.length]![1] === "me";
        const voice = () => 0.04 + Math.random() * 0.3;
        emit("recording:tick", { meetingId: meeting.id, elapsedSec, micLevel: mine ? voice() : 0.002, systemLevel: mine ? 0.002 : voice() });
        if (elapsedSec > 2 + next * 2.4) {
          const [, speaker, text] = lines[next % lines.length]!;
          const segment: Segment = { start: Math.max(0, elapsedSec - 2), end: elapsedSec, speaker, text };
          meeting.segments.push(segment);
          emit("transcript:segment", { meetingId: meeting.id, segment });
          next += 1;
        }
      }, 200);
      return summary(meeting);
    },
    stopRecording: async () => {
      if (!active) throw "Nothing is being recorded.";
      const meeting = active;
      window.clearInterval(timer);
      await wait(700);
      active = null;
      update(meeting, { status: "transcribing", hasVideo: true, videoPath: "mock/video.mp4" });
      void wait(300).then(() => saveCopy(meeting));
      void wait(2500).then(() => writeRecap(Object.assign(meeting, { measurements: { ...MEASURED, recap: null }, shots: meeting.language === "vi" ? [] : SHOTS })));
      return summary(meeting);
    },
    discardRecording: async () => {
      window.clearInterval(timer);
      await wait(300);
      if (active) store.delete(active.id);
      active = null;
    },

    pickMediaFile: async () => {
      await wait(400);
      return "/Users/demo/Downloads/Weekly_sync_December.m4a";
    },
    inspectFile: async (path) => {
      await wait(300);
      return inspect(path);
    },
    importFile: async (path, language) => {
      await wait(400);
      if (!isInstalled(language)) throw "This language has not been downloaded yet.";
      if (active) throw "A meeting is being recorded. Import the file when it is over.";
      if (importing) throw "Another file is being imported. Wait for it to finish, or cancel it.";
      const { title, mediaKind, durationSec } = inspect(path);
      const video = mediaKind === "video";
      const meeting = makeMeeting(`i${Date.now()}`, title, daysAgo(3, 11, 15), durationSec, {
        language, status: "transcribing", segments: [], recap: null, importedAt: new Date().toISOString(), mediaKind,
        hasVideo: video, hasAudio: !video, shots: video ? SHOTS : [], videoPath: video ? "mock/video.mp4" : null, audioPath: video ? null : "mock/video.mp4",
        measurements: { ...UNMEASURED, disk: MEASURED.disk },
      });
      store.set(meeting.id, meeting);
      importCancelled = false;
      importing = { meetingId: meeting.id, fraction: 0, paused: false };
      void runImport(meeting, importing);
      return summary(meeting);
    },
    cancelImport: async () => {
      importCancelled = true;
      while (importing) await wait(50);
    },
    // A browser does not tell where a file is, so the path is made up from its name.
    onFileDrag: (handler) => {
      const off = new AbortController();
      const names = (e: DragEvent) => [...(e.dataTransfer?.files ?? [])].map((f) => `/Users/demo/Downloads/${f.name}`);
      const listen = (type: "dragenter" | "dragover" | "dragleave" | "drop", act: (e: DragEvent) => void) =>
        window.addEventListener(type, (e) => { e.preventDefault(); act(e); }, { signal: off.signal });
      listen("dragenter", (e) => !e.relatedTarget && handler({ kind: "enter", paths: names(e).length > 0 ? names(e) : [...(e.dataTransfer?.items ?? [])].map((_, i) => `/Users/demo/Downloads/File ${i + 1}`) }));
      listen("dragover", () => {});
      listen("dragleave", (e) => !e.relatedTarget && handler({ kind: "leave" }));
      listen("drop", (e) => handler({ kind: "drop", paths: names(e) }));
      return () => off.abort();
    },

    listMeetings: async () => {
      await wait(250);
      if (scenario === "load-error") throw "The meetings folder could not be read.";
      return [...store.values()].map(summary);
    },
    getMeeting: async (id) => {
      await wait(150);
      return structuredClone(find(id));
    },
    renameMeeting: async (id, title) => {
      update(find(id), { title });
      return summary(find(id));
    },
    deleteMeeting: async (id) => {
      await wait(200);
      store.delete(id);
    },
    revealMeeting: async () => {
      throw "Folders only open in the real app.";
    },

    pickSaveFolder: async () => {
      await wait(400);
      return (settings.saveFolder = "/Users/demo/Documents/Meetings");
    },
    saveMeeting: async (id) => {
      await wait(900);
      settings.saveFolder ??= "/Users/demo/Documents/Meetings";
      saveCopy(find(id));
      return true;
    },
    revealSaved: async () => {
      throw "Folders only open in the real app.";
    },

    runRecap: async (id) => void writeRecap(find(id)),
    rewriteRecap: async (id, model, effort) => void writeRecap(find(id), model, effort),
    sendChat: async (id, text, options) => {
      const meeting = find(id);
      if (meeting.busy) throw "Claude is still answering. Wait for it, or press stop.";
      cancelled.delete(id);
      Object.assign(meeting, { busy: true, chatText: "", chatSteps: [], chatRequests: [] });
      meeting.chat.push(message("user", text, { attachments: options.attachments.map((path) => path.split("/").pop() ?? path) }));
      void runTurn(meeting, text, options);
    },
    answerChat: async (id, requestId, answer) => {
      await wait(200);
      const settle = waiting.get(requestId);
      if (!settle) throw "This request is already closed.";
      if (answer.kind === "permission" && answer.decision === "always") always.add(id);
      settle(answer);
    },
    cancelClaude: async (id) => {
      cancelled.add(id);
      for (const request of [...find(id).chatRequests]) waiting.get(request.id)?.(null);
    },
    pickFiles: async () => {
      await wait(200);
      return ["/Users/demo/Documents/shipping-rates-2027.pdf"];
    },
    saveAttachment: async (_id, name) => {
      await wait(400);
      return `/Users/demo/meeting/attachments/${name}`;
    },
    openFile: async () => {
      throw "Files only open in the real app.";
    },
    getClaudeSetup: async () => ({ ...setup }),
    setupClaude: async () => {
      if (!["checking", "installing", "signing_in"].includes(setup.phase)) void connect();
    },
    cancelClaudeSetup: async () => {
      setupRun += 1;
      show("idle");
    },
    submitClaudeCode: async (code) => {
      await wait(500);
      setupRun += 1;
      if (code.trim() === "wrong") show("error", { message: "That code is not right. Try again and copy the whole code from the page." });
      else connected();
    },
    reopenClaudeLogin: async () => {},
    openDesktopDownload: async () => {
      window.open("https://claude.com/download", "_blank", "noopener");
    },

    openInClaude: async (id) => {
      await wait(900);
      if (find(id).busy) throw "Claude is still answering in the app. Wait for it to finish, then try again.";
      throw "Could not open Claude Desktop. Install Claude Desktop and try again.";
    },

    listMeetingLanguages: async () => {
      await wait(80);
      return spokenLanguages();
    },
    prepareLanguage: async (code) => {
      const total = spokenLanguages().find((l) => l.code === code)?.downloadBytes ?? 0;
      let stopped = false;
      stopDownload = () => (stopped = true);
      downloads += 1;
      for (let received = 0; received < total; ) {
        await wait(120);
        if (stopped) throw "The download was stopped.";
        if (scenario === "download-error" && downloads === 1 && received > total * 0.4) throw "The connection was lost. Check your internet and try again.";
        received = Math.min(total, received + total / 22);
        emit("language:progress", { code, received, total });
      }
      install(code);
    },
    cancelLanguageDownload: async () => stopDownload?.(),
    getLanguage: async () => language(),
    getSettings: async () => {
      await wait(150);
      return { ...settings };
    },
    saveSettings: async (value) => {
      await wait(250);
      settings = { ...value };
      refreshUpdate();
    },
    resetSettings: () => wait(250),

    ...updates,

    fileUrl: (path) => FILES[path] ?? path,
    on: (event, handler) => {
      const set = listeners.get(event) ?? new Set();
      listeners.set(event, set);
      set.add(handler as (payload: never) => void);
      return () => void set.delete(handler as (payload: never) => void);
    },
  };
}
