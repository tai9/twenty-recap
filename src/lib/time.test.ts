import { describe, expect, it } from "vitest";
import { formatClock, parseClock, splitTimestamps } from "./time";

describe("clock", () => {
  it("round-trips the two shapes used in recaps", () => {
    expect(parseClock("12:40")).toBe(760);
    expect(parseClock("1:02:40")).toBe(3760);
    expect(formatClock(760)).toBe("12:40");
    expect(formatClock(3760.9)).toBe("1:02:40");
    expect(formatClock(5)).toBe("0:05");
  });
  it("accepts minutes past an hour and rejects impossible times", () => {
    expect(parseClock("75:10")).toBe(4510);
    expect(parseClock("12:75")).toBeNull();
    expect(parseClock("1:75:10")).toBeNull();
    expect(parseClock("100:10:10")).toBeNull();
    expect(parseClock("abc")).toBeNull();
  });
});

describe("splitTimestamps", () => {
  it("finds every bracketed time and keeps the text around it", () => {
    expect(splitTimestamps("Chốt [12:40], xem [1:02:40]")).toEqual([
      { kind: "text", text: "Chốt " },
      { kind: "time", text: "12:40", seconds: 760 },
      { kind: "text", text: ", xem " },
      { kind: "time", text: "1:02:40", seconds: 3760 },
    ]);
  });
  it("leaves other brackets and invalid times as text", () => {
    expect(splitTimestamps("[x] 12:40 [1:99:00]")).toEqual([{ kind: "text", text: "[x] 12:40 [1:99:00]" }]);
    expect(splitTimestamps("")).toEqual([]);
  });
});
