import { t } from "../strings";

/** 760 -> "12:40", 3760 -> "1:02:40". Same shape Claude writes in the recap. */
export function formatClock(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = String(total % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${s}` : `${m}:${s}`;
}

export function formatDuration(seconds: number): string {
  const minutes = Math.round(seconds / 60);
  if (minutes < 1) return t.time.underMinute;
  if (minutes < 60) return t.time.minutes(minutes);
  return t.time.hours(Math.floor(minutes / 60), minutes % 60);
}

const CLOCK = /^(?:(\d{1,2}):([0-5]\d)|(\d{1,3})):([0-5]\d)$/;

/** "12:40" -> 760, "1:02:40" -> 3760, anything else -> null. */
export function parseClock(text: string): number | null {
  const match = CLOCK.exec(text.trim());
  if (!match) return null;
  const [, h, m, mOnly, s] = match;
  return Number(h ?? 0) * 3600 + Number(m ?? mOnly) * 60 + Number(s);
}

export type TextPart = { kind: "text"; text: string } | { kind: "time"; text: string; seconds: number };

const BRACKETED = /\[(\d{1,3}:[0-5]\d(?::[0-5]\d)?)\]/g;

/** Splits "see [12:40] and" into text and timestamp parts. Invalid times stay text. */
export function splitTimestamps(text: string): TextPart[] {
  const parts: TextPart[] = [];
  let from = 0;
  for (const match of text.matchAll(BRACKETED)) {
    const clock = match[1] ?? "";
    const seconds = parseClock(clock);
    if (seconds === null) continue;
    if (match.index > from) parts.push({ kind: "text", text: text.slice(from, match.index) });
    parts.push({ kind: "time", text: clock, seconds });
    from = match.index + match[0].length;
  }
  if (from < text.length) parts.push({ kind: "text", text: text.slice(from) });
  return parts;
}

const dayFormat = new Intl.DateTimeFormat(t.locale, { weekday: "long", day: "numeric", month: "numeric" });
const dayYearFormat = new Intl.DateTimeFormat(t.locale, {
  weekday: "long",
  day: "numeric",
  month: "numeric",
  year: "numeric",
});
const timeFormat = new Intl.DateTimeFormat(t.locale, { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });

function localDay(date: Date): number {
  return Math.round(new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime() / 86_400_000);
}

export function formatDay(iso: string, now = new Date()): string {
  const date = new Date(iso);
  const age = localDay(now) - localDay(date);
  if (age === 0) return t.time.today;
  if (age === 1) return t.time.yesterday;
  return (date.getFullYear() === now.getFullYear() ? dayFormat : dayYearFormat).format(date);
}

export function formatTime(iso: string): string {
  return timeFormat.format(new Date(iso));
}
