import { useId, useState, type ReactNode } from "react";
import type { MeetingDetail } from "../../api";
import { Icon } from "../../components/Icon";
import { Button } from "../../components/ui";
import { formatBytes } from "../../lib/chat";
import { effortName, formatCount, formatSeconds, headline, modelName, recapRun, speakingShare, speedup } from "../../lib/measure";
import { formatDuration } from "../../lib/time";
import { t } from "../../strings";

/** One quiet line about how the recap was made; a click unfolds every number there is. Nothing at all when nothing was measured. */
export function MeasureNote({ detail, onRewrite }: { detail: MeetingDetail; onRewrite?: () => void }) {
  const [open, setOpen] = useState(false);
  const id = useId();
  const line = headline(detail);
  if (!line) return null;
  const note = recapRun(detail)?.note;
  return (
    <div>
      <div className="flex items-start justify-between gap-3">
        <button
          type="button"
          aria-expanded={open}
          aria-controls={open ? id : undefined}
          onClick={() => setOpen(!open)}
          className="-ml-1.5 flex items-start gap-1 rounded-md px-1.5 py-1 text-left text-[13px] text-ink-2 tabular-nums hover:bg-hover hover:text-ink"
        >
          <span className={`mt-0.5 shrink-0 ${open ? "" : "-rotate-90"}`}><Icon name="chevron" size={15} /></span>
          {line}
        </button>
        {onRewrite && <Button id="write-again" look="bare" className="h-7! text-[13px] text-ink-2 hover:text-ink" disabled={detail.busy} onClick={onRewrite}>{t.meeting.rewriteConfirm}</Button>}
      </div>
      {note && <p className="selectable pl-4.5 text-[13px] text-pretty text-ink-2">{note}</p>}
      {open && <Details id={id} detail={detail} />}
    </div>
  );
}

function Details({ id, detail }: { id: string; detail: MeetingDetail }) {
  const { transcriptSec, speaking, disk } = detail.measurements;
  const run = recapRun(detail);
  const share = speaking && speakingShare(speaking);
  const times = speedup(detail);
  return (
    <div id={id} className="mt-1.5 space-y-4 rounded-lg bg-side p-4 text-sm tabular-nums">
      {run && (
        <dl className="space-y-1.5">
          <Row label={t.measure.recapTime}>{formatSeconds(run.seconds)}</Row>
          {run.model && <Row label={t.measure.model}><span className="break-words">{modelName(run.model)}</span></Row>}
          {run.effort && <Row label={t.measure.effort}><span className="inline-block first-letter:uppercase">{effortName(run.effort)}</span></Row>}
          {(run.screenshots > 0 || detail.shots.length > 0) && <Row label={t.measure.screenshotsSeen}>{formatCount(run.screenshots)}</Row>}
          {run.tokens && (
            <Row label={t.measure.tokens}>
              <Parts parts={[
                [t.measure.input, formatCount(run.tokens.input)],
                [t.measure.cache, formatCount(run.tokens.cacheRead + run.tokens.cacheWrite)],
                [t.measure.output, formatCount(run.tokens.output)],
              ]} />
              <span className="mt-1 block text-[13px] text-ink-2">{t.measure.tokensBody}</span>
            </Row>
          )}
        </dl>
      )}
      {(transcriptSec !== null || share || disk.mediaBytes > 0 || disk.shotsBytes > 0) && (
        <dl className="space-y-1.5">
          {transcriptSec !== null && (
            <Row label={t.measure.transcript}>
              {detail.importedAt ? formatSeconds(transcriptSec) : t.measure.afterStop(formatSeconds(transcriptSec))}
              {times && <span className="block text-[13px] text-ink-2">{t.measure.faster(times)}</span>}
            </Row>
          )}
          {speaking && share && (
            <Row label={t.measure.speaking}>
              <Parts parts={[[t.speaker.me, `${formatDuration(speaking.me)}, ${share.me}%`], [t.speaker.others, `${formatDuration(speaking.others)}, ${share.others}%`]]} />
            </Row>
          )}
          {(disk.mediaBytes > 0 || disk.shotsBytes > 0) && (
            <Row label={t.measure.disk}>
              <Parts parts={[
                disk.mediaBytes > 0 && [t.meeting.tabs[detail.mediaKind], formatBytes(disk.mediaBytes)],
                disk.shotsBytes > 0 && [t.measure.screenshots, formatBytes(disk.shotsBytes)],
              ]} />
            </Row>
          )}
        </dl>
      )}
    </div>
  );
}

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="grid grid-cols-[8.5rem_minmax(0,1fr)] gap-x-4">
      <dt className="text-ink-2">{label}</dt>
      <dd className="selectable">{children}</dd>
    </div>
  );
}

function Parts({ parts }: { parts: (readonly [string, string] | false)[] }) {
  return parts.map((part) => part && <span key={part[0]} className="block">{part[0]}: {part[1]}</span>);
}
