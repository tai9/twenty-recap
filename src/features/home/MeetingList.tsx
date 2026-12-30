import { useCallback, useEffect, useState } from "react";
import { api, type ImportProgress, type Meeting } from "../../api";
import { Bars } from "../../components/Icon";
import { ErrorNote, Skeleton } from "../../components/ui";
import { errorText } from "../../lib/errors";
import { useApiEvent, useWindowFocus } from "../../lib/hooks";
import { percentOf, useImport } from "../../lib/importing";
import { htmlLang } from "../../lib/languages";
import { groupByDay } from "../../lib/segments";
import { formatDuration, formatTime } from "../../lib/time";
import { t } from "../../strings";

export function MeetingList({ onOpen }: { onOpen: (id: string) => void }) {
  const [meetings, setMeetings] = useState<Meeting[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setMeetings(await api.listMeetings());
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }, []);
  useEffect(() => void load(), [load]);
  useWindowFocus(() => void load());
  useApiEvent("meeting:updated", (meeting) =>
    setMeetings((list) => list && [...list.filter((m) => m.id !== meeting.id), meeting]),
  );

  // One that was cancelled or failed is gone.
  useApiEvent("import:ended", () => void load());
  const importing = useImport();

  if (error) return <ErrorNote title={t.home.listError} message={error} onRetry={() => void load()} />;
  if (!meetings) return <Skeleton label={t.home.loadingMeetings} rows={7} />;
  if (meetings.length === 0) {
    return (
      <div className="max-w-sm pt-6">
        <h2 className="wide text-xl leading-snug font-semibold">{t.home.emptyTitle}</h2>
        <ol className="mt-5 space-y-4">
          {t.home.emptySteps.map((step) => (
            <li key={step.title}><p className="font-semibold">{step.title}</p><p className="text-ink-2">{step.body}</p></li>
          ))}
        </ol>
      </div>
    );
  }
  return groupByDay(meetings).map(({ day, meetings: items }) => (
    <section key={day} className="mb-5">
      <h3 className="mb-1 text-[13px] text-ink-2 first-letter:uppercase">{day}</h3>
      <ul className="-mx-3">
        {items.map((m) => (
          <li key={m.id}>
            <button type="button" onClick={() => onOpen(m.id)} className="w-full rounded-lg px-3 py-2 text-left transition-colors hover:bg-hover focus-visible:outline-offset-[-2px]">
              <span dir="auto" lang={htmlLang(m.language)} className="line-clamp-2 text-left text-[15px] leading-snug font-semibold">{m.title}</span>
              <span className="mt-0.5 flex flex-wrap justify-between gap-x-3 text-[13px] text-ink-2 tabular-nums">
                <span>{formatTime(m.startedAt)}, {formatDuration(m.durationSec)}{m.importedAt && `, ${t.importing.mark}`}</span>
                <Status meeting={m} importing={importing?.meetingId === m.id ? importing : null} />
              </span>
            </button>
          </li>
        ))}
      </ul>
    </section>
  ));
}

function Status({ meeting: { status }, importing }: { meeting: Meeting; importing: ImportProgress | null }) {
  const loud = status !== "ready";
  return (
    <span className={`inline-flex items-center gap-1.5 ${loud ? "font-medium text-signal-text" : ""}`}>
      {loud && status !== "recap_failed" && !importing?.paused && <Bars />}
      {importing ? (importing.paused ? t.importing.paused : t.importing.running(percentOf(importing))) : t.status[status]}
    </span>
  );
}
