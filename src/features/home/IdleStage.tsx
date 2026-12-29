import { useState, type ReactNode } from "react";
import { api, type AppStatus } from "../../api";
import { Bars, Icon } from "../../components/Icon";
import { ConnectClaude, useClaudeSetup } from "../../components/ConnectClaude";
import { Steps } from "../../components/Setup";
import { Button, ErrorNote, Skeleton } from "../../components/ui";
import { connectView } from "../../lib/claude";
import { errorText } from "../../lib/errors";
import { t } from "../../strings";

const LOW_DISK_BYTES = 3e9;

interface Props {
  status: AppStatus | null;
  statusError: string | null;
  refresh: () => Promise<void>;
  starting: boolean;
  error: string | null;
  onRecord: (displayId: number | null, button: HTMLElement) => void;
}

export function IdleStage({ status, statusError, refresh, starting, error, onRecord }: Props) {
  const [picked, setPicked] = useState<number | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const setup = useClaudeSetup();

  const run = async (action: () => Promise<unknown>) => {
    setActionError(null);
    try {
      await action();
      await refresh();
    } catch (e) {
      setActionError(errorText(e));
    }
  };

  if (!status) {
    return statusError ? <ErrorNote title={t.home.statusError} message={statusError} onRetry={() => void refresh()} /> : <Skeleton label={t.home.loadingStatus} rows={3} />;
  }

  const failure = actionError ?? error ?? statusError;
  const failureNote = failure && <ErrorNote message={failure} />;

  if (status.screen !== "granted") {
    const denied = status.screen === "denied";
    return (
      <div className="w-full max-w-sm">
        <h1 className="wide text-2xl leading-tight font-semibold">{t.permission.screenTitle}</h1>
        <p className="mt-2 mb-5 text-ink-2">{t.permission.screenWhy}</p>
        <Steps>{t.permission.screenSteps(denied).map((step) => <li key={step}>{step}</li>)}</Steps>
        <div className="mt-6 mb-4 flex flex-wrap gap-2">
          <Button look="primary" onClick={() => void run(() => (denied ? api.openPrivacySettings("screen") : api.requestPermission("screen")))}>
            {denied ? t.permission.openSettings : t.permission.screenAsk}
          </Button>
          <Button onClick={() => void run(async () => {})}>{t.permission.recheck}</Button>
        </div>
        {failureNote}
      </div>
    );
  }

  const displays = status.displays;
  const display = displays.find((d) => d.id === picked) ?? displays.find((d) => d.isMain) ?? displays[0];
  const micDenied = status.mic === "denied";
  const view = connectView(status.claude, setup);
  // Makes room for the connect card in a short window.
  const small = view !== "hidden" && view !== "connected";

  return (
    <div className={`flex w-full max-w-sm flex-col items-center ${small ? "gap-4" : "gap-6"}`}>
      <button
        type="button"
        disabled={starting}
        onClick={(e) => onRecord(displays.length > 1 ? (display?.id ?? null) : null, e.currentTarget)}
        className={`wide flex size-48 shrink-0 flex-col items-center justify-center gap-3 rounded-full bg-signal text-xl font-semibold text-white transition-[background-color,transform] duration-200 ease-out hover:scale-[1.03] hover:bg-signal-hover focus-visible:outline-offset-4 active:scale-[0.97] ${small ? "[@media(max-height:760px)]:size-36" : ""}`}
      >
        {starting ? <Bars /> : <span className="size-6 rounded-full bg-white" />}
        {starting ? t.home.starting : t.home.record}
      </button>

      {displays.length > 1 && (
        <fieldset className="w-full" disabled={starting}>
          <legend className="mb-2 w-full text-center text-ink-2">{t.home.displayLabel}</legend>
          <div className="flex flex-wrap justify-center gap-2">
            {displays.map((d) => {
              const checked = d.id === display?.id;
              return (
                <label
                  key={d.id}
                  className={`flex w-36 flex-col items-center gap-2 rounded-lg p-2.5 text-center text-[13px] leading-snug has-focus-visible:outline-2 has-focus-visible:outline-signal ${checked ? "bg-hover font-semibold" : "text-ink-2 hover:bg-side"}`}
                >
                  <input type="radio" name="display" className="sr-only" checked={checked} onChange={() => setPicked(d.id)} />
                  <span className={`h-8 rounded-[3px] border-2 ${checked ? "border-signal bg-signal" : "border-control"}`} style={{ aspectRatio: `${d.width} / ${d.height}` }} />
                  <span>{d.name}{d.isMain && ` (${t.home.mainDisplay})`}</span>
                </label>
              );
            })}
          </div>
        </fieldset>
      )}

      <div className="w-full space-y-2">
        {failureNote}
        {status.mic !== "granted" && (
          <Notice title={t.permission.micTitle} effect={t.permission.micEffect} open={status.claude === "ready"}>
            <Steps>{t.permission.micSteps(micDenied).map((step) => <li key={step}>{step}</li>)}</Steps>
            <Button look="strong" className="mt-3" onClick={() => void run(() => (micDenied ? api.openPrivacySettings("mic") : api.requestPermission("mic")))}>
              {micDenied ? t.permission.openSettings : t.permission.micAsk}
            </Button>
          </Notice>
        )}
        <ConnectClaude view={view} setup={setup} />
        {status.freeDiskBytes < LOW_DISK_BYTES && (
          <p className="flex items-start gap-2 rounded-lg bg-side p-3">
            <Icon name="warn" />
            {t.disk.low((status.freeDiskBytes / 1e9).toLocaleString(t.locale, { maximumFractionDigits: 1 }))}
          </p>
        )}
        <p className="pt-1 text-center text-[13px] text-balance text-ink-2">{t.home.helper}</p>
      </div>
    </div>
  );
}

function Notice({ title, effect, open, children }: { title: string; effect: string; open: boolean; children: ReactNode }) {
  return (
    <details open={open} className="group rounded-lg bg-side">
      <summary className="flex list-none items-start gap-2 rounded-lg p-3">
        <Icon name="warn" />
        <span className="flex-1">
          <span className="block font-semibold">{title}</span>
          <span className="text-ink-2">{effect}</span>
        </span>
        <span className="-rotate-90 text-ink-2 transition-transform group-open:rotate-90"><Icon name="back" size={16} /></span>
      </summary>
      <div className="px-3 pb-3 pl-9">{children}</div>
    </details>
  );
}
