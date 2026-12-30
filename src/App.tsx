import { useCallback, useEffect, useRef, useState, useSyncExternalStore, type CSSProperties } from "react";
import { api, type AppStatus, type LanguageCode } from "./api";
import { Icon } from "./components/Icon";
import { Button, ErrorNote } from "./components/ui";
import { DropTarget, ImportFile } from "./features/import/ImportFile";
import { useImportFlow } from "./features/import/useImportFlow";
import { IdleStage } from "./features/home/IdleStage";
import { MeetingList } from "./features/home/MeetingList";
import { MeetingScreen } from "./features/meeting/MeetingScreen";
import { LiveTranscript } from "./features/recording/LiveTranscript";
import { RecordingStage } from "./features/recording/RecordingStage";
import { useRecording } from "./features/recording/useRecording";
import { SettingsScreen } from "./features/settings/SettingsScreen";
import { UpdateNotice } from "./features/update/UpdateNotice";
import { VersionLabel } from "./features/update/VersionLabel";
import { errorText } from "./lib/errors";
import { useApiEvent, useWindowFocus } from "./lib/hooks";
import { noteImport } from "./lib/importing";
import { htmlLang, nativeName, useLanguages } from "./lib/languages";
import { currentLanguage, onLanguageChange, t } from "./strings";

type Route = { name: "home" } | { name: "settings"; section?: "updates" } | { name: "meeting"; id: string; notice?: string };

