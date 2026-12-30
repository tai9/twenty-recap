import { useEffect, useSyncExternalStore } from "react";
import { api, type LanguageCode, type LanguageProgress, type SpokenLanguage } from "../api";
import { currentLanguage, LANGUAGES } from "../strings";
import { errorText } from "./errors";

/** The two on top come with the app, so they work even when the list cannot be read. */
const BASE: readonly SpokenLanguage[] = LANGUAGES.map(({ id, name }) => ({ code: id, name: id === "vi" ? "Vietnamese" : name, nativeName: name, installed: true, downloadBytes: 0 }));

interface Loaded {
  languages: readonly SpokenLanguage[];
  /** False until the first list arrived. */
  ready: boolean;
  error: string | null;
}
let loaded: Loaded = { languages: BASE, ready: false, error: null };
const listeners = new Set<() => void>();
const set = (next: Loaded) => {
  loaded = next;
  listeners.forEach((listener) => listener());
};

/** Again after a download: one file can hold several languages. */
export async function loadLanguages(): Promise<void> {
  try {
    set({ languages: await api.listMeetingLanguages(), ready: true, error: null });
  } catch (e) {
    set({ ...loaded, error: errorText(e) });
  }
}

/** Every language a meeting can be in, in the order they are offered. */
export function useLanguages(): Loaded {
  useEffect(() => void loadLanguages(), []);
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    () => loaded,
  );
}

export const findLanguage = (languages: readonly SpokenLanguage[], code: LanguageCode) => languages.find((l) => l.code === code);

export const nativeName = (languages: readonly SpokenLanguage[], code: LanguageCode) => findLanguage(languages, code)?.nativeName ?? code;

const isStandard = (part: string, i: number) => i === 0 || /^([a-z]{4}|[a-z]{2}|\d{3})$/i.test(part);

/** What the browser understands, so that it picks the right font: "ja-Hiragana" is not a language to it. */
export function htmlLang(code: LanguageCode): string {
  if (/^ku-sorani$/i.test(code)) return "ckb";
  return code.split("-").filter(isStandard).join("-");
}

const names = new Map<string, Intl.DisplayNames>();

/** The name in the language of the UI. */
export function localName({ code, name }: SpokenLanguage): string {
  const ui = currentLanguage();
  if (ui === "en") return name;
  const parts = code.split("-");
  const extra = parts.filter((part, i) => !isStandard(part, i));
  try {
    if (!names.has(ui)) names.set(ui, new Intl.DisplayNames([ui], { type: "language", fallback: "none" }));
    const known = names.get(ui)!.of(parts.filter(isStandard).join("-"));
    return known ? known + extra.map((part) => ` (${part})`).join("") : name;
  } catch {
    return name;
  }
}

/** Letters NFD does not take apart. */
const PLAIN: Record<string, string> = { đ: "d", ø: "o", ł: "l", ı: "i", æ: "ae", ß: "ss" };
const fold = (text: string) =>
  text.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/[đøłıæß]/g, (c) => PLAIN[c]!).trim();

/** By native, English or UI name, or code, with or without accents. Names with a word that starts like it come first. */
export function searchLanguages(languages: readonly SpokenLanguage[], query: string): SpokenLanguage[] {
  const wanted = fold(query);
  if (!wanted) return [...languages];
  const rank = (language: SpokenLanguage) => {
    const texts = [language.nativeName, language.name, localName(language)].map(fold);
    if (language.code.toLowerCase() === wanted || texts.some((text) => text.startsWith(wanted) || new RegExp(`[\\s(,/-]${escape(wanted)}`).test(text))) return 0;
    return texts.some((text) => text.includes(wanted)) ? 1 : 2;
  };
  const ranked = languages.map((language) => ({ language, rank: rank(language) }));
  return [0, 1].flatMap((n) => ranked.filter((r) => r.rank === n).map((r) => r.language));
}
const escape = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

export const megabytes = (bytes: number) => Math.round(bytes / 1e6);

/** A cancelled download has to be over before the next one begins, or the cancel could hit the new one. */
let previous: Promise<unknown> = Promise.resolve();

/** Calls `ready` once the language can be used, after a download if it needs one. Returns the way to give up. */
export function makeReady(language: SpokenLanguage, on: {
  progress: (progress: LanguageProgress) => void; ready: () => void; failed: (message: string) => void;
}): () => void {
  if (language.installed) {
    on.ready();
    return () => {};
  }
  const { code } = language;
  let over = false;
  let begun = false;
  const off = api.on("language:progress", (progress) => {
    if (!over && progress.code === code) on.progress(progress);
  });
  const end = (then: () => void) => {
    if (over) return;
    over = true;
    off();
    then();
  };
  const run = previous.then(async () => {
    if (over) return;
    begun = true;
    await api.prepareLanguage(code);
  });
  previous = run.catch(() => {});
  run.then(
    () => {
      if (begun) void loadLanguages();
      end(on.ready);
    },
    (e) => end(() => on.failed(errorText(e))),
  );
  return () =>
    end(() => {
      if (begun) api.cancelLanguageDownload().catch(() => {});
    });
}
