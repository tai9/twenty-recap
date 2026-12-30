import { afterEach, describe, expect, it } from "vitest";
import { setLanguage } from "../strings";
import { formatClock, formatDay, formatDuration, formatTime, parseClock, splitTimestamps } from "./time";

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

describe("dates and durations", () => {
  afterEach(() => setLanguage("en"));
  const now = new Date(2026, 11, 30, 12);
  const at = (...parts: [number, number, number]) => formatDay(new Date(...parts, 9, 5).toISOString(), now);

  it("follow the language, also after a switch", () => {
    expect([at(2026, 11, 30), at(2026, 11, 29), at(2026, 11, 22), at(2025, 11, 30)]).toEqual(["Today", "Yesterday", "Tuesday, December 22", "Tuesday, December 30, 2025"]);
    expect(formatDuration(4380)).toBe("1 hr 13 min");
    setLanguage("vi");
    expect([at(2026, 11, 30), at(2026, 11, 22)]).toEqual(["Hôm nay", "Thứ Ba, 22/12"]);
    expect(formatDuration(4380)).toBe("1 giờ 13 phút");
  });
  it("use a 24-hour clock in both", () => {
    const iso = new Date(2026, 11, 30, 16, 5).toISOString();
    expect(formatTime(iso)).toBe("16:05");
    setLanguage("vi");
    expect(formatTime(iso)).toBe("16:05");
  });
});
