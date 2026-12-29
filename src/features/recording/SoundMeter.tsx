import { useRef, useState } from "react";
import { useApiEvent } from "../../lib/hooks";
import { t } from "../../strings";

const COLUMNS = 60;
const HEARD = 0.015;
/** Ticks a lane stays "heard" after the last sound: about 2 seconds. */
const HOLD = 10;

/** Speech sits low on a linear scale; the square root makes it visible. */
const height = (level: number) => Math.max(0.03, Math.sqrt(Math.min(1, Math.max(0, level))));

/** The last 12 seconds of sound: my voice grows up in white, everyone else grows down in black. */
export function SoundMeter({ meetingId, hasMic }: { meetingId: string; hasMic: boolean }) {
  const [history, setHistory] = useState<{ n: number; mic: number; system: number }[]>([]);
  const [heard, setHeard] = useState({ me: false, others: false });
  const last = useRef({ n: 0, me: -HOLD, others: -HOLD });

  useApiEvent("recording:tick", (tick) => {
    if (tick.meetingId !== meetingId) return;
    const mark = last.current;
    mark.n += 1;
    if (tick.micLevel > HEARD) mark.me = mark.n;
    if (tick.systemLevel > HEARD) mark.others = mark.n;
    const me = mark.n - mark.me < HOLD;
    const others = mark.n - mark.others < HOLD;
    setHeard((h) => (h.me === me && h.others === others ? h : { me, others }));
    // No need to draw while the window is minimised.
    if (!document.hidden) setHistory((h) => [...h.slice(1 - COLUMNS), { n: mark.n, mic: tick.micLevel, system: tick.systemLevel }]);
  });

  const label = (on: boolean) => (on ? t.recording.heard : t.recording.quiet);
  return (
    <div className="w-full">
      <p className="font-semibold text-white">{t.speaker.me}: {hasMic ? label(heard.me) : t.recording.noMic}</p>
      <div className="my-2 flex h-28 justify-end gap-[3px]" aria-hidden="true">
        {history.map(({ n, mic, system }) => (
          <span key={n} className="grid w-[3px] shrink-0 grid-rows-2 gap-0.5">
            <i className="origin-bottom bg-white" style={{ transform: `scaleY(${height(mic)})` }} />
            <i className="origin-top bg-black" style={{ transform: `scaleY(${height(system)})` }} />
          </span>
        ))}
      </div>
      <p className="font-semibold text-black">{t.speaker.others}: {label(heard.others)}</p>
    </div>
  );
}
