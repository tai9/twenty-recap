import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { api, type LanguageCode, type Settings } from "../../api";
import { Icon } from "../../components/Icon";
import { Button, ErrorNote, Skeleton } from "../../components/ui";
import { errorText } from "../../lib/errors";
import { findLanguage, htmlLang, nativeName, useLanguages } from "../../lib/languages";
import { chooseLanguage, fixedLanguage, readSettings, resetSettings, updateSettings } from "../../lib/settings";
import { currentLanguage, LANGUAGES, t } from "../../strings";
import { LanguageDialog } from "../home/LanguageDialog";
import { UpdateSettings } from "./UpdateSettings";

const DAYS = [7, 14, 30, 90, 0];

/** Saves by itself shortly after a change, and right away when leaving. */
export function SettingsScreen({ section, onBack, onError }: { section?: "updates"; onBack: () => void; onError: (message: string) => void }) {
  const [value, setValue] = useState<Settings | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [state, setState] = useState<"idle" | "saving" | "saved">("idle");
  const { languages } = useLanguages();
  const [choosing, setChoosing] = useState<{ download?: LanguageCode } | null>(null);
  /** What was changed and not saved yet. */
  const pending = useRef<Partial<Settings> | null>(null);
  const timer = useRef(0);
  const report = useRef(onError);

  const load = useCallback(async () => {
    try {
      setValue(await readSettings());
      setLoadError(null);
    } catch (e) {
      setLoadError(errorText(e));
    }
  }, []);
  useEffect(() => void load(), [load]);
  useEffect(
    () => () => {
      window.clearTimeout(timer.current);
      if (pending.current) updateSettings(pending.current).catch((e) => report.current(errorText(e)));
    },
    [],
  );

  const save = async () => {
    const next = pending.current;
    if (!next) return;
    pending.current = null;
    try {
      await updateSettings(next);
      setSaveError(null);
      if (!pending.current) setState("saved");
    } catch (e) {
      pending.current = Object.assign({}, next, pending.current);
      setSaveError(errorText(e));
      setState("idle");
    }
  };
  const change = (patch: Partial<Settings>, delay = 600) => {
    if (!value) return;
    setValue({ ...value, ...patch });
    pending.current = { ...pending.current, ...patch };
    setState("saving");
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => void save(), delay);
  };

  const pickFolder = async () => {
    try {
      const saveFolder = await api.pickSaveFolder();
      if (saveFolder) change({ saveFolder });
    } catch (e) {
      onError(errorText(e));
    }
  };

  const fixed = value && fixedLanguage(value);
  const spoken: { value: LanguageCode | null; label: string; lang?: string }[] = [
    { value: null, label: t.meetingLanguage.ask },
    ...LANGUAGES.map(({ id, name }) => ({ value: id, label: name, lang: id })),
  ];
  if (fixed && !spoken.some((o) => o.value === fixed)) spoken.push({ value: fixed, label: nativeName(languages, fixed), lang: htmlLang(fixed) });
  const days = value && !DAYS.includes(value.videoRetentionDays) ? [value.videoRetentionDays, ...DAYS] : DAYS;
  return (
    <main className="flex h-full flex-col" onKeyDown={(e) => e.key === "Escape" && onBack()}>
      <header data-tauri-drag-region className="flex h-(--titlebar-h) shrink-0 items-center pr-3 pl-(--titlebar-inset)">
        <Button look="bare" autoFocus onClick={onBack}><Icon name="back" size={16} />{t.settings.back}</Button>
      </header>
      {/* relative: hidden inputs would otherwise make the window itself scroll. */}
      <div className="scroll relative flex-1 px-6">
        <div className="mx-auto max-w-xl pt-4 pb-10">
          <div className="mb-6 flex items-baseline justify-between">
            <h1 className="wide text-2xl font-semibold">{t.settings.title}</h1>
            <p role="status" className="text-ink-2">{state === "saving" ? t.settings.saving : state === "saved" ? t.settings.saved : ""}</p>
          </div>
          {loadError && (
            <>
              <ErrorNote title={t.settings.loadError} message={loadError} onRetry={() => void load()} />
              <p className="mt-6 mb-3 text-ink-2">{t.settings.resetBody}</p>
              <Button onClick={() => void resetSettings().then(load, (e) => setLoadError(errorText(e)))}>{t.settings.reset}</Button>
            </>
          )}
          {!value && !loadError && <Skeleton label={t.settings.loading} />}
          {saveError && <ErrorNote title={t.settings.saveError} message={saveError} onRetry={() => void save()} />}
          {value && (
            <>
              <Radios
                name="language"
                title={t.settings.language}
                body={t.settings.languageBody}
                value={value.language}
                options={[{ value: null, label: t.settings.languageSystem }, ...LANGUAGES.map(({ id, name }) => ({ value: id, label: name, lang: id }))]}
                onChange={(language) => change({ language }, 0)}
              />
              <Radios
                name="meeting-language"
                title={t.settings.meetingLanguage}
                body={t.settings.meetingLanguageBody}
                value={fixed}
                options={spoken}
                onChange={(language) => change(chooseLanguage(language), 0)}
              >
                <button
                  type="button"
                  aria-haspopup="dialog"
                  onClick={(e) => {
                    // WebKit does not focus a clicked button; the dialog gives the focus back to it.
                    e.currentTarget.focus();
                    setChoosing({});
                  }}
                  className="rounded-lg bg-side px-4 py-2 font-medium hover:bg-hover"
                >
                  {t.meetingLanguage.other}
                </button>
              </Radios>
              {fixed && findLanguage(languages, fixed)?.installed === false && (
                <p className="mt-2 flex items-center gap-2 text-ink-2">{t.meetingLanguage.missing}<Button look="bare" onClick={() => setChoosing({ download: fixed })}>{t.meetingLanguage.downloadNow}</Button></p>
              )}
              {choosing && (
                <LanguageDialog
                  mode="choose"
                  suggested={value.meetingLanguage ?? currentLanguage()}
                  mark={value.meetingLanguage && (fixed ? t.meetingLanguage.current : t.meetingLanguage.last)}
                  download={choosing.download}
                  onChoose={(language) => change(chooseLanguage(language), 0)}
                  onClose={() => setChoosing(null)}
                />
              )}
              <label htmlFor="glossary" className="mt-8 block text-base font-semibold">{t.settings.glossary}</label>
              <p id="glossary-help" className="mb-3 text-ink-2">{t.settings.glossaryBody}</p>
              <textarea
                id="glossary"
                dir="auto"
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
              <Radios
                name="retention"
                title={t.settings.retention}
                body={t.settings.retentionBody}
                value={value.videoRetentionDays}
                options={days.map((n) => ({ value: n, label: n === 0 ? t.settings.forever : t.settings.days(n) }))}
                onChange={(videoRetentionDays) => change({ videoRetentionDays })}
              />
            </>
          )}
          {(value || loadError) && <UpdateSettings arrive={section === "updates"} auto={value && value.autoUpdate} onAuto={(autoUpdate) => change({ autoUpdate }, 0)} />}
        </div>
      </div>
    </main>
  );
}

function Radios<T extends string | number | null>({ name, title, body, value, options, onChange, children }: {
  name: string; title: string; body: string; value: T; options: { value: T; label: string; lang?: string }[]; onChange: (value: T) => void; children?: ReactNode;
}) {
  return (
    <fieldset className="mt-8 first:mt-4" aria-describedby={`${name}-help`}>
      <legend className="text-base font-semibold">{title}</legend>
      <p id={`${name}-help`} className="mb-3 text-ink-2">{body}</p>
      <div className="flex flex-wrap gap-2">
        {options.map((option) => {
          const checked = option.value === value;
          return (
            <label key={String(option.value)} lang={option.lang} className={`rounded-lg px-4 py-2 font-medium has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-signal ${checked ? "bg-ink text-on-ink" : "bg-side hover:bg-hover"}`}>
              <input type="radio" name={name} className="sr-only" checked={checked} onChange={() => onChange(option.value)} />
              {option.label}
            </label>
          );
        })}
        {children}
      </div>
    </fieldset>
  );
}
