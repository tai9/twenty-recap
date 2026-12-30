import { useCallback, useEffect, useRef, useState } from "react";
import { api, type Settings } from "../../api";
import { Icon } from "../../components/Icon";
import { Button, ErrorNote, Skeleton } from "../../components/ui";
import { errorText } from "../../lib/errors";
import { t } from "../../strings";

const DAYS = [7, 14, 30, 90, 0];

/** Saves by itself shortly after a change, and right away when leaving. */
export function SettingsScreen({ onBack, onError }: { onBack: () => void; onError: (message: string) => void }) {
  const [value, setValue] = useState<Settings | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [state, setState] = useState<"idle" | "saving" | "saved">("idle");
  const pending = useRef<Settings | null>(null);
  const timer = useRef(0);
  const report = useRef(onError);

  const load = useCallback(async () => {
    try {
      setValue(await api.getSettings());
      setLoadError(null);
    } catch (e) {
      setLoadError(errorText(e));
    }
  }, []);
  useEffect(() => void load(), [load]);
  useEffect(
    () => () => {
      window.clearTimeout(timer.current);
      if (pending.current) api.saveSettings(pending.current).catch((e) => report.current(errorText(e)));
    },
    [],
  );

  const save = async () => {
    const next = pending.current;
    if (!next) return;
    pending.current = null;
    try {
      await api.saveSettings(next);
      setSaveError(null);
      if (!pending.current) setState("saved");
    } catch (e) {
      pending.current ??= next;
      setSaveError(errorText(e));
      setState("idle");
    }
  };
  const change = (patch: Partial<Settings>) => {
    if (!value) return;
    const next = { ...value, ...patch };
    setValue(next);
    pending.current = next;
    setState("saving");
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => void save(), 600);
  };

  const pickFolder = async () => {
    try {
      const saveFolder = await api.pickSaveFolder();
      if (saveFolder) change({ saveFolder });
    } catch (e) {
      onError(errorText(e));
    }
  };

  const days = value && !DAYS.includes(value.videoRetentionDays) ? [value.videoRetentionDays, ...DAYS] : DAYS;
  return (
    <main className="flex h-full flex-col" onKeyDown={(e) => e.key === "Escape" && onBack()}>
      <header data-tauri-drag-region className="flex h-(--titlebar-h) shrink-0 items-center pr-3 pl-(--titlebar-inset)">
        <Button look="bare" autoFocus onClick={onBack}><Icon name="back" size={16} />{t.settings.back}</Button>
      </header>
      <div className="scroll flex-1 px-6">
        <div className="mx-auto max-w-xl pt-4 pb-10">
          <div className="mb-6 flex items-baseline justify-between">
            <h1 className="wide text-2xl font-semibold">{t.settings.title}</h1>
            <p role="status" className="text-ink-2">{state === "saving" ? t.settings.saving : state === "saved" ? t.settings.saved : ""}</p>
          </div>
          {loadError && <ErrorNote title={t.settings.loadError} message={loadError} onRetry={() => void load()} />}
          {!value && !loadError && <Skeleton label={t.settings.loading} />}
          {saveError && <ErrorNote title={t.settings.saveError} message={saveError} onRetry={() => void save()} />}
          {value && (
            <>
              <label htmlFor="glossary" className="mt-4 block text-base font-semibold">{t.settings.glossary}</label>
              <p id="glossary-help" className="mb-3 text-ink-2">{t.settings.glossaryBody}</p>
              <textarea
                id="glossary"
                aria-describedby="glossary-help"
                rows={8}
                spellCheck={false}
                value={value.glossary}
                onChange={(e) => change({ glossary: e.target.value })}
                className="scroll block w-full resize-none rounded-lg border border-control bg-page p-3 text-[15px] leading-6 focus-visible:outline-offset-0"
              />
              <section className="mt-8" aria-labelledby="folder">
                <h2 id="folder" className="text-base font-semibold">{t.settings.folder}</h2>
                <p className="mb-3 text-ink-2">{t.settings.folderBody}</p>
                <div className="flex flex-wrap items-center gap-2">
                  <p className={`selectable min-w-48 flex-1 break-all ${value.saveFolder ? "" : "text-ink-2"}`}>{value.saveFolder ?? t.settings.folderNone}</p>
                  {value.saveFolder && <Button look="bare" className="h-9" onClick={() => change({ saveFolder: null })}>{t.settings.folderClear}</Button>}
                  <Button onClick={() => void pickFolder()}>{value.saveFolder ? t.settings.folderChange : t.settings.folderPick}</Button>
                </div>
              </section>
              <fieldset className="mt-8">
                <legend className="text-base font-semibold">{t.settings.retention}</legend>
                <p className="mb-3 text-ink-2">{t.settings.retentionBody}</p>
                <div className="flex flex-wrap gap-2">
                  {days.map((n) => {
                    const checked = n === value.videoRetentionDays;
                    return (
                      <label key={n} className={`rounded-lg px-4 py-2 font-medium has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-signal ${checked ? "bg-ink text-on-ink" : "bg-side hover:bg-hover"}`}>
                        <input type="radio" name="retention" className="sr-only" checked={checked} onChange={() => change({ videoRetentionDays: n })} />
                        {n === 0 ? t.settings.forever : t.settings.days(n)}
                      </label>
                    );
                  })}
                </div>
              </fieldset>
            </>
          )}
        </div>
      </div>
    </main>
  );
}
