import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { spokenLanguages } from "../api/mock-languages";
import type { Events } from "../api/types";
import { setLanguage } from "../strings";

const backend = vi.hoisted(() => ({
  calls: [] as string[],
  settle: [] as { resolve: () => void; reject: (reason: string) => void }[],
  progress: null as ((payload: never) => void) | null,
}));
vi.mock("../api", () => ({
  api: {
    listMeetingLanguages: async () => [],
    prepareLanguage: (code: string) => {
      backend.calls.push(`prepare ${code}`);
      return new Promise<void>((resolve, reject) => backend.settle.push({ resolve, reject }));
    },
    cancelLanguageDownload: async () => {
      backend.calls.push("cancel");
      backend.settle.at(-1)?.reject("stopped");
    },
    on: (_event: string, handler: (payload: never) => void) => {
      backend.progress = handler;
      return () => (backend.progress = null);
    },
  },
}));
const { htmlLang, localName, makeReady, searchLanguages } = await import("./languages");

const all = spokenLanguages();
const find = (query: string) => searchLanguages(all, query).map((l) => l.code);
const get = (code: string) => all.find((l) => l.code === code)!;
afterEach(() => setLanguage("en"));

describe("search", () => {
  it("keeps the given order without a query", () => {
    expect(find("  ").slice(0, 3)).toEqual(["en", "vi", "af"]);
    expect(find("")).toHaveLength(all.length);
  });
  it("finds native, English and UI names, with or without accents", () => {
    expect(find("espanol")).toEqual(["es"]);
    expect(find("日本")).toEqual(["ja"]);
    expect(find("tieng viet")).toEqual(["vi"]);
    expect(find("bokmal")).toEqual(["nb"]);
    expect(find("العربية")).toEqual(["ar"]);
    expect(find("duc")).toEqual([]);
    setLanguage("vi");
    expect(localName(get("de"))).toBe("Tiếng Đức");
    expect(find("duc")).toEqual(["de"]);
    expect(find("german")).toEqual(["de"]);
  });
  it("puts names that start like the query first", () => {
    expect(find("en")[0]).toBe("en");
    expect(find("en").indexOf("hy")).toBeGreaterThan(0);
    expect(find("latin")).toEqual(["sr-Latn", "uz-Latn"]);
    expect(find("(")).not.toHaveLength(0);
  });
});

it("gives the browser tags it knows", () => {
  expect(["ku-Sorani", "ku-Kurmanji", "zh-Hant", "uz-Cyrl", "yue"].map(htmlLang)).toEqual(["ckb", "ku", "zh-Hant", "uz-Cyrl", "yue"]);
});

describe("makeReady", () => {
  const tick = () => new Promise((resolve) => setTimeout(resolve));
  const start = (code: string) => {
    const log: string[] = [];
    const giveUp = makeReady(get(code), {
      progress: ({ received, total }: Events["language:progress"]) => log.push(`${received}/${total}`),
      ready: () => log.push("ready"),
      failed: (message) => log.push(message),
    });
    return { log, giveUp };
  };
  beforeEach(() => {
    backend.calls = [];
    backend.settle = [];
  });

  it("is ready at once with an installed language", () => {
    expect(start("es").log).toEqual(["ready"]);
    expect(backend.calls).toEqual([]);
  });
  it("downloads a missing one first, then goes on", async () => {
    const { log, giveUp } = start("de");
    await tick();
    backend.progress!({ code: "de", received: 5, total: 10 } as never);
    backend.progress!({ code: "fr", received: 9, total: 10 } as never);
    expect(log).toEqual(["5/10"]);
    backend.settle[0]!.resolve();
    await tick();
    expect(log).toEqual(["5/10", "ready"]);
    giveUp();
    expect(backend.calls).toEqual(["prepare de"]);
  });
  it("says why it failed", async () => {
    const { log } = start("de");
    await tick();
    backend.settle[0]!.reject("offline");
    await tick();
    expect(log).toEqual(["offline"]);
  });
  it("never goes on after giving up, and lets the old download end before a new one", async () => {
    const first = start("de");
    await tick();
    first.giveUp();
    const second = start("ja");
    await tick();
    expect(first.log).toEqual([]);
    expect(backend.calls).toEqual(["prepare de", "cancel", "prepare ja"]);
    backend.settle[1]!.resolve();
    await tick();
    expect(second.log).toEqual(["ready"]);
  });
});
