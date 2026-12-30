import { useRef } from "react";
import { Bars, Icon } from "../../components/Icon";
import { Button } from "../../components/ui";
import { fileName, percentOf, useImport } from "../../lib/importing";
import { currentLanguage, t } from "../../strings";
import { LanguageDialog } from "../home/LanguageDialog";
import type { ImportFlow } from "./useImportFlow";

/** The second way to a meeting, at the foot of the home screen. While a file is imported it leads to that meeting, which can be far down the list. */
export function ImportFile({ flow, disabled, onOpen }: { flow: ImportFlow; disabled: boolean; onOpen: (meetingId: string) => void }) {
  const now = useImport();
  const button = useRef<HTMLButtonElement>(null);
  const { busy, chosen } = flow;
  return (
    <div className="relative flex shrink-0 flex-wrap items-center justify-center gap-x-1 px-6">
      <Button
        ref={button}
        look="bare"
        disabled={disabled}
        className="aria-disabled:opacity-100"
        aria-disabled={busy !== null || undefined}
        aria-describedby={now ? undefined : "import-hint"}
        onClick={() => (now ? onOpen(now.meetingId) : !busy && void flow.pick())}
      >
        {now || busy ? <span className="flex text-signal-text"><Bars /></span> : <Icon name="import" size={16} />}
        {busy ? t.importing[busy] : now ? <span className="tabular-nums">{t.importing.running(percentOf(now))}</span> : t.importing.pick}
      </Button>
      {!now && !busy && <span id="import-hint" className="text-[13px] text-ink-2">{t.importing.orDrop}</span>}
      <p role="status" className="sr-only">{busy ? t.importing[busy] : ""}</p>
      {chosen && (
        <LanguageDialog
          mode="import"
          file={{ name: fileName(chosen.path), durationSec: chosen.durationSec }}
          suggested={chosen.settings?.meetingLanguage ?? currentLanguage()}
          mark={chosen.settings?.meetingLanguage ? t.meetingLanguage.last : null}
          onChoose={flow.start}
          onClose={() => {
            flow.close();
            // WebKit does not focus a clicked button, and a dropped file never had one.
            button.current?.focus();
          }}
        />
      )}
    </div>
  );
}

/** Covers the window while files are held over it. */
export function DropTarget({ drop }: { drop: ImportFlow["drop"] }) {
  const refused = drop && drop.kind !== "import";
  return (
    <div role="status">
      {drop && (
        <div className="drop pointer-events-none fixed inset-3 z-40 grid place-items-center rounded-xl bg-ink p-8 text-center text-on-ink">
          <div className="max-w-full">
            <span className="mb-4 flex justify-center"><Icon name={refused ? "warn" : "import"} size={36} /></span>
            <p className="wide text-2xl font-semibold text-balance">{drop.kind === "import" ? t.importing.drop : t.importing[drop.kind]}</p>
            {!refused && <p dir="auto" className="mx-auto mt-2 max-w-2xl truncate text-base">{fileName(drop.paths[0]!)}</p>}
          </div>
        </div>
      )}
    </div>
  );
}
