import { memo, useCallback, useEffect, useRef } from "react";
import type { LanguageCode, Segment } from "../api";
import { isLineClick, shouldFollow } from "../lib/follow";
import { htmlLang } from "../lib/languages";
import { segmentIndexAt } from "../lib/segments";
import { formatClock } from "../lib/time";
import { t } from "../strings";
import { TimeButton } from "./Markdown";

const Row = memo(function Row({ segment, first, active, clickable, onJump }: { segment: Segment; first: boolean; active: boolean; clickable: boolean; onJump?: (s: number) => void }) {
  /** One track with everyone on it has no names, and then no room for one either. */
  const named = first && segment.speaker !== "unknown";
  const press = useRef<{ clientX: number; clientY: number } | null>(null);
  return (
    // For the mouse only: the time button is what the keyboard and screen readers use.
    <li
      onMouseDown={clickable ? (e) => void (press.current = { clientX: e.clientX, clientY: e.clientY }) : undefined}
      onClick={clickable ? (e) => isLineClick(e, press.current) && onJump?.(segment.start) : undefined}
      className={`grid grid-cols-[3.75rem_minmax(0,1fr)] rounded-md px-2 py-1 ${first ? "mt-3" : ""} ${active ? "bg-signal-tint" : clickable ? "hover:bg-side" : ""} ${clickable ? "cursor-pointer [&_*]:!cursor-pointer" : ""}`}
    >
      <span className={`text-[13px] leading-6 text-ink-2 tabular-nums ${named ? "pt-5.5" : ""}`}>
        {onJump ? <TimeButton seconds={segment.start} onJump={onJump} /> : formatClock(segment.start)}
      </span>
      {/* The direction comes from what was said: <bdi> is not counted. */}
      <div dir="auto">
        {named && <p className={`text-[13px] font-semibold ${segment.speaker === "me" ? "text-signal-text" : "text-ink-2"}`}><bdi>{t.speaker[segment.speaker as "me" | "others"]}</bdi></p>}
        <p className="selectable text-[15px] leading-6">{segment.text}</p>
      </div>
    </li>
  );
});

/**
 * `focusAt` scrolls to the line spoken at that moment and marks it.
 * `besideVideo`: a click anywhere on a line jumps, and the list only moves when the marked line is out of sight.
 */
export function Transcript({ segments, focusAt = null, language, besideVideo = false, onJump }: { segments: Segment[]; focusAt?: number | null; besideVideo?: boolean; language: LanguageCode; onJump?: (seconds: number) => void }) {
  const list = useRef<HTMLOListElement>(null);
  const active = focusAt === null ? -1 : segmentIndexAt(segments, focusAt);
  const last = useRef(-1);
  /** Start of the line clicked here: it is under the pointer and has to stay there. */
  const clicked = useRef<number | null>(null);
  const jump = useCallback(
    (seconds: number) => {
      clicked.current = seconds;
      onJump?.(seconds);
    },
    [onJump],
  );
  useEffect(() => {
    const lines = list.current?.children;
    const line = lines?.[active];
    const previous = active === last.current + 1 ? lines?.[last.current] : undefined;
    const own = clicked.current === segments[active]?.start;
    last.current = active;
    clicked.current = null;
    if (!line) return;
    if (besideVideo) {
      const box = line.closest(".scroll");
      if (own || (box && !shouldFollow(box.getBoundingClientRect(), line.getBoundingClientRect(), previous?.getBoundingClientRect() ?? null))) return;
    }
    line.scrollIntoView({ block: "center" });
    // `segments` only grows while recording, where no line is marked.
  }, [active, besideVideo]);
  return (
    <ol ref={list} lang={htmlLang(language)} className="-mx-2">
      {segments.map((segment, i) => (
        <Row key={`${segment.speaker}${segment.start}`} segment={segment} first={segments[i - 1]?.speaker !== segment.speaker} active={i === active} clickable={besideVideo} onJump={onJump && jump} />
      ))}
    </ol>
  );
}
