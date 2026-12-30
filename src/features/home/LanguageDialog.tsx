import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import type { LanguageCode, SpokenLanguage } from "../../api";
import { Icon } from "../../components/Icon";
import { Button, ErrorNote, Progress } from "../../components/ui";
import { findLanguage, htmlLang, loadLanguages, localName, makeReady, megabytes, searchLanguages, useLanguages } from "../../lib/languages";
import { formatDuration } from "../../lib/time";
import { LANGUAGES, t } from "../../strings";

/** The second click of a double click on Record must not choose or close anything. 500 ms is what Windows allows between the two. */
const SETTLE_MS = 500;

interface Download {
  language: SpokenLanguage;
  received: number;
  total: number;
  error: string | null;
}

/**
 * "start": asked on Record, one choice starts the recording. "choose": only picks the language.
 * "import": the language of a file. A click only marks it and Import goes on: a whole transcript in the wrong language is worse than a click more.
 * A language that is not on the computer yet is downloaded first. Esc, Cancel and a click outside change nothing.
 */
export function LanguageDialog({ mode, file, suggested, mark, download: wanted, onChoose, onClose }: {
  mode: "start" | "choose" | "import";
  /** With "import". */
  file?: { name: string; durationSec: number };
  /** Has the focus on Record, so Enter takes it. */
  suggested: LanguageCode;
  /** Said next to `suggested`, e.g. "Last used". */
  mark: string | null;
  /** Already chosen, only missing on this computer: goes straight to the download. */
  download?: LanguageCode;
  /** Called once the language is ready to use. */
  onChoose: (language: LanguageCode, dontAskAgain: boolean) => void;
  /** Always called, also after a choice. */
  onClose: () => void;
}) {
  const { languages, ready, error } = useLanguages();
  const dialog = useRef<HTMLDialogElement>(null);
  const tiles = useRef<HTMLDivElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const title = useRef<HTMLHeadingElement>(null);
  const settledAt = useRef(0);
  const giveUp = useRef(() => {});
  const [dontAsk, setDontAsk] = useState(false);
  const [query, setQuery] = useState("");
  /** The row Enter takes while the search has the focus; -1: none. */
  const [active, setActive] = useState(-1);
  /** With "import": what the Import button takes. */
  const [marked, setMarked] = useState(suggested);
  const [download, setDownload] = useState<Download | null>(null);
  const id = useId();

  const pick = (language: SpokenLanguage) => {
    const choose = () => {
      dialog.current?.close();
      onChoose(language.code, dontAsk);
    };
    if (language.installed) return choose();
    settledAt.current = performance.now();
    setDownload({ language, received: 0, total: language.downloadBytes, error: null });
    giveUp.current = makeReady(language, {
      progress: ({ received, total }) => setDownload((d) => d && { ...d, received, total }),
      ready: choose,
      failed: (message) => setDownload((d) => d && { ...d, error: message }),
    });
  };

  /** The one marked, in its list or tile; without a list yet the first one that is there. */
  const chosen = findLanguage(languages, marked) ?? languages[0];
  const click = (language: SpokenLanguage) => {
    // Enter twice is enough: once to mark it, once to go on.
    if (mode !== "import") pick(language);
    else setMarked(language.code);
  };

  useEffect(() => {
    if (!dialog.current?.open) dialog.current?.showModal();
    settledAt.current = performance.now();
    const missing = wanted && findLanguage(languages, wanted);
    if (missing) pick(missing);
    else if (mode === "choose") search.current?.focus();
    else tiles.current?.querySelector<HTMLElement>("[data-suggested]")?.focus();
    return () => giveUp.current();
    // Only when it opens.
  }, []);
  // Not on Cancel: a second Enter would take it.
  useEffect(() => {
    if (download) title.current?.focus();
  }, [download?.language]);

  /** Keyboard clicks have no detail and always count. */
  const meant = (detail: number) => detail === 0 || performance.now() - settledAt.current > SETTLE_MS;

  const isTop = (code: LanguageCode) => LANGUAGES.some((l) => l.id === code);
  const top = LANGUAGES.map(({ id: code }) => findLanguage(languages, code)).filter((l) => l !== undefined);
  const recent = isTop(suggested) ? undefined : findLanguage(languages, suggested);
  // Without a search the two on top are already on screen; with one, everything can be found.
  const rows = query.trim() ? searchLanguages(languages, query) : languages.filter((l) => !isTop(l.code));

  const activate = (index: number) => {
    setActive(index);
    document.getElementById(`${id}-${index}`)?.scrollIntoView({ block: "nearest" });
  };

  const enter = (language: SpokenLanguage) => (mode === "import" && language.code === marked ? pick(language) : click(language));
  const onKeyDown = (e: KeyboardEvent) => {
    // Enter still held down from pressing Record.
    if (e.repeat && e.key === "Enter") return e.preventDefault();
    // The page behind has its own Esc.
    if (e.key === "Escape") e.stopPropagation();
    if (download) return;
    const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    const buttons = [...(tiles.current?.querySelectorAll<HTMLElement>("button") ?? [])];
    if (e.target === search.current) {
      if (e.nativeEvent.isComposing || e.keyCode === 229) return;
      if (e.key === "Enter" && rows[active]) enter(rows[active]);
      if (!step) return;
      e.preventDefault();
      if (step < 0 && active <= 0) {
        setActive(-1);
        if (active < 0) buttons.at(-1)?.focus();
      } else activate(Math.min(active + step, rows.length - 1));
      return;
    }
    const at = buttons.indexOf(e.target as HTMLElement);
    if (at >= 0 && e.key === "Enter" && mode === "import" && (e.target as HTMLElement).ariaPressed === "true") {
      e.preventDefault();
      if (chosen) pick(chosen);
      return;
    }
    const move = step || (e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0);
    if (at >= 0 && move) {
      e.preventDefault();
      if (at + move < buttons.length) buttons[Math.max(0, at + move)]?.focus();
      else {
        search.current?.focus();
        activate(0);
      }
    } else if (e.key.length === 1 && e.key !== " " && !e.metaKey && !e.ctrlKey && !e.altKey) {
      // Typing anywhere searches: the letter itself lands in the field.
      search.current?.focus();
    }
  };

  const tileLook = (code: LanguageCode) => {
    if (mode === "import") return code === marked ? "bg-ink text-on-ink" : "bg-side hover:bg-hover";
    return `hover:bg-signal hover:text-white active:bg-signal-hover ${code === suggested ? "bg-hover" : "bg-side"}`;
  };
  const markLook = (code: LanguageCode) => (mode === "import" ? (code === marked ? "" : "text-ink-2") : "text-ink-2 group-hover:text-white");
  const tile = (language: SpokenLanguage, look: string) => (
    <button
      key={language.code}
      type="button"
      data-suggested={language.code === suggested || undefined}
      aria-pressed={mode === "import" ? language.code === marked : undefined}
      onClick={(e) => meant(e.detail) && click(language)}
      className={`group relative rounded-lg transition-colors ${tileLook(language.code)} ${look}`}
    >
      <span lang={htmlLang(language.code)} dir="auto" className="wide truncate text-xl font-semibold">{language.nativeName}</span>
      {language.code === suggested && mark && (
        <span className={`text-[13px] ${markLook(language.code)} ${isTop(language.code) ? "absolute inset-x-0 bottom-2.5" : "shrink-0"}`}>{mark}</span>
      )}
    </button>
  );

  return (
    <dialog
      ref={dialog}
      aria-labelledby={`${id}-title`}
      aria-describedby={`${id}-why`}
      onClose={() => {
        giveUp.current();
        onClose();
      }}
      onClick={(e) => {
        // The content covers the whole box, so a click on the dialog itself is on the backdrop. A stray one must not end a download.
        if (e.target === e.currentTarget && !download && meant(e.detail)) e.currentTarget.close();
      }}
      onKeyDown={onKeyDown}
      className="dialog m-auto max-h-[calc(100vh-2rem)] w-[30rem] max-w-[calc(100vw-2rem)] overflow-hidden rounded-xl bg-raised text-ink shadow-float"
    >
      <div className="flex max-h-[calc(100vh-2rem)] flex-col p-5">
        <h2 ref={title} id={`${id}-title`} tabIndex={-1} className="wide text-xl leading-snug font-semibold outline-none">
          {download ? (download.error ? t.meetingLanguage.downloadFailed : t.meetingLanguage.downloading)(localName(download.language)) : mode === "start" ? t.meetingLanguage.title : mode === "import" ? t.importing.language : t.meetingLanguage.label}
        </h2>
        <p id={`${id}-why`} className="mt-1 text-pretty text-ink-2">
          {!download ? t.meetingLanguage.why : mode === "choose" ? t.meetingLanguage.once : mode === "import" ? (download.error ? t.importing.notStarted : t.importing.startsAfter) : download.error ? t.meetingLanguage.notRecording : t.meetingLanguage.recordsAfter}
        </p>
        {file && (
          <p className="mt-3 flex items-center gap-2">
            <span className="text-ink-2"><Icon name="file" /></span>
            <bdi title={file.name} className="truncate font-medium">{file.name}</bdi>
            <span className="shrink-0 text-ink-2 tabular-nums">{formatDuration(file.durationSec)}</span>
          </p>
        )}

        {download ? (
          <>
            <div className="mt-5">
              {download.error ? (
                <ErrorNote message={download.error} onRetry={() => pick(download.language)} />
              ) : (
                <Progress label={t.meetingLanguage.progressLabel} received={download.received} total={download.total} text={t.meetingLanguage.progress(megabytes(download.received), megabytes(download.total))} />
              )}
            </div>
            <div className="mt-5 flex justify-end">
              <Button onClick={(e) => meant(e.detail) && dialog.current?.close()}>{t.common.cancel}</Button>
            </div>
          </>
        ) : (
          <>
            <div ref={tiles} className="mt-4 grid shrink-0 grid-cols-2 gap-2">
              {recent && tile(recent, "col-span-2 flex h-14 items-center justify-between gap-4 px-4")}
              {top.map((language) => tile(language, `grid place-items-center ${recent ? "h-16" : "h-24"}`))}
            </div>
            <input
              ref={search}
              type="text"
              role="combobox"
              aria-expanded="true"
              aria-controls={`${id}-list`}
              aria-activedescendant={rows[active] ? `${id}-${active}` : undefined}
              aria-label={t.meetingLanguage.search}
              placeholder={t.meetingLanguage.search}
              autoComplete="off"
              spellCheck={false}
              dir="auto"
              value={query}
              onChange={(e) => {
                setQuery(e.target.value);
                setActive(e.target.value.trim() ? 0 : -1);
                document.getElementById(`${id}-list`)?.scrollTo(0, 0);
              }}
              onBlur={() => setActive(-1)}
              className="mt-3 h-9 w-full shrink-0 rounded-lg border border-control bg-transparent px-3 focus-visible:outline-offset-0"
            />
            <div id={`${id}-list`} role="listbox" aria-label={t.meetingLanguage.others} className="scroll mt-1.5 h-[198px] min-h-20 shrink">
              {rows.map((language, i) => (
                <div
                  key={language.code}
                  id={`${id}-${i}`}
                  role="option"
                  aria-selected={i === active}
                  // The search keeps the focus.
                  onMouseDown={(e) => e.preventDefault()}
                  onPointerMove={() => i !== active && setActive(i)}
                  onPointerLeave={() => setActive(-1)}
                  onClick={(e) => meant(e.detail) && click(language)}
                  className={`flex min-h-9 items-center gap-2 rounded-lg px-3 ${i === active ? "bg-hover" : ""}`}
                >
                  <bdi lang={htmlLang(language.code)} className="shrink-0 font-medium">{language.nativeName}</bdi>
                  <span className="min-w-0 flex-1 truncate text-ink-2">{localName(language) !== language.nativeName && localName(language)}</span>
                  {mode === "import" && language.code === marked ? (
                    <Icon name="check" size={16} />
                  ) : language.code === suggested && mark ? (
                    <span className="flex shrink-0 items-center gap-1 text-[13px] text-ink-2"><Icon name="check" size={14} />{mark}</span>
                  ) : (
                    !language.installed && <span className="shrink-0 text-[13px] text-ink-2 tabular-nums">{t.meetingLanguage.download(megabytes(language.downloadBytes))}</span>
                  )}
                </div>
              ))}
              {error && !ready && <div className="p-2"><ErrorNote message={error} onRetry={() => void loadLanguages()} /></div>}
              {query.trim() && rows.length === 0 && <p role="status" className="px-4 py-2 text-ink-2">{t.meetingLanguage.noMatch}</p>}
            </div>
            <div className="mt-3 flex shrink-0 items-center justify-between gap-4">
              {mode === "start" ? (
                <label className="flex gap-2.5 rounded-lg has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-signal">
                  <input type="checkbox" checked={dontAsk} onChange={(e) => setDontAsk(e.target.checked)} aria-describedby={`${id}-hint`} className="mt-0.5 size-4 shrink-0 accent-(--c-signal) outline-none" />
                  <span>
                    <span className="block leading-5 font-medium">{t.meetingLanguage.dontAsk}</span>
                    <span id={`${id}-hint`} className="block text-[13px] leading-5 text-ink-2">{t.meetingLanguage.dontAskHint}</span>
                  </span>
                </label>
              ) : mode === "import" && chosen ? (
                <p role="status" className="min-w-0">
                  <span className="sr-only">{t.meetingLanguage.label}: </span>
                  <bdi lang={htmlLang(chosen.code)} className="block truncate leading-5 font-semibold">{chosen.nativeName}</bdi>
                  {!chosen.installed && <span className="block text-[13px] leading-5 text-ink-2 tabular-nums">{t.meetingLanguage.download(megabytes(chosen.downloadBytes))}</span>}
                </p>
              ) : (
                <span />
              )}
              <div className="flex shrink-0 gap-2">
                <Button onClick={(e) => meant(e.detail) && dialog.current?.close()}>{t.common.cancel}</Button>
                {mode === "import" && <Button look="primary" disabled={!chosen} onClick={(e) => meant(e.detail) && chosen && pick(chosen)}>{t.importing.go}</Button>}
              </div>
            </div>
          </>
        )}
      </div>
    </dialog>
  );
}
