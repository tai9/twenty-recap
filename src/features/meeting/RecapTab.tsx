import { useRef } from "react";
import type { AppStatus, MeetingDetail } from "../../api";
import { ConnectClaude, useClaudeSetup } from "../../components/ConnectClaude";
import { Bars } from "../../components/Icon";
import { Markdown } from "../../components/Markdown";
import { Button, ErrorNote, Message } from "../../components/ui";
import { connectView } from "../../lib/claude";
import { htmlLang } from "../../lib/languages";
import { dropTitle } from "../../lib/recap";
import { CHANGED_CLASS } from "../../lib/remark";
import { t } from "../../strings";
import { MeasureNote } from "./MeasureNote";
import type { MeetingState } from "./useMeetingDetail";

export function RecapTab({ detail, importing, state, claude, onRun, onRewrite, onCancel, onTranscript, onJump }: {
  detail: MeetingDetail; importing: boolean; state: MeetingState; claude: AppStatus["claude"] | undefined; onRun: () => void; onRewrite: () => void; onCancel: () => void; onTranscript: () => void; onJump: (s: number) => void;
}) {
  const root = useRef<HTMLDivElement>(null);
  const { status, recap } = detail;
  const setup = useClaudeSetup();
  // A rewrite that failed leaves the recap from before in place, whatever the status says then.
  const failed = status === "recap_failed" || (status === "ready" && Boolean(recap) && detail.error !== null);
  const wanted = failed || (status === "ready" && !recap);
  const view = wanted ? connectView(claude, setup, detail.error) : "hidden";
  return (
    <div ref={root} className="mx-auto max-w-[70ch] space-y-5 text-[15px]">
      {(status === "transcribing" || status === "recording") && (
        // The strip above the tabs already says what is going on.
        importing ? <Message title={t.importing.recapLater} body={t.importing.recapLaterBody} /> : <Working title={t.meeting.transcribingTitle} body={t.meeting.transcribingBody} />
      )}
      {status === "recapping" && (
        <Working title={recap ? t.meeting.rewritingTitle : t.meeting.recappingTitle} body={t.meeting.recappingBody} progress={state.progress}>
          <Button onClick={onCancel}>{t.meeting.stopWriting}</Button>
          <Button look="bare" className="h-9" onClick={onTranscript}>{t.meeting.viewTranscript}</Button>
        </Working>
      )}
      {failed && recap && view !== "connected" && (
        <ErrorNote title={t.meeting.rewriteFailed} message={detail.error ?? t.common.unknownError}>
          <p>{t.meeting.rewriteFailedBody}</p>
          {view === "hidden" && <Button look="strong" className="mt-3" onClick={onRewrite}>{t.common.retry}</Button>}
        </ErrorNote>
      )}
      {failed && !recap && view !== "connected" && (
        <div>
          <ErrorNote title={t.meeting.failedTitle} message={detail.error ?? t.common.unknownError} onRetry={view === "hidden" ? onRun : undefined} />
          <p className="mt-3 flex items-center gap-2 text-ink-2">{t.meeting.failedBody}<Button look="bare" onClick={onTranscript}>{t.meeting.viewTranscript}</Button></p>
        </div>
      )}
      <ConnectClaude view={view} setup={setup} relogin={claude === "ready"}>
        <Button look="primary" onClick={onRun}>{t.meeting.writeRecap}</Button>
      </ConnectClaude>
      {status === "ready" && !recap && view !== "connected" && (
        <Message title={t.meeting.noRecapTitle}><Button look="primary" onClick={onRun}>{t.meeting.writeRecap}</Button></Message>
      )}
      {state.before && (
        <p role="status" className="sticky top-0 z-10 flex items-center justify-between rounded-lg bg-ink py-1 pr-1 pl-3 text-on-ink">
          {t.meeting.updated}
          <button type="button" className="h-8 rounded-md px-3 font-semibold underline underline-offset-4" onClick={() => root.current?.querySelector(`.${CHANGED_CLASS}`)?.scrollIntoView({ block: "center" })}>
            {t.meeting.showChange}
          </button>
        </p>
      )}
      {(status === "ready" || failed) && <MeasureNote detail={detail} onRewrite={recap ? onRewrite : undefined} />}
      {recap && <Markdown lang={htmlLang(detail.language)} text={dropTitle(recap, detail.title)} shots={detail.shots} before={state.before} onJump={onJump} />}
    </div>
  );
}

function Working({ title, body, progress, children }: { title: string; body: string; progress?: string; children?: React.ReactNode }) {
  return (
    <div className="rounded-xl bg-side p-5">
      <h2 role="status" className="flex items-center gap-3 text-lg font-semibold"><span className="text-signal-text"><Bars /></span>{title}</h2>
      <p className="mt-1 text-ink-2">{body}</p>
      {progress && (
        // Anchored to the bottom: the newest words stay in view.
        <div className="mt-4 flex max-h-24 flex-col justify-end overflow-hidden"><p dir="auto" className="whitespace-pre-wrap">{progress}</p></div>
      )}
      {children && <div className="mt-4 flex gap-2">{children}</div>}
    </div>
  );
}
