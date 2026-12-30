import { afterEach, expect, it, vi as mock } from "vitest";
import { currentLanguage, onLanguageChange, setLanguage, t } from ".";

afterEach(() => setLanguage("en"));

it("switches every import of t and tells the listeners", () => {
  const listener = mock.fn();
  const off = onLanguageChange(listener);
  expect(t.settings.title).toBe("Settings");
  setLanguage("vi");
  expect(t.settings.title).toBe("Cài đặt");
  expect(currentLanguage()).toBe("vi");
  expect(listener).toHaveBeenCalledOnce();
  off();
  setLanguage("en");
  expect(listener).toHaveBeenCalledOnce();
});

it("counts in English", () => {
  expect([t.chat.stepsDone(1), t.chat.stepsDone(2), t.chat.stepsHidden(1), t.settings.days(1), t.settings.days(30)]).toEqual([
    "1 step", "2 steps", "1 earlier step", "1 day", "30 days",
  ]);
});