export function App() {
  // Every screen is below this component, so all of them switch together.
  const language = useSyncExternalStore(onLanguageChange, currentLanguage);
  const { languages } = useLanguages();
  const [route, setRoute] = useState<Route>({ name: "home" });
  const [status, setStatus] = useState<AppStatus | null>(null);
  const [statusError, setStatusError] = useState<string | null>(null);
  const [toast, setToast] = useState<{ message: string; title?: string } | null>(null);
  const [flood, setFlood] = useState<CSSProperties>({});
  const attached = useRef(false);

  const recording = useRecording((id, notice) => setRoute({ name: "meeting", id, notice }));
  const { attach } = recording;

  const refresh = useCallback(async () => {
    try {
      const next = await api.getStatus();
      setStatus(next);
      setStatusError(null);
      noteImport(next.importing);
      // Only on launch: later the UI already knows about its own recording.
      if (!attached.current && next.activeMeetingId) void attach(next.activeMeetingId);
      attached.current = true;
    } catch (e) {
      setStatusError(errorText(e));
    }
  }, [attach]);
  // Again in a new language: the backend names some of the screens.
  useEffect(() => void refresh(), [refresh, language]);
  useWindowFocus(() => void refresh());
  useApiEvent("claude:setup", ({ phase }) => {
    if (phase !== "done") return;
    // Shown as connected at once; the check behind it takes a moment.
    setStatus((s) => s && { ...s, claude: "ready" });
    void refresh();
  });

  const home = () => setRoute({ name: "home" });
  const active = recording.meeting;
  const fail = useCallback((message: string, title?: string) => setToast({ message, title }), []);
  const atHome = !active && recording.phase === "idle" && route.name === "home";
  const importFlow = useImportFlow({
    open: atHome,
    onStarted: (id) => setRoute({ name: "meeting", id }),
    onError: (message, title) => (message === null ? setToast(null) : fail(message, title)),
  });
  // Only true about a file held over the home screen.
  useEffect(() => {
    if (!atHome) setToast((said) => (said?.message === t.importing.busy || said?.message === t.importing.several ? null : said));
  }, [atHome]);
  useApiEvent("import:ended", ({ meetingId, outcome, error }) => {
    // No longer true.
    setToast((said) => (said?.message === t.importing.busy ? null : said));
    if (outcome === "done") return;
    // The meeting is gone. The reason is said wherever the user is by now, also while recording.
    setRoute((r) => (r.name === "meeting" && r.id === meetingId ? { name: "home" } : r));
    if (outcome === "failed") fail(error ?? t.common.unknownError, t.importing.failed);
  });

  const record = (displayId: number | null, language: LanguageCode, button: HTMLElement) => {
    const rect = button.getBoundingClientRect();
    const stage = button.closest("[data-stage]")?.getBoundingClientRect();
    setFlood({
      "--flood-r": `${rect.width / 2}px`,
      "--flood-x": `${rect.left + rect.width / 2 - (stage?.left ?? 0)}px`,
      "--flood-y": `${rect.top + rect.height / 2 - (stage?.top ?? 0)}px`,
    } as CSSProperties);
    void recording.start(displayId, language);
  };
  const stop = async () => {
    const meeting = await recording.stop();
    if (meeting) setRoute({ name: "meeting", id: meeting.id });
  };

  let screen;
  if (!active && route.name === "settings") screen = <SettingsScreen section={route.section} onBack={home} onError={fail} />;
  else if (!active && route.name === "meeting") {
    screen = <MeetingScreen key={route.id} id={route.id} notice={route.notice} claude={status?.claude} onBack={home} onError={fail} />;
  } else {
    screen = (
      <main className="split">
        <section data-stage className="relative flex min-h-0 flex-col overflow-hidden">
          {active && <div className="flood" style={flood} />}
          <header data-tauri-drag-region className={`relative flex h-(--titlebar-h) shrink-0 items-center pl-(--titlebar-inset) font-semibold ${active ? "text-white" : ""}`}>{t.appName}</header>
          <div className="scroll relative flex flex-1 px-6 pt-2 pb-6 [@media(max-height:660px)]:pb-3">
            <div className="m-auto flex w-full justify-center">
              {active ? (
                <RecordingStage recording={recording} meetingId={active.id} hasMic={status?.mic !== "denied" && status?.mic !== "undetermined"} claudeReady={status?.claude === "ready"} onStop={() => void stop()} />
              ) : (
                <IdleStage status={status} statusError={statusError} refresh={refresh} starting={recording.phase === "starting"} error={recording.error} onRecord={record} onError={fail} />
              )}
            </div>
          </div>
          {!active && (
            <>
              <ImportFile flow={importFlow} disabled={recording.phase !== "idle"} onOpen={(id) => setRoute({ name: "meeting", id })} />
              <VersionLabel disabled={recording.phase !== "idle"} onOpen={() => setRoute({ name: "settings", section: "updates" })} />
            </>
          )}
        </section>
        <section className="flex min-h-0 flex-col bg-side">
          <header data-tauri-drag-region className="flex h-(--titlebar-h) shrink-0 items-center justify-between pr-3 pl-6">
            <h2 data-tauri-drag-region className="font-semibold">{active ? t.recording.transcript : t.home.meetings}</h2>
            {active && <p title={t.meetingLanguage.label} className="pr-3 text-ink-2"><span className="sr-only">{t.meetingLanguage.label}: </span><bdi lang={htmlLang(active.language)}>{nativeName(languages, active.language)}</bdi></p>}
            {!active && <Button look="bare" disabled={recording.phase !== "idle"} onClick={() => setRoute({ name: "settings" })}><Icon name="settings" size={16} />{t.home.settings}</Button>}
          </header>
          {active ? <LiveTranscript segments={recording.segments} language={active.language} /> : (
            <>
              <div className="scroll min-h-0 flex-1 px-6 pt-3 pb-6"><MeetingList onOpen={(id) => recording.phase === "idle" && setRoute({ name: "meeting", id })} /></div>
              <UpdateNotice />
            </>
          )}
        </section>
      </main>
    );
  }

  // In Settings the last lines are the ones being read, so there it takes its own room instead of covering them.
  // The 10px more on the right are the scrollbar above it.
  const apart = !active && route.name === "settings";
  return (
    <div className="flex h-full flex-col">
      <div className="min-h-0 flex-1">{screen}</div>
      <DropTarget drop={importFlow.drop} />
      {toast && <div className={apart ? "mx-auto w-full max-w-[634px] shrink-0 pt-2 pr-[34px] pb-4 pl-6" : "fixed bottom-4 left-4 z-30 w-96 max-w-[calc(100vw-2rem)] rounded-lg shadow-float"}><ErrorNote title={toast.title} message={toast.message} onClose={() => setToast(null)} /></div>}
    </div>
  );
}
