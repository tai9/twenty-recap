import { describe, expect, it } from "vitest";
import { baseName, formatBytes, joinStream, putStep } from "./chat";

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
  expect(baseName("/Users/tai/a b.xlsx")).toBe("a b.xlsx");
  expect(baseName("C:\\Users\\tai\\a.pdf")).toBe("a.pdf");
  expect(formatBytes(640)).toBe("640 B");
  expect(formatBytes(8640)).toBe("8,6 KB");
  expect(formatBytes(2_500_000)).toBe("2,5 MB");
});
