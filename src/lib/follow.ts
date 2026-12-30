import type { Segment } from "../api/types";
import { segmentIndexAt } from "./segments";

/** A video can stop a hair before the moment it was sent to, which would mark the line before. */
const SLACK = 0.05;

/** The line being spoken at this moment of the video. */
export const lineAt = (segments: Segment[], seconds: number) => segmentIndexAt(segments, seconds + SLACK);

type Point = Pick<MouseEvent, "clientX" | "clientY">;

/**
 * A click on the line itself: not on its time button, and not the end of selecting its text by dragging,
 * double-clicking or shift-clicking.
 */
export function isLineClick(click: Point & Pick<MouseEvent, "detail" | "shiftKey"> & { target: unknown }, press: Point | null): boolean {
  if ((click.target as Element).closest("button")) return false;
  const moved = !!press && Math.hypot(click.clientX - press.clientX, click.clientY - press.clientY) > 4;
  return !moved && !click.shiftKey && click.detail < 2;
}

type Span = Pick<DOMRect, "top" | "bottom">;

/**
 * Whether the list has to move to show the line now playing. It stays still while the line is on screen,
 * and when playback reaches the next line (`previous`) but the reader has scrolled away from it.
 */
export function shouldFollow(box: Span, line: Span, previous: Span | null): boolean {
  if (line.top >= box.top && line.bottom <= box.bottom) return false;
  return !previous || (previous.bottom > box.top && previous.top < box.bottom);
}
