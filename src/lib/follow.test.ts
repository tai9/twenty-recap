import { expect, it } from "vitest";
import type { Segment } from "../api/types";
import { isLineClick, lineAt, shouldFollow } from "./follow";

it("marks the line that was jumped to, even when the video lands just before it", () => {
  const segments = [2, 18.36, 245].map((start): Segment => ({ start, end: start + 3, speaker: "me", text: "" }));
  expect([0, 18.2, 18.34, 18.36, 244.9, 245, 900].map((s) => lineAt(segments, s))).toEqual([0, 0, 1, 1, 1, 2, 2]);
  expect(lineAt([], 5)).toBe(-1);
});

it("tells a click on a line from its button and from selecting text", () => {
  const press = { clientX: 100, clientY: 50 };
  const click = { ...press, detail: 1, shiftKey: false, target: { closest: () => null } };
  expect(isLineClick(click, press)).toBe(true);
  // An unsteady hand.
  expect(isLineClick({ ...click, clientX: 103 }, press)).toBe(true);
  expect(isLineClick({ ...click, target: { closest: () => ({}) } }, press)).toBe(false);
  // Selecting by dragging, double-clicking and shift-clicking.
  expect(isLineClick({ ...click, clientX: 180 }, press)).toBe(false);
  expect(isLineClick({ ...click, detail: 2 }, press)).toBe(false);
  expect(isLineClick({ ...click, shiftKey: true }, press)).toBe(false);
});

it("moves the list only to bring the playing line back", () => {
  const box = { top: 100, bottom: 300 };
  const at = (top: number) => ({ top, bottom: top + 40 });
  expect(shouldFollow(box, at(120), null)).toBe(false);
  // A jump to a line out of sight.
  expect(shouldFollow(box, at(900), null)).toBe(true);
  // Playback walks out at the bottom, also when the line is only cut off.
  expect(shouldFollow(box, at(280), at(240))).toBe(true);
  // The reader is somewhere else in the list.
  expect(shouldFollow(box, at(900), at(860))).toBe(false);
});
