import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, type ClaudeSetup } from "../api";
import type { ConnectView } from "../lib/claude";
import { errorText } from "../lib/errors";
import { useApiEvent } from "../lib/hooks";
import { t } from "../strings";
import { Bars, Icon } from "./Icon";
import { ClaudeSteps } from "./Setup";
import { Button } from "./ui";

const IDLE: ClaudeSetup = { phase: "idle", message: null, canReopen: false };

/** Where the setup is, also for a screen opened or a window reloaded while it runs. */
export function useClaudeSetup() {
  const [setup, setSetup] = useState(IDLE);
  useApiEvent("claude:setup", setSetup);
  // Only fills in: an event that arrived meanwhile is newer.
  useEffect(() => void api.getClaudeSetup().then((now) => setSetup((s) => (s === IDLE ? now : s)), () => {}), []);
  return setup;
}

/** Installs and signs in to Claude with one button. `children` appear once connected. */
export function ConnectClaude({ view, setup, relogin = false, className = "bg-side", children }: {
  view: ConnectView; setup: ClaudeSetup; relogin?: boolean; className?: string; children?: ReactNode;
}) {
  const [error, setError] = useState<string | null>(null);
  const run = (action: () => Promise<void>) => {
    setError(null);
    action().catch((e) => setError(errorText(e)));
  };
  const connect = () => run(() => api.setupClaude(relogin));
  // Each step shows whole, also in the smallest window.
  const box = useRef<HTMLElement>(null);
  const show = () => box.current?.scrollIntoView({ block: "nearest" });
  const running = view === "checking" || view === "installing" || view === "signing_in" || view === "error";
  useEffect(() => {
    if (running) show();
  }, [running, view]);
  if (view === "hidden") return null;

  return (
    <section ref={box} className={`w-full rounded-lg p-4 text-left ${className}`}>
      {view === "connected" ? (
        <div className="flex flex-wrap items-center gap-3">
          <p role="status" className="flex flex-1 items-center gap-2 font-semibold"><Icon name="check" />{t.claude.connected}</p>
          {children}
        </div>
      ) : view === "install" || view === "login" ? (
        <>
          <p><span className="font-semibold">{t.claude.need}</span> <span className="text-ink-2">{t.claude.needNote}</span></p>
          <Button look="primary" className="mt-3 w-full" onClick={connect}>{view === "install" ? t.claude.connectInstall : t.claude.connectLogin}</Button>
          <OtherWay state={view === "install" ? "missing" : "logged_out"} />
        </>
      ) : view === "error" ? (
        <>
          <p role="alert" className="flex items-start gap-2"><span className="mt-0.5 text-signal-text"><Icon name="warn" /></span><span className="selectable">{setup.message}</span></p>
          <div className="mt-3 flex flex-wrap gap-2">
            <Button look="primary" onClick={connect}>{t.common.retry}</Button>
            <Button onClick={() => run(api.cancelClaudeSetup)}>{t.common.close}</Button>
          </div>
          <OtherWay state="missing" />
        </>
      ) : (
        <>
          <Progress at={view === "signing_in" ? 1 : 0} />
          <p role="status" className="mt-3 flex items-start gap-2">
            <span className="mt-0.5 text-signal-text"><Bars /></span>
            {view === "signing_in" ? t.claude.signingIn : view === "installing" ? t.claude.installing : t.claude.checking}
          </p>
          <div className="mt-3 flex flex-wrap gap-2">
            {view === "signing_in" && <Button look="strong" disabled={!setup.canReopen} onClick={() => run(api.reopenClaudeLogin)}>{t.claude.reopen}</Button>}
            <Button onClick={() => run(api.cancelClaudeSetup)}>{t.common.cancel}</Button>
          </div>
          {view === "signing_in" && <CodeForm onOpen={show} onSend={(code) => run(() => api.submitClaudeCode(code))} />}
        </>
      )}
      {error && <p role="alert" className="mt-2 text-signal-text">{error}</p>}
    </section>
  );
}

function Progress({ at }: { at: number }) {
  return (
    <ol aria-label={t.claude.stepsLabel} className="flex gap-2 text-[13px]">
      {t.claude.steps.map((step, i) => (
        <li key={step} aria-current={i === at ? "step" : undefined} className={`flex-1 border-t-4 pt-1 font-medium ${i <= at ? "border-signal text-ink" : "border-line text-ink-2"}`}>
          {step}
          {i <= at && <span className="sr-only">, {i === at ? t.claude.stepNow : t.claude.stepDone}</span>}
        </li>
      ))}
    </ol>
  );
}

function CodeForm({ onSend, onOpen }: { onSend: (code: string) => void; onOpen: () => void }) {
  const [code, setCode] = useState("");
  return (
    <details className="mt-3" onToggle={onOpen}>
      <summary className="list-none rounded font-medium underline underline-offset-4">{t.claude.codeAsk}</summary>
      <form
        className="mt-2 flex gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          if (code.trim()) onSend(code);
        }}
      >
        <input aria-label={t.claude.codeLabel} value={code} onChange={(e) => setCode(e.target.value)} autoComplete="off" spellCheck={false} className="h-9 min-w-0 flex-1 rounded-lg border border-control bg-page px-2" />
        <Button type="submit" look="strong" disabled={!code.trim()}>{t.claude.codeSend}</Button>
      </form>
    </details>
  );
}

/** The commands, for someone who would rather type them. */
function OtherWay({ state }: { state: "missing" | "logged_out" }) {
  return (
    <details className="mt-3 text-[13px]">
      <summary className="list-none rounded text-ink-2 underline underline-offset-4">{t.claude.otherWay}</summary>
      <div className="mt-2"><ClaudeSteps state={state} /></div>
    </details>
  );
}
