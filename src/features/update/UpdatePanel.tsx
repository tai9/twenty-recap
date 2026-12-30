import { useId, useState } from "react";
import { Bars, Icon } from "../../components/Icon";
import { Markdown } from "../../components/Markdown";
import { Button, Progress } from "../../components/ui";
import { megabytes } from "../../lib/languages";
import type { VersionState } from "../../lib/update";
import { t } from "../../strings";

const nowhere = () => {};

/** Null for a failed check: its message says it all. */
export function updateTitle(state: VersionState): string | null {
  if (state.kind !== "error") return t.update[state.kind](state.version);
  return state.version && t.update.failed(state.version);
}

/** One version on its way: what is going on, and the one thing to do about it. */
export function UpdatePanel({ state, problem, onInstall, onOpenPage, onDismiss }: {
  state: VersionState; problem: string | null; onInstall: () => void; onOpenPage: () => void; onDismiss?: () => void;
}) {
  const [reading, setReading] = useState(false);
  const id = useId();
  const { kind } = state;
  const notes = "notes" in state ? state.notes : null;
  const error = kind === "error";
  const title = updateTitle(state);
  const working = kind === "downloading" || kind === "installing";
  // Trying again in the same place would fail again: the message says where to move the app.
  const canInstall = !working && !(error && (state.reason === "location" || !state.version));
  const canOpenPage = error && state.reason !== "offline";
  return (
    <div className="flex items-start gap-2">
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-x-4 gap-y-2.5">
          <div role={error ? "alert" : undefined} className={error ? "w-full" : "min-w-52 flex-1"}>
            <p className={`flex items-start gap-2 ${title ? "font-semibold" : ""}`}>
              {working && <span className="mt-1 flex text-signal-text"><Bars /></span>}
              {error && <span className="mt-0.5 text-signal-text"><Icon name="warn" /></span>}
              {title ?? (error && state.message)}
            </p>
            {title && <p className={error ? "selectable" : "text-ink-2"}>{error ? state.message : t.update.body[kind]}</p>}
          </div>
          {(canInstall || notes || canOpenPage) && (
            <div className="flex flex-wrap gap-2">
              {canInstall && <Button look="strong" onClick={onInstall}>{error ? t.common.retry : t.update.install}</Button>}
              {notes && <Button look="bare" className="!h-9" aria-expanded={reading} aria-controls={`${id}-notes`} onClick={() => setReading(!reading)}>{t.update.notes}<span className={`-ml-1 text-ink-2 transition-transform ${reading ? "rotate-180" : ""}`}><Icon name="chevron" size={16} /></span></Button>}
              {canOpenPage && <Button look={canInstall ? "bare" : "quiet"} className="!h-9" onClick={onOpenPage}><Icon name="external" size={16} />{t.update.page}</Button>}
            </div>
          )}
        </div>
        {kind === "downloading" && (
          <div className="mt-2.5">
            <Progress label={t.update.progressLabel} received={state.received} total={state.total} text={t.update.progress(megabytes(state.received), state.total && megabytes(state.total))} />
          </div>
        )}
        {problem && <p role="alert" className="mt-2.5 flex items-start gap-2"><span className="mt-0.5 text-signal-text"><Icon name="warn" size={16} /></span><span className="selectable">{problem}</span></p>}
        {notes && reading && (
          <div id={`${id}-notes`} role="region" aria-label={t.update.notes} tabIndex={0} className="scroll mt-3 max-h-[38vh] border-t border-line pt-3 pr-2">
            <Markdown text={notes} onJump={nowhere} />
          </div>
        )}
      </div>
      {onDismiss && !working && <Button look="bare" className="-mt-1 -mr-2" aria-label={t.update.dismiss} title={t.update.dismiss} onClick={onDismiss}><Icon name="close" size={16} /></Button>}
    </div>
  );
}
