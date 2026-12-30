import { useCallback, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import { api, type AppStatus, type MediaKind, type MeetingDetail, type SavedCopy, type Settings } from "../../api";
import { Icon } from "../../components/Icon";
import { RecapChoice } from "../../components/RecapChoice";
import { Transcript } from "../../components/Transcript";
import { Button, Confirm, ErrorNote, Message, Skeleton } from "../../components/ui";
import { errorText } from "../../lib/errors";
import { useCopy } from "../../lib/hooks";
import { useImport } from "../../lib/importing";
import { htmlLang } from "../../lib/languages";
import { recapForClipboard } from "../../lib/recap";
import { readSettings } from "../../lib/settings";
import { formatDay, formatDuration, formatTime } from "../../lib/time";
import { t } from "../../strings";
import { ImportStrip } from "../import/ImportStrip";
import { ChatPanel } from "./ChatPanel";
import { MoreMenu } from "./MoreMenu";
import { RecapTab } from "./RecapTab";
import { useChatWidth } from "./useChatWidth";
import { useMeetingDetail } from "./useMeetingDetail";
import { PlayerTab, type Seek } from "./PlayerTab";

type Tab = "recap" | "transcript" | "player";
const TABS: Tab[] = ["recap", "transcript", "player"];

export function MeetingScreen({ id, notice, claude, onBack, onError }: {
  id: string; notice?: string; claude: AppStatus["claude"] | undefined; onBack: () => void; onError: (message: string) => void;
}) {
  const state = useMeetingDetail(id);
  const { detail } = state;
  const [tab, setTab] = useState<Tab>("recap");
  const [seek, setSeek] = useState<Seek | null>(null);
  const [asking, setAsking] = useState<"rewrite" | "remove" | null>(null);
  /** What was last chosen here; until then, what the settings say. */
  const [choice, setChoice] = useState<Pick<Settings, "recapModel" | "recapEffort"> | null>(null);
  const [removing, setRemoving] = useState(false);
  const [chatWidth, setChatWidth] = useChatWidth();
  const [renaming, setRenaming] = useState(false);
  const [saving, setSaving] = useState(false);
  const [hiddenCopy, setHiddenCopy] = useState<string | null>(null);
  const [showNotice, setShowNotice] = useState(true);
  const { copied, copy } = useCopy(onError);

  const running = useImport();
  const importing = running?.meetingId === id ? running : null;
  const canPlay = Boolean(detail?.videoPath ?? detail?.audioPath);
  const jump = useCallback(
    (at: number) => {
      setSeek((s) => ({ at, n: (s?.n ?? 0) + 1 }));
      setTab(canPlay ? "player" : "transcript");
    },
    [canPlay],
  );
  const openTab = (next: Tab) => {
    setSeek(null);
    setTab(next);
  };

  // The recap keeps its place while the user checks a moment in the video.
  const recapBox = useRef<HTMLDivElement>(null);
  const recapTop = useRef(0);
  useLayoutEffect(() => {
    if (tab === "recap" && recapBox.current) recapBox.current.scrollTop = recapTop.current;
  }, [tab]);

  const attempt = async (action: () => Promise<unknown>) => {
    try {
      await action();
    } catch (e) {
      onError(errorText(e));
    }
  };

  const back = <Button look="bare" onClick={onBack}><Icon name="back" size={16} />{t.meeting.back}</Button>;
  if (!detail) {
    return (
      <main className="flex h-full flex-col">
        <header data-tauri-drag-region className="flex h-(--titlebar-h) shrink-0 items-center pl-(--titlebar-inset)">{back}</header>
        <div className="max-w-xl p-6">
          {state.error ? <ErrorNote title={t.meeting.loadError} message={state.error} onRetry={() => void state.refetch()} /> : <Skeleton label={t.meeting.loading} rows={8} />}
        </div>
      </main>
    );
  }

  const save = (elsewhere: boolean) => {
    setSaving(true);
    void attempt(async () => {
      if (elsewhere && !(await api.pickSaveFolder())) return;
      if (!(await api.saveMeeting(id))) return;
      setHiddenCopy(null);
      await state.refetch();
    }).finally(() => setSaving(false));
  };
  const askRewrite = async () => {
    // Without the settings Claude Code chooses, as it would without this question.
    const settings = choice ?? (await readSettings().catch(() => null));
    setChoice({ recapModel: settings?.recapModel ?? "default", recapEffort: settings?.recapEffort ?? "default" });
    setAsking("rewrite");
  };
  const { saved } = detail;
  const settled = detail.status === "ready" || detail.status === "recap_failed";
  return (
    <main className="meeting-split" style={chatWidth === null ? undefined : ({ "--chat-w": `${chatWidth}px` } as CSSProperties)}>
      <div className="flex min-h-0 min-w-0 flex-col">
        <header data-tauri-drag-region className="flex h-(--titlebar-h) shrink-0 items-center gap-1 pr-3 pl-(--titlebar-inset)">
          {back}
          <span data-tauri-drag-region className="h-full flex-1" />
          {detail.recap && tab === "recap" && (
            <Button look="bare" title={t.meeting.copyRecap} onClick={() => void copy(recapForClipboard(detail.recap ?? ""))}>
              <Icon name={copied ? "check" : "copy"} size={16} />{copied ? t.common.copied : t.common.copy}
            </Button>
          )}
          <Button look="bare" title={t.meeting.saveHint(detail.mediaKind)} disabled={saving || importing !== null || detail.status === "recording"} onClick={() => save(false)}>
            <Icon name="folder" size={16} />{saving ? t.meeting.saving : t.meeting.save}
          </Button>
          <MoreMenu
            items={[
              { label: t.meeting.rename, run: () => setRenaming(true) },
              { label: t.meeting.reveal, run: () => void attempt(() => api.revealMeeting(id)) },
              { label: t.meeting.rewrite, disabled: !settled || detail.busy, run: () => void (detail.recap ? askRewrite() : attempt(state.runRecap)) },
              { label: t.meeting.remove, disabled: importing !== null, run: () => setAsking("remove") },
            ]}
          />
        </header>

        <div className="space-y-3 px-6 pt-2">
          <div>
            {renaming ? (
              <Rename
                title={detail.title}
                onDone={(title) => {
                  setRenaming(false);
                  if (title) void attempt(async () => { await api.renameMeeting(id, title); await state.refetch(); });
                }}
              />
            ) : (
              <h1 dir="auto" lang={htmlLang(detail.language)} className="wide selectable text-left text-[22px] leading-tight font-semibold break-words" onDoubleClick={() => setRenaming(true)}>{detail.title}</h1>
            )}
            <p className="mt-1 text-ink-2 tabular-nums first-letter:uppercase">{formatDay(detail.startedAt)}, {formatTime(detail.startedAt)}, {formatDuration(detail.durationSec)}</p>
            {detail.importedAt && <p className="text-ink-2 tabular-nums">{t.importing.imported(formatDay(detail.importedAt), formatTime(detail.importedAt))}</p>}
          </div>
          {importing && <ImportStrip now={importing} onError={onError} />}
          {notice && showNotice && <ErrorNote title={t.recording.interrupted} message={notice} onClose={() => setShowNotice(false)} />}
          {state.error && <ErrorNote message={state.error} onRetry={() => void state.refetch()} />}
          {saved && saved.path !== hiddenCopy && (
            <SavedNote saved={saved} busy={saving} onElsewhere={() => save(true)} onOpen={() => void attempt(() => api.revealSaved(id))} onClose={() => setHiddenCopy(saved.path)} />
          )}
          {asking === "rewrite" && choice && (
            <Confirm title={t.meeting.rewriteAsk} body={t.meeting.rewriteBody(detail.chat.length > 0)} confirm={t.meeting.rewriteConfirm} busy={!settled || detail.busy}
              onCancel={() => {
                setAsking(null);
                setChoice(null);
                // The menu that may have opened this is gone, and WebKit does not focus a clicked button.
                document.getElementById(tab === "recap" && document.getElementById("write-again") ? "write-again" : `tab-${tab}`)?.focus();
              }}
              onConfirm={() => { setAsking(null); openTab("recap"); if (recapBox.current) recapBox.current.scrollTop = 0; void attempt(() => state.rewriteRecap(choice.recapModel, choice.recapEffort)); }}>
              <RecapChoice model={choice.recapModel} effort={choice.recapEffort} onChange={(patch) => setChoice({ ...choice, ...patch })} />
            </Confirm>
          )}
          {asking === "remove" && (
            <Confirm title={t.meeting.removeAsk} body={t.meeting.removeBody(detail.mediaKind)} confirm={t.meeting.removeConfirm} busy={removing} onCancel={() => setAsking(null)}
              onConfirm={() => {
                setRemoving(true);
                void attempt(async () => { await api.deleteMeeting(id); onBack(); }).finally(() => setRemoving(false));
              }} />
          )}
          <Tabs tab={tab} media={detail.mediaKind} onChange={openTab} />
        </div>

        <div id="panel" role="tabpanel" aria-labelledby={`tab-${tab}`} className="min-h-0 flex-1 pt-4">
          <div ref={recapBox} hidden={tab !== "recap"} onScroll={(e) => { if (tab === "recap") recapTop.current = e.currentTarget.scrollTop; }} className="scroll h-full px-6 pb-10">
            <RecapTab detail={detail} importing={importing !== null} state={state} claude={claude} onJump={jump} onTranscript={() => openTab("transcript")}
              onRewrite={() => void askRewrite()} onRun={() => void attempt(state.runRecap)} onCancel={() => void attempt(() => api.cancelClaude(id))} />
          </div>
          {tab === "transcript" && <div className="scroll h-full px-6 pb-10"><TranscriptTab detail={detail} focusAt={seek?.at ?? null} onJump={jump} /></div>}
          {tab === "player" && <PlayerTab detail={detail} seek={seek} onJump={jump} />}
        </div>
      </div>
      <ChatPanel detail={detail} state={state} claude={claude} onJump={jump} onError={onError} onResize={setChatWidth} />
    </main>
  );
}

function SavedNote({ saved, busy, onElsewhere, onOpen, onClose }: {
  saved: SavedCopy; busy: boolean; onElsewhere: () => void; onOpen: () => void; onClose: () => void;
}) {
  const elsewhere = <Button look={saved.error ? "strong" : "bare"} className="h-9" disabled={busy} onClick={onElsewhere}>{t.meeting.changeFolder}</Button>;
  if (saved.error) return <ErrorNote title={t.meeting.saveFailed} message={saved.error} onClose={onClose}>{elsewhere}</ErrorNote>;
  return (
    <div role="status" className="flex flex-wrap items-center gap-x-3 gap-y-2 rounded-lg bg-side p-3">
      <Icon name="check" />
      <div className="min-w-48 flex-1">
        <p className="font-medium break-words" title={saved.path}>{t.meeting.savedTo(folderAbove(saved.path))}</p>
        {saved.pending && <p className="text-ink-2">{t.meeting.savedPending}</p>}
      </div>
      <div className="flex gap-1">
        {elsewhere}
        <Button onClick={onOpen}>{t.meeting.reveal}</Button>
        <Button look="bare" className="h-9" aria-label={t.common.close} onClick={onClose}><Icon name="close" size={16} /></Button>
      </div>
    </div>
  );
}

/** The name of the folder the user picked, on either system. */
function folderAbove(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).at(-2) ?? path;
}

