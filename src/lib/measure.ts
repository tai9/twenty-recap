import type { ClaudeRun, MeetingDetail } from "../api";
import { t } from "../strings";
import { formatBytes } from "./chat";
import { formatDuration } from "./time";

/** 74.2 -> "1 min 14 s". Work that took no time at all still took a second. */
export function formatSeconds(seconds: number): string {
  const total = Math.max(1, Math.round(seconds));
  if (total >= 3600) return formatDuration(total);
  return t.time.seconds(Math.floor(total / 60), total % 60);
}

/** Both orders Anthropic has used: "claude-opus-5-6" and "claude-3-5-sonnet-20241022". The date says nothing to a reader. */
const FAMILY_FIRST = /^claude-([a-z]+)-(\d{1,2})(?:-(\d{1,2}))?(?:-\d{8})?(?:\[\w+\])?$/;
const VERSION_FIRST = /^claude-(\d{1,2})(?:-(\d{1,2}))?-([a-z]+)(?:-\d{8})?$/;

/** "claude-opus-5-6" -> "Claude Opus 5.6". Any other id is shown as it is. */
export function modelName(id: string): string {
  const now = FAMILY_FIRST.exec(id);
  const old = VERSION_FIRST.exec(id);
  const [family, major, minor] = now ? [now[1]!, now[2]!, now[3]] : old ? [old[3]!, old[1]!, old[2]] : [];
  if (!family || !major) return id;
  return `Claude ${family[0]!.toUpperCase()}${family.slice(1)} ${major}${minor ? `.${minor}` : ""}`;
}

/** In the language of the UI; a word Claude Code adds later is shown as it is. */
export function effortName(effort: string): string {
  const words: Record<string, string> = t.measure.efforts;
  return Object.hasOwn(words, effort) ? words[effort]! : effort;
}

export const formatCount = (n: number) => n.toLocaleString(t.locale);

/** Whole percents that add up to 100. Null when nobody spoke. */
export function speakingShare({ me, others }: { me: number; others: number }): { me: number; others: number } | null {
  if (me + others <= 0) return null;
  const mine = Math.round((me / (me + others)) * 100);
  return { me: mine, others: 100 - mine };
}

/** "Written in 24 s by Claude Opus 5.6, medium effort", without what is not known. */
export function runLine(run: ClaudeRun): string {
  const line = t.measure.written(formatSeconds(run.seconds), run.model && modelName(run.model));
  return run.effort ? `${line}, ${t.measure.withEffort(effortName(run.effort))}` : line;
}

type Measured = Pick<MeetingDetail, "recap" | "measurements" | "importedAt" | "durationSec">;

/** The recap that is on screen. Its numbers mean nothing without it. */
export const recapRun = (detail: Measured) => (detail.recap ? detail.measurements.recap : null);

/**
 * How many times as fast as playing the file. Only for an imported one: a recording is transcribed while it runs,
 * and only the rest after Stop is measured.
 */
export function speedup({ importedAt, durationSec, measurements }: Measured): number | null {
  if (!importedAt || !measurements.transcriptSec) return null;
  const times = Math.round(durationSec / measurements.transcriptSec);
  return times >= 2 ? times : null;
}

/** The one line that stands for all the numbers: the recap if it was measured, else the next best. Null when there is nothing to tell. */
export function headline(detail: Measured): string | null {
  const run = recapRun(detail);
  if (run) return runLine(run);
  const { transcriptSec, speaking, disk } = detail.measurements;
  if (transcriptSec !== null) return t.measure.transcribed(formatSeconds(transcriptSec));
  const share = speaking && speakingShare(speaking);
  if (share) return t.measure.spoke(share.me, share.others);
  const bytes = disk.mediaBytes + disk.shotsBytes;
  return bytes > 0 ? t.measure.uses(formatBytes(bytes)) : null;
}
