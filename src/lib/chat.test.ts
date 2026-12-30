import { afterEach, describe, expect, it } from "vitest";
import { setLanguage } from "../strings";
import { baseName, formatBytes, joinStream, putStep, showHidden } from "./chat";

afterEach(() => setLanguage("en"));

describe("joinStream", () => {
  it("does not repeat words that are in both the snapshot and the stream", () => {
    expect(joinStream("Còn hai điều", "hai điều chưa chốt")).toBe("Còn hai điều chưa chốt");
    expect(joinStream("Còn hai", " điều")).toBe("Còn hai điều");
    expect(joinStream("", "Còn")).toBe("Còn");
    expect(joinStream("Còn", "")).toBe("Còn");
  });
});

it("updates a step in place", () => {
  const a = { id: "a", label: "Đọc file", detail: "", status: "running" } as const;
  const b = { ...a, id: "b" };
  expect(putStep(putStep(putStep([], a), b), { ...a, status: "ok" })).toEqual([{ ...a, status: "ok" }, b]);
});

it("formats names and sizes", () => {
  expect(baseName("/Users/an/a b.xlsx")).toBe("a b.xlsx");
  expect(baseName("C:\\Users\\an\\a.pdf")).toBe("a.pdf");
  expect(formatBytes(640)).toBe("640 B");
  expect(formatBytes(8640)).toBe("8.6 KB");
  expect(formatBytes(2_500_000)).toBe("2.5 MB");
  setLanguage("vi");
  expect(formatBytes(8640)).toBe("8,6 KB");
});

it("spells out characters that hide or reorder a command", () => {
  expect(showHidden("rm \u202Etxt.a\u200B")).toBe("rm [U+202E]txt.a[U+200B]");
  for (const [hidden, code] of [["\u061C", "061C"], ["\u00AD", "00AD"], ["\u3164", "3164"], ["\u{E0041}", "E0041"], ["\r", "000D"]]) {
    expect(showHidden(`a${hidden}b`)).toBe(`a[U+${code}]b`);
  }
  expect(showHidden("ls\n\tViệc cần làm")).toBe("ls\n\tViệc cần làm");
});
