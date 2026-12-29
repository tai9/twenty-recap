import type { Meeting, Segment } from "../api";
import { formatDay } from "./time";

const keyOf = (s: Segment) => `${s.speaker}@${s.start}`;

/** Keeps the list ordered by start. A segment sent again (same speaker and start) replaces the old one. */
export function mergeSegments(current: Segment[], incoming: Segment[]): Segment[] {
  if (incoming.length === 0) return current;
  const byKey = new Map(current.map((s) => [keyOf(s), s]));
  for (const s of incoming) byKey.set(keyOf(s), s);
  return [...byKey.values()].sort((a, b) => a.start - b.start);
}

/** Index of the last segment that has started at `seconds`; 0 before the first, -1 when empty. */
export function segmentIndexAt(segments: Segment[], seconds: number): number {
  let low = 0;
  let high = segments.length - 1;
  let found = segments.length > 0 ? 0 : -1;
  while (low <= high) {
    const mid = (low + high) >> 1;
    if (segments[mid]!.start <= seconds) {
      found = mid;
      low = mid + 1;
    } else {
      high = mid - 1;
    }
  }
  return found;
}

export interface DayGroup {
  day: string;
  meetings: Meeting[];
}

/** Newest first, grouped under a day label. */
export function groupByDay(meetings: Meeting[], now = new Date()): DayGroup[] {
  const sorted = [...meetings].sort((a, b) => Date.parse(b.startedAt) - Date.parse(a.startedAt));
  const groups: DayGroup[] = [];
  for (const meeting of sorted) {
    const day = formatDay(meeting.startedAt, now);
    const last = groups[groups.length - 1];
    if (last?.day === day) last.meetings.push(meeting);
    else groups.push({ day, meetings: [meeting] });
  }
  return groups;
}
