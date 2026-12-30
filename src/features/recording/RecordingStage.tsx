import { useState } from "react";
import { Bars, Icon } from "../../components/Icon";
import { Confirm, ErrorNote } from "../../components/ui";
import { useImport } from "../../lib/importing";
import { formatClock } from "../../lib/time";
import { t } from "../../strings";
import { SoundMeter } from "./SoundMeter";
import type { Recording } from "./useRecording";

export function RecordingStage({ recording, meetingId, hasMic, claudeReady, onStop }: {
  recording: Recording; meetingId: string; hasMic: boolean; claudeReady: boolean; onStop: () => void;
}) {
  const [asking, setAsking] = useState(false);
  const { phase, elapsed, error } = recording;
  const busy = phase !== "recording";
  const importing = useImport();
  return (
    <div className="flood-content flex w-full max-w-sm flex-col items-center gap-5 text-white">
      <div className="text-center">
        <p className="flex items-center justify-center gap-2 font-semibold"><span className="live-dot size-2.5 rounded-full bg-white" />{t.recording.live}</p>
        <p role="timer" aria-label={t.recording.elapsed} className="wide text-7xl leading-tight font-semibold tracking-tight tabular-nums">{formatClock(elapsed)}</p>
      </div>
      <SoundMeter meetingId={meetingId} hasMic={hasMic} />
      <button
        type="button"
        disabled={busy}
        onClick={onStop}
        className="flex h-16 w-full items-center justify-center gap-3 rounded-xl bg-white text-lg font-semibold text-black transition-transform hover:scale-[1.015] focus-visible:outline-white active:scale-[0.98]"
      >
        {phase === "stopping" ? <Bars /> : <Icon name="stop" size={22} />}
        {phase === "stopping" ? t.recording.stopping : claudeReady ? t.recording.stopWithRecap : t.recording.stop}
      </button>
      {error && <div className="w-full text-ink"><ErrorNote message={error} /></div>}
      {asking ? (
        <div className="w-full">
          <Confirm
            title={t.recording.discardAsk}
            body={t.recording.discardBody}
            cancel={t.recording.discardKeep}
            confirm={phase === "discarding" ? t.recording.discarding : t.recording.discard}
            busy={busy}
            onCancel={() => setAsking(false)}
            onConfirm={() => void recording.discard()}
          />
        </div>
      ) : (
        <>
          <button type="button" disabled={busy} onClick={() => setAsking(true)} className="h-9 rounded-lg px-3 font-medium underline underline-offset-4 hover:bg-signal-hover focus-visible:outline-white">
            {t.recording.discard}
          </button>
          <p className="text-center text-[13px] text-balance">{t.recording.headphones}</p>
          {importing && <p className="text-center text-[13px] text-balance">{t.importing.waits}</p>}
        </>
      )}
    </div>
  );
}
