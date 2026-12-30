import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Settings } from "../api/types";
import { setLanguage, t } from "../strings";

const backend = vi.hoisted(() => ({ settings: {} as Settings, fail: false }));
vi.mock("../api", () => ({
  api: {
    getSettings: async () => ({ ...backend.settings }),
    saveSettings: async (value: Settings) => {
      if (backend.fail) throw "disk full";
      backend.settings = value;
    },
    getLanguage: async () => backend.settings.language ?? "en",
    resetSettings: async () => {
      backend.settings = { ...backend.settings, language: null, glossary: "" };
    },
  },
}));
const { chooseLanguage, fixedLanguage, readSettings, resetSettings, updateSettings } = await import("./settings");

beforeEach(() => {
  backend.fail = false;
  backend.settings = {
    glossary: "", videoRetentionDays: 30, chatModel: "default", chatMode: "edits", recapModel: "default", recapEffort: "default", saveFolder: null,
    language: null, askLanguage: true, meetingLanguage: "en", autoUpdate: true,
  };
});
afterEach(() => setLanguage("en"));

it("asks for the meeting language until one is chosen for good", async () => {
  expect(fixedLanguage(await readSettings())).toBeNull();
  await updateSettings(chooseLanguage("vi"));
  expect(fixedLanguage(await readSettings())).toBe("vi");
  await updateSettings(chooseLanguage(null));
  expect(backend.settings).toMatchObject({ askLanguage: true, meetingLanguage: "vi" });
  expect(fixedLanguage(backend.settings)).toBeNull();
  // Told not to ask, but nothing to use: asking is the only honest choice.
  expect(fixedLanguage({ askLanguage: false, meetingLanguage: null })).toBeNull();
});

it("keeps what the backend changed meanwhile", async () => {
  backend.settings = { ...backend.settings, askLanguage: false, meetingLanguage: "vi", language: "vi" };
  await updateSettings({ chatModel: "opus" });
  expect(backend.settings).toMatchObject({ chatModel: "opus", askLanguage: false, meetingLanguage: "vi", language: "vi" });
});

it("saves changes one after the other, and reads after them", async () => {
  void updateSettings({ glossary: "PostHog" });
  void updateSettings({ videoRetentionDays: 7 });
  expect(await readSettings()).toMatchObject({ glossary: "PostHog", videoRetentionDays: 7 });
});

it("switches the app once its language is saved, and carries on after a failure", async () => {
  backend.fail = true;
  await expect(updateSettings({ language: "vi" })).rejects.toBe("disk full");
  expect(t.locale).toBe("en-US");
  backend.fail = false;
  await updateSettings({ language: "vi" });
  expect(t.locale).toBe("vi-VN");
});

it("goes back to the language of the machine when starting over", async () => {
  await updateSettings({ language: "vi", glossary: "PostHog" });
  await resetSettings();
  expect(t.locale).toBe("en-US");
  expect(await readSettings()).toMatchObject({ glossary: "", language: null });
});
