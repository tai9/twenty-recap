import type { Language } from "../api/types";
import { en, type Strings } from "./en";
import { vi } from "./vi";

const ALL: Record<Language, Strings> = { en, vi };

/** Of the interface, and the first two offered for a meeting. Always named in their own language, so that everyone finds theirs. */
export const LANGUAGES: readonly { id: Language; name: string }[] = [
  { id: "en", name: "English" },
  { id: "vi", name: "Tiếng Việt" },
];

let language: Language = "en";
const listeners = new Set<() => void>();

/** Every word the user sees, in the language in force. Read it while rendering; a copy kept in a module constant goes stale. */
export let t: Strings = en;

export const currentLanguage = () => language;

/** Switches the whole UI at once: App listens and renders again, state is kept. */
export function setLanguage(next: Language) {
  language = next;
  t = ALL[next];
  if (typeof document !== "undefined") document.documentElement.lang = next;
  listeners.forEach((listener) => listener());
}

export function onLanguageChange(listener: () => void) {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}
