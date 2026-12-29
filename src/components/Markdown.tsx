import { memo, useMemo } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { api, type Shot } from "../api";
import { resolveShot } from "../lib/recap";
import { parseTimeHref, remarkMarkChanges, remarkTimestamps } from "../lib/remark";
import { formatClock } from "../lib/time";
import { t } from "../strings";

export function TimeButton({ seconds, onJump }: { seconds: number; onJump: (seconds: number) => void }) {
  const clock = formatClock(seconds);
  return (
    <button
      type="button"
      aria-label={t.meeting.jumpTo(clock)}
      onClick={() => onJump(seconds)}
      className="rounded px-0.5 font-medium text-signal-text tabular-nums underline decoration-1 underline-offset-3 hover:bg-signal-tint"
    >
      {clock}
    </button>
  );
}

const NO_SHOTS: Shot[] = [];

/**
 * Shows text derived from what other people said, so it is treated as untrusted:
 * raw HTML is dropped, links are plain text, and only the app's own screenshots load.
 */
export const Markdown = memo(function Markdown({ text, shots = NO_SHOTS, before = null, onJump }: {
  text: string; shots?: Shot[]; before?: ReadonlySet<string> | null; onJump: (seconds: number) => void;
}) {
  const components = useMemo<Components>(
    () => ({
      a: ({ href, children }) => {
        const seconds = parseTimeHref(href);
        return seconds === null ? <span title={href}>{children}</span> : <TimeButton seconds={seconds} onJump={onJump} />;
      },
      img: ({ src, alt }) => {
        const shot = resolveShot(typeof src === "string" ? src : undefined, shots);
        if (!shot) return null;
        const label = t.meeting.shotAt(formatClock(shot.at));
        return (
          <button type="button" title={label} aria-label={alt || label} onClick={() => onJump(shot.at)} className="my-2 block w-full max-w-xl">
            <img
              src={api.fileUrl(shot.path)}
              alt=""
              loading="lazy"
              className="w-full rounded-lg border border-line"
              onError={(e) => e.currentTarget.parentElement?.setAttribute("hidden", "")}
            />
          </button>
        );
      },
      table: ({ children }) => <div className="table-wrap scroll"><table>{children}</table></div>,
    }),
    [shots, onJump],
  );
  return (
    <div className="prose selectable">
      <ReactMarkdown skipHtml remarkPlugins={[remarkGfm, [remarkMarkChanges, { source: text, before }], remarkTimestamps]} components={components}>
        {text}
      </ReactMarkdown>
    </div>
  );
});