function TranscriptTab({ detail, focusAt, onJump }: { detail: MeetingDetail; focusAt: number | null; onJump: (s: number) => void }) {
  if (detail.segments.length > 0) return <Transcript segments={detail.segments} language={detail.language} focusAt={focusAt} onJump={onJump} />;
  return detail.status === "transcribing" ? <Message title={t.meeting.transcriptPending} /> : <Message title={t.meeting.noTranscriptTitle} body={t.meeting.noTranscriptBody} />;
}

function Tabs({ tab, media, onChange }: { tab: Tab; media: MediaKind; onChange: (tab: Tab) => void }) {
  return (
    <div
      role="tablist"
      aria-label={t.meeting.tabsLabel}
      className="flex gap-5 border-b border-line"
      onKeyDown={(e) => {
        const step = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
        if (!step) return;
        const next = TABS[(TABS.indexOf(tab) + step + TABS.length) % TABS.length]!;
        onChange(next);
        document.getElementById(`tab-${next}`)?.focus();
      }}
    >
      {TABS.map((name) => (
        <button
          key={name}
          id={`tab-${name}`}
          type="button"
          role="tab"
          aria-selected={name === tab}
          aria-controls="panel"
          tabIndex={name === tab ? 0 : -1}
          onClick={() => onChange(name)}
          className={`-mb-px h-9 border-b-2 font-medium ${name === tab ? "border-signal text-ink" : "border-transparent text-ink-2 hover:text-ink"}`}
        >
          {t.meeting.tabs[name === "player" ? media : name]}
        </button>
      ))}
    </div>
  );
}

function Rename({ title, onDone }: { title: string; onDone: (title: string | null) => void }) {
  const [value, setValue] = useState(title);
  const closed = useRef(false);
  const finish = (next: string | null) => {
    if (closed.current) return;
    closed.current = true;
    onDone(next && next.trim() && next.trim() !== title ? next.trim() : null);
  };
  return (
    <input
      autoFocus
      dir="auto"
      aria-label={t.meeting.renameLabel}
      value={value}
      onFocus={(e) => e.target.select()}
      onChange={(e) => setValue(e.target.value)}
      onBlur={() => finish(value)}
      onKeyDown={(e) => {
        if (e.key === "Enter" && !e.nativeEvent.isComposing && e.keyCode !== 229) finish(value);
        if (e.key === "Escape") finish(null);
      }}
      className="wide -mx-2 w-full rounded-md bg-side px-2 text-left text-[22px] leading-tight font-semibold"
    />
  );
}
