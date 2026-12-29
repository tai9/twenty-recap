import { useCallback, useLayoutEffect, useRef, useState, type PointerEvent } from "react";
import { api, type AppStatus, type ChatOptions, type MeetingDetail } from "../../api";
import { Bars, Icon } from "../../components/Icon";
import { ConnectClaude, useClaudeSetup } from "../../components/ConnectClaude";
import { Button, ErrorNote } from "../../components/ui";
import { connectView } from "../../lib/claude";
import { errorText } from "../../lib/errors";
import { t } from "../../strings";
import { RequestCard } from "./ChatRequests";
import { AssistantTurn, UserTurn } from "./ChatTurn";
import { Composer } from "./Composer";
import { useChatOptions } from "./useChatOptions";
import type { MeetingState } from "./useMeetingDetail";

/** Part of the backend's message when Claude Desktop cannot be opened. */
const NO_DESKTOP = "Hãy cài Claude Desktop";

export function ChatPanel({ detail, state, claude, onJump, onError, onResize }: {
  detail: MeetingDetail;
  state: MeetingState;
  claude: AppStatus["claude"] | undefined;
  onJump: (s: number) => void;
  onError: (message: string) => void;
  onResize: (width: number | null) => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [atEnd, setAtEnd] = useState(true);
  const [opening, setOpening] = useState(false);
  const [openError, setOpenError] = useState<string | null>(null);
  const options = useChatOptions(onError);
  const { turn, error, send, answer } = state.chat;
  const { asked, requests } = turn;

  const settled = detail.status === "ready" || detail.status === "recap_failed";
  const answering = turn.running || (settled && detail.busy);
  const last = detail.chat[detail.chat.length - 1];
  const showAsked = asked !== null && !(last?.role === "user" && last.text === asked.text);
  const live = answering || turn.text !== "" || turn.steps.length > 0;
  const empty = detail.chat.length === 0 && !live;
  const pending = requests[0];
  const setup = useClaudeSetup();
  const view = connectView(claude, setup, error);

  const toEnd = useCallback(() => {
    if (box.current) box.current.scrollTop = box.current.scrollHeight;
  }, []);
  useLayoutEffect(() => {
    if (atEnd) toEnd();
  }, [detail.chat, turn, error, atEnd, toEnd]);

  const submit = (text: string, chosen: ChatOptions) => {
    setAtEnd(true);
    setOpenError(null);
    return send(text, chosen);
  };
  const suggest = (text: string) => void submit(text, { model: options.chatModel, mode: options.chatMode, attachments: [] });

  const openDesktop = async () => {
    setOpening(true);
    setOpenError(null);
    try {
      await api.openInClaude(detail.id);
    } catch (e) {
      setOpenError(errorText(e));
    } finally {
      setOpening(false);
    }
  };

  return (
    <aside aria-label={t.chat.title} className="@container relative flex min-h-0 min-w-0 flex-col bg-side">
      <Resizer onResize={onResize} />
      <header data-tauri-drag-region className="flex h-(--titlebar-h) shrink-0 items-center gap-2 pr-3 pl-4">
        <h2 data-tauri-drag-region className="flex-1 truncate font-semibold @max-[375px]:sr-only">{t.chat.title}</h2>
        <Button
          className="!h-7 !px-2.5 text-[13px] @max-[375px]:flex-1"
          title={answering ? t.chat.handoffBusy : t.chat.handoffHint}
          disabled={opening || answering || !settled}
          onClick={() => void openDesktop()}
        >
          {opening ? <Bars /> : <Icon name="external" size={15} />}
          {opening ? t.chat.handoffOpening : t.chat.handoff}
        </Button>
      </header>
      {openError && (
        <div className="px-3 pt-1 pb-2">
          <ErrorNote message={openError} onClose={() => setOpenError(null)}>
            {openError.includes(NO_DESKTOP) && (
              <Button look="strong" onClick={() => void api.openDesktopDownload().catch((e) => onError(errorText(e)))}>{t.chat.getDesktop}</Button>
            )}
          </ErrorNote>
        </div>
      )}
      <div
        ref={box}
        className="scroll min-h-0 flex-1 px-4 pt-2 pb-4"
        onScroll={(e) => {
          const el = e.currentTarget;
          setAtEnd(el.scrollHeight - el.scrollTop - el.clientHeight < 40);
        }}
      >
        {/* Without a recap the card is already in the recap tab next to this. */}
        {view !== "hidden" && (detail.recap || error) && (
          <div className="mb-4"><ConnectClaude view={view} setup={setup} relogin={claude === "ready"} className="bg-page" /></div>
        )}
        {!settled && <p className="text-ink-2">{detail.status === "recapping" ? t.chat.waitRecap : t.chat.waitTranscript}</p>}
        {settled && empty && claude === "ready" && (
          <>
            <p className="text-base leading-snug font-semibold">{t.chat.emptyTitle}</p>
            <p className="mt-1 text-ink-2">{t.chat.emptyBody}</p>
            <ul className="mt-4 space-y-1.5">
              {t.chat.suggestions.map((text) => (
                <li key={text}>
                  <button type="button" onClick={() => suggest(text)} className="w-full rounded-lg bg-hover px-3 py-2.5 text-left font-medium transition-colors hover:bg-line">{text}</button>
                </li>
              ))}
            </ul>
          </>
        )}
        <div role="log" aria-label={t.chat.title} aria-busy={answering} className="space-y-4">
          {detail.chat.map((m, i) =>
            m.role === "user" ? (
              <UserTurn key={i} text={m.text} attachments={m.attachments} />
            ) : (
              <AssistantTurn key={i} meetingId={detail.id} text={m.text} steps={m.steps} files={m.files} shots={detail.shots} onJump={onJump} onError={onError} />
            ),
          )}
          {showAsked && <UserTurn text={asked.text} attachments={asked.attachments} />}
          {live && <AssistantTurn meetingId={detail.id} text={turn.text} steps={turn.steps} shots={detail.shots} running={answering} onJump={onJump} onError={onError} />}
          {answering && !pending && !turn.text && !turn.steps.some((s) => s.status === "running") && (
            <p className="flex items-center gap-2 text-ink-2"><span className="text-signal-text"><Bars /></span>{t.chat.thinking}</p>
          )}
          {requests.map((request) => <RequestCard key={request.id} request={request} onAnswer={answer} />)}
          {!live && !error && settled && last?.role === "user" && <p className="text-ink-2">{t.chat.stopped}</p>}
        </div>
        {error && <div className="mt-4"><ErrorNote message={error} /></div>}
      </div>
      {pending && !atEnd && (
        <button type="button" onClick={toEnd} className="mx-3 mb-2 flex h-10 shrink-0 items-center gap-2 rounded-lg bg-signal px-3 font-semibold text-white hover:bg-signal-hover">
          <Icon name="warn" />
          <span className="flex-1 truncate text-left">{pending.kind === "permission" ? t.chat.pendingPermission : t.chat.pendingQuestion}</span>
          <span className="underline underline-offset-4">{t.chat.pendingShow}</span>
        </button>
      )}
      <Composer
        meetingId={detail.id}
        options={options}
        answering={answering}
        canSend={settled && !answering}
        onSend={submit}
        onStop={() => void api.cancelClaude(detail.id).catch((e) => onError(errorText(e)))}
        onError={onError}
      />
    </aside>
  );
}

/** Drag, arrow keys, or double-click to go back to the automatic width. */
function Resizer({ onResize }: { onResize: (width: number | null) => void }) {
  const drag = (e: PointerEvent<HTMLDivElement>) => {
    if (e.currentTarget.hasPointerCapture(e.pointerId)) onResize(clampWidth(window.innerWidth - e.clientX));
  };
  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={t.chat.resize}
      title={t.chat.resize}
      tabIndex={0}
      onPointerDown={(e) => e.currentTarget.setPointerCapture(e.pointerId)}
      onPointerMove={drag}
      onDoubleClick={() => onResize(null)}
      onKeyDown={(e) => {
        const step = e.key === "ArrowLeft" ? 24 : e.key === "ArrowRight" ? -24 : 0;
        if (step) onResize(clampWidth((e.currentTarget.parentElement?.offsetWidth ?? 0) + step));
      }}
      className="absolute inset-y-0 -left-1 z-10 w-2 cursor-col-resize touch-none transition-colors outline-none hover:bg-control focus-visible:bg-signal active:bg-signal max-[719px]:hidden"
    />
  );
}

/** Same limits as .meeting-split, so the stored width is the one on screen. */
const clampWidth = (width: number) => Math.max(320, Math.min(width, window.innerWidth - 400));
