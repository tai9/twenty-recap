import { useCallback, useEffect, useRef, useState } from "react";
import { api, type MeetingDetail, type RecapEffort, type RecapModel } from "../../api";
import { errorText } from "../../lib/errors";
import { useApiEvent, useWindowFocus } from "../../lib/hooks";
import { linesOf } from "../../lib/remark";
import { mergeSegments } from "../../lib/segments";
import { useChatTurn } from "./useChatTurn";

/** One meeting, kept fresh from events, plus whatever Claude is saying right now. */
export function useMeetingDetail(id: string) {
  const [detail, setDetail] = useState<MeetingDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [progress, setProgress] = useState("");
  /** Lines of the recap before the last edit made through chat. */
  const [before, setBefore] = useState<ReadonlySet<string> | null>(null);
  const request = useRef(0);
  const current = useRef<MeetingDetail | null>(null);

  const refetch = useCallback(async (): Promise<boolean> => {
    const mine = ++request.current;
    try {
      const next = await api.getMeeting(id);
      if (mine !== request.current) return true;
      const prev = current.current;
      if (prev?.recap && next.recap && prev.recap !== next.recap && prev.status === "ready" && next.status === "ready") {
        setBefore(linesOf(prev.recap));
      }
      current.current = next;
      setDetail(next);
      setError(null);
      return true;
    } catch (e) {
      if (mine === request.current) setError(errorText(e));
      return false;
    }
  }, [id]);

  useEffect(() => {
    void refetch();
    return () => {
      request.current += 1;
    };
  }, [refetch]);

  // A Claude session in the terminal may have edited recap.md meanwhile.
  useWindowFocus(() => void refetch());

  useEffect(() => {
    if (!before) return;
    const timer = window.setTimeout(() => setBefore(null), 20_000);
    return () => window.clearTimeout(timer);
  }, [before]);

  useApiEvent("meeting:updated", (meeting) => {
    if (meeting.id === id) void refetch();
  });
  useApiEvent("transcript:segment", ({ meetingId, segment }) => {
    if (meetingId === id) setDetail((d) => d && { ...d, segments: mergeSegments(d.segments, [segment]) });
  });
  useApiEvent("claude:delta", ({ meetingId, kind, text }) => {
    if (meetingId === id && kind === "recap") setProgress((p) => p + text);
  });
  useApiEvent("claude:done", ({ meetingId, kind }) => {
    if (meetingId === id && kind === "recap") void refetch().then(() => setProgress(""));
  });
  const chat = useChatTurn(id, detail, refetch);

  const runRecap = async () => {
    setProgress("");
    await api.runRecap(id);
    await refetch();
  };

  const rewriteRecap = async (model: RecapModel, effort: RecapEffort) => {
    setProgress("");
    await api.rewriteRecap(id, model, effort);
    await refetch();
  };

  return { detail, error, progress, chat, before, refetch, runRecap, rewriteRecap };
}

export type MeetingState = ReturnType<typeof useMeetingDetail>;
