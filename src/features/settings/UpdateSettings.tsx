import { useEffect, useRef } from "react";
import { Button } from "../../components/ui";
import { formatDay, formatTime } from "../../lib/time";
import { quarter, useUpdate } from "../../lib/update";
import { t } from "../../strings";
import { UpdatePanel, updateTitle } from "../update/UpdatePanel";

/** `auto`: null while the settings cannot be read. A new version may be what repairs them, so the rest still works. `arrive`: the user came for this section. */
export function UpdateSettings({ auto, arrive, onAuto }: { auto: boolean | null; arrive?: boolean; onAuto: (on: boolean) => void }) {
  const { info, problem, check, install, openPage } = useUpdate();
  const button = useRef<HTMLButtonElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    if (!arrive) return;
    heading.current?.focus({ preventScroll: true });
    heading.current?.scrollIntoView({ block: "start" });
  }, [arrive]);
  const state = info?.state;
  const checking = state?.kind === "checking";
  const canCheck = !state || state.kind === "idle" || state.kind === "available" || state.kind === "error";
  const shown = state && state.kind !== "idle" && state.kind !== "checking" ? state : null;
  const percent = shown?.kind === "downloading" ? quarter(shown.received, shown.total) : 0;
  const upToDate = state?.kind === "idle" && !!info?.checkedAt && !problem;
  return (
    <section className="mt-8" aria-labelledby="updates">
      <h2 id="updates" ref={heading} tabIndex={-1} className="text-base font-semibold outline-none">{t.settings.updates}</h2>
      <div className="mt-1 flex flex-wrap items-center gap-x-4 gap-y-2">
        <div className="min-w-48 flex-1">
          {info && <p className="selectable">{t.settings.version(info.currentVersion)}{upToDate && `. ${t.settings.upToDate}`}</p>}
          {info && <p className="text-ink-2 tabular-nums">{info.checkedAt ? t.settings.checkedAt(formatDay(info.checkedAt), formatTime(info.checkedAt)) : t.settings.neverChecked}</p>}
        </div>
        {/* Not `disabled`: that would drop the keyboard focus on every check. */}
        <Button ref={button} aria-disabled={!canCheck} onClick={() => canCheck && void check()}>{checking ? t.settings.checking : t.settings.check}</Button>
      </div>
      <p role="status" className="sr-only">
        {checking ? t.settings.checking : upToDate ? t.settings.upToDate : shown && shown.kind !== "error" ? `${updateTitle(shown)}${percent ? `, ${percent}%` : ""}` : ""}
      </p>
      {problem && !shown && <p role="alert" className="selectable mt-2 text-signal-text">{problem}</p>}
      {shown && (
        <div className="mt-3 rounded-lg bg-side p-3.5">
          <UpdatePanel
            state={shown}
            problem={problem}
            onInstall={() => {
              button.current?.focus();
              void install();
            }}
            onOpenPage={() => void openPage()}
          />
        </div>
      )}
      {auto !== null && (
        <label className="mt-4 flex items-start gap-4">
          <span className="flex-1">
            <span className="block font-medium">{t.settings.autoUpdate}</span>
            <span id="auto-update-help" className="block text-ink-2">{t.settings.autoUpdateBody}</span>
          </span>
          <input type="checkbox" role="switch" checked={auto} onChange={(e) => onAuto(e.target.checked)} aria-label={t.settings.autoUpdate} aria-describedby="auto-update-help" className="switch mt-0.5" />
        </label>
      )}
    </section>
  );
}
