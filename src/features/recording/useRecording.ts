import { useCallback, useEffect, useRef, useState } from "react";
import { api, type LanguageCode, type Meeting, type Segment } from "../../api";
import { errorText } from "../../lib/errors";
import { useApiEvent } from "../../lib/hooks";
import { mergeSegments } from "../../lib/segments";
import { onLanguageChange } from "../../strings";

export type RecordingPhase = "idle" | "starting" | "recording" | "stopping" | "discarding";

export function useRecording(onInterrupted: (meetingId: string, message: string) => void) {
  const [phase, setPhase] = useState<RecordingPhase>("idle");
  const [meeting, setMeeting] = useState<Meeting | null>(null);
  const [segments, setSegments] = useState<Segment[]>([]);
  const [elapsed, setElapsed] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const id = useRef<string | null>(null);
  // A finished sentence: it cannot follow the UI into another language.
  useEffect(() => onLanguageChange(() => setError(null)), []);

  const reset = useCallback(() => {
    id.current = null;
    setMeeting(null);
    setPhase("idle");
  }, []);

  const begin = useCallback((next: Meeting, known: Segment[]) => {
    id.current = next.id;
    setMeeting(next);
    setSegments(known);
    setElapsed(Math.floor(next.durationSec));
    setPhase("recording");
  }, []);

  useApiEvent("recording:tick", (tick) => {
    if (tick.meetingId === id.current) setElapsed(Math.floor(tick.elapsedSec));
  });
  useApiEvent("transcript:segment", ({ meetingId, segment }) => {
    if (meetingId === id.current) setSegments((list) => mergeSegments(list, [segment]));
  });
  useApiEvent("recording:interrupted", ({ meetingId, message }) => {
    if (meetingId !== id.current) return;
    reset();
    onInterrupted(meetingId, message);
  });

  const start = async (displayId: number | null, language: LanguageCode) => {
    setPhase("starting");
    setError(null);
    try {
      begin(await api.startRecording(displayId, language), []);
    } catch (e) {
      setError(errorText(e));
      setPhase("idle");
    }
  };

  /** Picks up a recording that was already running when the window loaded. */
  const attach = useCallback(
    async (activeId: string) => {
      try {
        const detail = await api.getMeeting(activeId);
        begin(detail, detail.segments);
      } catch (e) {
        setError(errorText(e));
      }
    },
    [begin],
  );

  const finish = async (busy: RecordingPhase, action: () => Promise<Meeting | void>) => {
    setPhase(busy);
    setError(null);
    try {
      const result = await action();
      // An interruption may already have closed this recording.
      if (id.current === null) return null;
      reset();
      return result ?? null;
    } catch (e) {
      setError(errorText(e));
      setPhase(id.current ? "recording" : "idle");
      return null;
    }
  };

  return {
    phase, meeting, segments, elapsed, error, start, attach,
    stop: () => finish("stopping", api.stopRecording),
    discard: () => finish("discarding", api.discardRecording),
  };
}

export type Recording = ReturnType<typeof useRecording>;
