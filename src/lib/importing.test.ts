import { expect, it, vi } from "vitest";
import type { ImportProgress } from "../api";
import { dropOf, fileName, known, moved, NONE, over, percentOf } from "./importing";

vi.mock("../api", () => ({ api: {} }));

const at = (fraction: number, meetingId = "a"): ImportProgress => ({ meetingId, fraction, paused: false });

it("follows one import from the first word of it to its end", () => {
  const started = known(NONE, at(0));
  const half = moved(started, at(0.5));
  expect(half.now?.fraction).toBe(0.5);
  // A status asked for earlier is older than the events.
  expect(known(half, at(0.1))).toBe(half);
  expect(known(half, null)).toBe(half);
  expect(over(half, "a", "done")).toMatchObject({ now: null });
});

it("never brings back an import that is over", () => {
  // It can fail before the call that started it has returned.
  const failed = over(NONE, "a", "failed");
  expect(known(failed, at(0)).now).toBeNull();
  expect(moved(failed, at(0.9)).now).toBeNull();
  expect(moved(failed, at(0.1, "b")).now?.meetingId).toBe("b");
  expect(over(moved(failed, at(0.1, "b")), "a", "failed").now?.meetingId).toBe("b");
});

it("does not say 100 before it is", () => {
  expect([-1, 0, 0.299, 0.999, 1, 2].map((n) => percentOf(at(n)))).toEqual([0, 0, 29, 99, 100, 100]);
});

it("takes one file, and none while another is imported", () => {
  expect([dropOf(["/a.m4a"], false), dropOf(["/a.m4a", "/b.m4a"], false), dropOf(["/a.m4a"], true)]).toEqual(["import", "several", "busy"]);
  expect([fileName("/Users/x/Weekly sync.m4a"), fileName("C:\\Users\\x\\Zoom.mp4"), fileName("/Users/x/folder/")]).toEqual(["Weekly sync.m4a", "Zoom.mp4", "folder"]);
});
