import { useState } from "react";
import { api, type ImportProgress } from "../../api";
import { Bars } from "../../components/Icon";
import { Button } from "../../components/ui";
import { errorText } from "../../lib/errors";
import { percentOf } from "../../lib/importing";
import { quarter } from "../../lib/update";
import { t } from "../../strings";

/** Above the tabs of the meeting that is being made. When it ends without one, App leaves the page. */
export function ImportStrip({ now, onError }: { now: ImportProgress; onError: (message: string) => void }) {
  const [cancelling, setCancelling] = useState(false);
  const percent = percentOf(now);
  const title = cancelling ? t.importing.cancelling : now.paused ? t.importing.paused : t.importing.running(percent);
  return (
    <section aria-label={t.importing.label} className="rounded-lg bg-side p-3">
      <div className="flex items-center gap-4">
        <div className="min-w-0 flex-1">
          <p className="flex items-center gap-2 font-semibold tabular-nums">{!now.paused && <span className="flex text-signal-text"><Bars /></span>}{title}</p>
          <p className="text-ink-2">{now.paused ? t.importing.pausedBody : t.importing.runningBody}</p>
        </div>
        <Button
          disabled={cancelling}
          onClick={() => {
            setCancelling(true);
            api.cancelImport().catch((e) => {
              setCancelling(false);
              onError(errorText(e));
            });
          }}
        >
          {t.importing.cancel}
        </Button>
      </div>
      <div role="progressbar" aria-label={t.importing.label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent} className="mt-2.5 h-1.5 overflow-hidden rounded bg-line">
        <div className={`h-full origin-left transition-transform duration-200 ease-out ${now.paused ? "bg-control" : "bg-signal"}`} style={{ transform: `scaleX(${now.fraction})` }} />
      </div>
      <p role="status" className="sr-only">{cancelling || now.paused ? title : t.importing.running(quarter(percent, 100))}</p>
    </section>
  );
}
