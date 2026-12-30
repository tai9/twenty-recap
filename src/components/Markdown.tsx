import { memo, useMemo, useRef, type ReactNode } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { api, type Shot } from "../api";
import { useCopy } from "../lib/hooks";
import { resolveShot } from "../lib/recap";
import { parseTimeHref, remarkMarkChanges, remarkTimestamps } from "../lib/remark";
import { formatClock } from "../lib/time";
import { t } from "../strings";
import { Icon } from "./Icon";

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

function CodeBlock({ children }: { children?: ReactNode }) {
  const code = useRef<HTMLPreElement>(null);
  const { copied, copy } = useCopy(ignore);
  return (
    <div className="relative">
      <pre ref={code} className="scroll">{children}</pre>
      <button
        type="button"
        aria-label={copied ? t.common.copied : t.chat.copyCode}
        title={t.chat.copyCode}
        onClick={() => void copy(code.current?.textContent ?? "")}
        className="absolute top-1.5 right-1.5 grid size-7 place-items-center rounded-md bg-hover text-ink-2 hover:text-ink"
      >
        <Icon name={copied ? "check" : "copy"} size={15} />
      </button>
    </div>
  );
}

/** The address can be copied, never opened: the text may come from someone else in the meeting. */
function DeadLink({ href, children }: { href?: string; children?: ReactNode }) {
  const { copied, copy } = useCopy(ignore);
  if (!href || !/^https?:/i.test(href)) return <span>{children}</span>;
  const label = t.chat.copyLink(href);
  return (
    <span title={href}>
      {children}{" "}
      <button type="button" aria-label={label} title={label} onClick={() => void copy(href)} className="inline-grid size-5 place-items-center rounded align-text-bottom text-ink-2 hover:bg-hover hover:text-ink">
        <Icon name={copied ? "check" : "copy"} size={13} />
      </button>
    </span>
  );
}

/** The icon only turns into a tick when the copy worked; the text itself stays selectable. */
const ignore = () => {};

const NO_SHOTS: Shot[] = [];

/**
 * Shows text derived from what other people said, so it is treated as untrusted:
 * raw HTML is dropped, links are plain text, and only the app's own screenshots load.
 */
export const Markdown = memo(function Markdown({ text, shots = NO_SHOTS, before = null, lang, onJump }: {
  text: string; lang?: string; shots?: Shot[]; before?: ReadonlySet<string> | null; onJump: (seconds: number) => void;
}) {
  const components = useMemo<Components>(
    () => ({
      a: ({ href, children }) => {
        const seconds = parseTimeHref(href);
        return seconds === null ? <DeadLink href={href}>{children}</DeadLink> : <TimeButton seconds={seconds} onJump={onJump} />;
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
      pre: ({ children }) => <CodeBlock>{children}</CodeBlock>,
      table: ({ children }) => <div className="table-wrap scroll"><table>{children}</table></div>,
    }),
    [shots, onJump],
  );
  return (
    <div dir="auto" lang={lang} className="prose selectable">
      <ReactMarkdown skipHtml remarkPlugins={[remarkGfm, [remarkMarkChanges, { source: text, before }], remarkTimestamps]} components={components}>
        {text}
      </ReactMarkdown>
    </div>
  );
});
