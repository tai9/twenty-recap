import { memo, useEffect, useRef } from "react";
import type { LanguageCode, Segment } from "../api";
import { htmlLang } from "../lib/languages";
import { segmentIndexAt } from "../lib/segments";
import { formatClock } from "../lib/time";
import { t } from "../strings";
import { TimeButton } from "./Markdown";

const Row = memo(function Row({ segment, first, active, onJump }: { segment: Segment; first: boolean; active: boolean; onJump?: (s: number) => void }) {
  return (
    <li className={`grid grid-cols-[3.75rem_minmax(0,1fr)] rounded-md px-2 py-1 ${first ? "mt-3" : ""} ${active ? "bg-signal-tint" : ""}`}>
      <span className={`text-[13px] leading-6 text-ink-2 tabular-nums ${first ? "pt-5.5" : ""}`}>
        {onJump ? <TimeButton seconds={segment.start} onJump={onJump} /> : formatClock(segment.start)}
      </span>
      {/* The direction comes from what was said: <bdi> is not counted. */}
      <div dir="auto">
        {first && <p className={`text-[13px] font-semibold ${segment.speaker === "me" ? "text-signal-text" : "text-ink-2"}`}><bdi>{t.speaker[segment.speaker]}</bdi></p>}
        <p className="selectable text-[15px] leading-6">{segment.text}</p>
      </div>
    </li>
  );
});

/** `focusAt` scrolls to the line spoken at that moment and marks it. */
export function Transcript({ segments, focusAt = null, language, onJump }: { segments: Segment[]; focusAt?: number | null; language: LanguageCode; onJump?: (seconds: number) => void }) {
  const list = useRef<HTMLOListElement>(null);
  const active = focusAt === null ? -1 : segmentIndexAt(segments, focusAt);
  useEffect(() => {
    if (active >= 0) list.current?.children[active]?.scrollIntoView({ block: "center" });
  }, [active]);
  return (
    <ol ref={list} lang={htmlLang(language)} className="-mx-2">
      {segments.map((segment, i) => (
        <Row key={`${segment.speaker}${segment.start}`} segment={segment} first={segments[i - 1]?.speaker !== segment.speaker} active={i === active} onJump={onJump} />
      ))}
    </ol>
  );
}
