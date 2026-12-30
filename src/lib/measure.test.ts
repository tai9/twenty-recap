import { afterEach, describe, expect, it } from "vitest";
import type { Measurements } from "../api";
import { setLanguage } from "../strings";
import { effortName, formatCount, formatSeconds, headline, modelName, runLine, speakingShare, speedup } from "./measure";

afterEach(() => setLanguage("en"));

const RUN = { seconds: 24.2, model: "claude-opus-5-6", effort: "medium", tokens: null, screenshots: 0, note: null };
const NOTHING: Measurements = { transcriptSec: null, recap: null, speaking: null, disk: { mediaBytes: 0, shotsBytes: 0 } };
const meeting = (measurements: Partial<Measurements>, extra = {}) => ({ recap: "# Recap", importedAt: null, durationSec: 2820, measurements: { ...NOTHING, ...measurements }, ...extra });

it("writes how long work took, in both languages", () => {
  const all = [0.2, 24.2, 59.7, 74.2, 120, 3780];
  expect(all.map(formatSeconds)).toEqual(["1 s", "24 s", "1 min", "1 min 14 s", "2 min", "1 hr 3 min"]);
  setLanguage("vi");
  expect(all.map(formatSeconds)).toEqual(["1 giây", "24 giây", "1 phút", "1 phút 14 giây", "2 phút", "1 giờ 3 phút"]);
});

it("makes a name of a model id, or leaves it alone", () => {
  expect(modelName("claude-opus-5-6")).toBe("Claude Opus 5.6");
  expect(modelName("claude-haiku-4-5-20251001")).toBe("Claude Haiku 4.5");
  expect(modelName("claude-sonnet-4-20250514")).toBe("Claude Sonnet 4");
  expect(modelName("claude-opus-5-6[1m]")).toBe("Claude Opus 5.6");
  expect(modelName("claude-3-5-sonnet-20241022")).toBe("Claude Sonnet 3.5");
  for (const id of ["us.anthropic.claude-opus-5-6-v1:0", "my-proxy/model", "claude-next", ""]) expect(modelName(id)).toBe(id);
});

it("translates the efforts it knows", () => {
  expect(effortName("medium")).toBe("medium");
  setLanguage("vi");
  expect(effortName("medium")).toBe("vừa");
  expect(effortName("ultra")).toBe("ultra");
  expect(effortName("constructor")).toBe("constructor");
});

it("groups tokens as the language does", () => {
  expect(formatCount(118530)).toBe("118,530");
  setLanguage("vi");
  expect(formatCount(118530)).toBe("118.530");
});

it("gives shares that add up to 100", () => {
  expect(speakingShare({ me: 604, others: 1731 })).toEqual({ me: 26, others: 74 });
  expect(speakingShare({ me: 1, others: 1000 })).toEqual({ me: 0, others: 100 });
  expect(speakingShare({ me: 0, others: 0 })).toBeNull();
});

it("compares with the length of a file, never of a recording", () => {
  expect(speedup(meeting({ transcriptSec: 96.5 }, { importedAt: "2026-12-30T10:00:00Z" }))).toBe(29);
  expect(speedup(meeting({ transcriptSec: 2800 }, { importedAt: "2026-12-30T10:00:00Z" }))).toBeNull();
  expect(speedup(meeting({ transcriptSec: 6.8 }))).toBeNull();
});

describe("the line", () => {
  it("leaves out what is not known", () => {
    expect(runLine(RUN)).toBe("Written in 24 s by Claude Opus 5.6, medium effort");
    expect(runLine({ ...RUN, model: null })).toBe("Written in 24 s, medium effort");
    expect(runLine({ ...RUN, model: null, effort: null })).toBe("Written in 24 s");
    setLanguage("vi");
    expect(runLine(RUN)).toBe("Claude Opus 5.6 viết trong 24 giây, mức suy nghĩ vừa");
    expect(runLine({ ...RUN, model: null })).toBe("Viết trong 24 giây, mức suy nghĩ vừa");
  });
  it("falls back to the next number there is, and to nothing", () => {
    expect(headline(meeting({ recap: RUN, transcriptSec: 6.8 }))).toMatch(/^Written in 24 s/);
    expect(headline(meeting({ recap: RUN, transcriptSec: 6.8 }, { recap: null }))).toBe("Transcript finished in 7 s");
    expect(headline(meeting({ speaking: { me: 604, others: 1731 } }))).toBe("You spoke 26% of the time, others 74%");
    expect(headline(meeting({ disk: { mediaBytes: 412_300_000, shotsBytes: 6_840_000 } }))).toBe("Uses 419.1 MB on this computer");
    expect(headline(meeting({}))).toBeNull();
  });
});
