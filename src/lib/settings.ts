import { api, type LanguageCode, type Settings } from "../api";
import { setLanguage } from "../strings";

let queue: Promise<unknown> = Promise.resolve();

/**
 * The backend saves the whole object, and changes some of it by itself (the last meeting language).
 * So only what the user changed is put on top of the latest version, one change at a time.
 */
export const updateSettings = (patch: Partial<Settings>): Promise<void> =>
  enqueue(async () => {
    await api.saveSettings({ ...(await api.getSettings()), ...patch });
    if ("language" in patch) setLanguage(await api.getLanguage());
  });

/** Starts over when the saved settings are damaged; readable ones are left alone. */
export const resetSettings = (): Promise<void> =>
  enqueue(async () => {
    await api.resetSettings();
    setLanguage(await api.getLanguage());
  });

function enqueue(work: () => Promise<void>): Promise<void> {
  const run = queue.then(work);
  queue = run.catch(() => {});
  return run;
}

/** Waits for changes still being saved, e.g. by the screen that was just left. */
export const readSettings = (): Promise<Settings> => queue.then(() => api.getSettings());

type MeetingLanguage = Pick<Settings, "askLanguage" | "meetingLanguage">;

/** What Record uses without asking; null when it has to ask. */
export const fixedLanguage = ({ askLanguage, meetingLanguage }: MeetingLanguage): LanguageCode | null => (askLanguage ? null : meetingLanguage);

/** The change for "always this language", or for "ask every time" (null), which keeps the last one as the suggestion. */
export const chooseLanguage = (language: LanguageCode | null): Partial<MeetingLanguage> =>
  language ? { askLanguage: false, meetingLanguage: language } : { askLanguage: true };
