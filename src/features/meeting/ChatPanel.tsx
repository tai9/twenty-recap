import { useLayoutEffect, useRef, useState } from "react";
import { api, type AppStatus, type ChatMessage, type MeetingDetail } from "../../api";
import { Bars, Icon } from "../../components/Icon";
import { Markdown } from "../../components/Markdown";
import { ClaudeSteps } from "../../components/Setup";
import { Button, ErrorNote } from "../../components/ui";
import { errorText } from "../../lib/errors";
import { t } from "../../strings";
import type { MeetingState } from "./useMeetingDetail";

export function ChatPanel({ detail, state, claude, onJump, onError }: {
  detail: MeetingDetail; state: MeetingState; claude: AppStatus["claude"] | undefined; onJump: (s: number) => void; onError: (message: string) => void;
}) {
  const [draft, setDraft] = useState("");
  const box = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLTextAreaElement>(null);
  const follow = useRef(true);
  const { asked, reply, chatError } = state;

  const settled = detail.status === "ready" || detail.status === "recap_failed";
  // `busy` without a question of ours: Claude was already answering when this page opened.
  const answering = asked !== null || reply !== "" || (settled && detail.busy);
  const canSend = settled && !answering;
  const last = detail.chat[detail.chat.length - 1];
  const showAsked = asked !== null && !(last?.role === "user" && last.text === asked);
  const empty = detail.chat.length === 0 && !answering;

  useLayoutEffect(() => {
    if (follow.current && box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [detail.chat, reply, asked, chatError]);
  useLayoutEffect(() => {
    const el = input.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 140)}px`;
  }, [draft]);

  // Held while the terminal opens, so a second click does not open a second session.
  const [opening, setOpening] = useState(false);
  const handoff = async () => {
    setOpening(true);
    try {
      await api.continueInClaude(detail.id);
    } catch (e) {
      onError(errorText(e));
    } finally {
      setOpening(false);
    }
  };

  const send = (text: string) => {
    if (!text.trim() || !canSend) return;
    follow.current = true;
    setDraft("");
    void state.send(text.trim());
  };

  return (
    <aside aria-label={t.chat.title} className="flex min-h-0 flex-col bg-side">
      <header data-tauri-drag-region className="flex h-(--titlebar-h) shrink-0 items-center justify-between gap-2 pr-2 pl-4">
        <h2 data-tauri-drag-region className="truncate font-semibold">{t.chat.title}</h2>
        <Button look="bare" title={t.chat.handoffHint} disabled={opening} onClick={() => void handoff()}>
          <Icon name="external" size={16} />{t.chat.handoff}
        </Button>
      </header>
      <div
        ref={box}
        className="scroll flex-1 px-4 pt-2 pb-4"
        onScroll={(e) => {
          const el = e.currentTarget;
          follow.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
        }}
      >
        {claude && claude !== "ready" && (
          <div className="mb-4">
            <p className="mb-2 font-semibold">{claude === "missing" ? t.claude.missingTitle : t.claude.loggedOutTitle}</p>
            <ClaudeSteps state={claude} />
          </div>
        )}
        {!settled && <p className="text-ink-2">{detail.status === "recapping" ? t.chat.waitRecap : t.chat.waitTranscript}</p>}
        {settled && empty && claude === "ready" && (
          <>
            <p className="text-base leading-snug font-semibold">{t.chat.emptyTitle}</p>
            <p className="mt-1 text-ink-2">{t.chat.emptyBody}</p>
            <ul className="mt-4 space-y-1.5">
              {t.chat.suggestions.map((text) => (
                <li key={text}>
                  <button type="button" onClick={() => send(text)} className="w-full rounded-lg bg-hover px-3 py-2.5 text-left font-medium transition-colors hover:bg-line">{text}</button>
                </li>
              ))}
            </ul>
          </>
        )}
        <div role="log" aria-label={t.chat.title} aria-busy={answering} className="space-y-4">
          {detail.chat.map((m, i) => <Bubble key={i} role={m.role} text={m.text} onJump={onJump} />)}
          {showAsked && <Bubble role="user" text={asked} onJump={onJump} />}
          {reply && <Bubble role="assistant" text={reply} onJump={onJump} />}
          {answering && !reply && <p className="flex items-center gap-2 text-ink-2"><span className="text-signal-text"><Bars /></span>{t.chat.thinking}</p>}
        </div>
        {chatError && <div className="mt-4"><ErrorNote message={chatError} /></div>}
      </div>
      <form
        className="m-3 mt-0 flex items-end gap-1.5 rounded-xl border border-control bg-page p-1.5 focus-within:border-ink"
        onSubmit={(e) => {
          e.preventDefault();
          send(draft);
        }}
      >
        <textarea
          ref={input}
          rows={1}
          aria-label={t.chat.label}
          placeholder={t.chat.placeholder}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            // Enter also ends a Vietnamese input method composition (229); that must not send.
            if (e.key !== "Enter" || e.shiftKey || e.nativeEvent.isComposing || e.keyCode === 229) return;
            e.preventDefault();
            send(draft);
          }}
          className="scroll min-w-0 flex-1 resize-none bg-transparent px-2 py-1.5 leading-5 outline-none"
        />
        {answering ? (
          <Button look="strong" className="w-9 !px-0" aria-label={t.chat.stop} title={t.chat.stop} onClick={() => void api.cancelClaude(detail.id).catch((e) => onError(errorText(e)))}>
            <Icon name="stop" size={16} />
          </Button>
        ) : (
          <Button type="submit" look="primary" className="w-9 !px-0" aria-label={t.chat.send} title={t.chat.send} disabled={!canSend || !draft.trim()}>
            <Icon name="send" />
          </Button>
        )}
      </form>
    </aside>
  );
}

function Bubble({ role, text, onJump }: Pick<ChatMessage, "role" | "text"> & { onJump: (s: number) => void }) {
  if (role === "user") {
    return (
      <div className="flex justify-end">
        <p className="selectable max-w-[88%] rounded-xl bg-ink px-3 py-2 break-words whitespace-pre-wrap text-on-ink"><span className="sr-only">{t.chat.you}: </span>{text}</p>
      </div>
    );
  }
  return <div><span className="sr-only">{t.chat.claude}: </span><Markdown text={text} onJump={onJump} /></div>;
}
