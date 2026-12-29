import { useCallback, useEffect, useRef, useState } from "react";
import { api, type MeetingDetail } from "../../api";
import { errorText } from "../../lib/errors";
import { useApiEvent, useWindowFocus } from "../../lib/hooks";
import { linesOf } from "../../lib/remark";
import { mergeSegments } from "../../lib/segments";

/** One meeting, kept fresh from events, plus whatever Claude is saying right now. */
export function useMeetingDetail(id: string) {
  const [detail, setDetail] = useState<MeetingDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [progress, setProgress] = useState("");
  const [reply, setReply] = useState("");
  /** The message being answered; null when chat is idle. */
  const [asked, setAsked] = useState<string | null>(null);
  const [chatError, setChatError] = useState<string | null>(null);
  /** Lines of the recap before the last edit made through chat. */
  const [before, setBefore] = useState<ReadonlySet<string> | null>(null);
  const request = useRef(0);
  const current = useRef<MeetingDetail | null>(null);

  const refetch = useCallback(async () => {
    const mine = ++request.current;
    try {
      const next = await api.getMeeting(id);
      if (mine !== request.current) return;
      const prev = current.current;
      if (prev?.recap && next.recap && prev.recap !== next.recap && prev.status === "ready" && next.status === "ready") {
        setBefore(linesOf(prev.recap));
      }
      current.current = next;
      setDetail(next);
      setError(null);
    } catch (e) {
      if (mine === request.current) setError(errorText(e));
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
    if (meetingId !== id) return;
    if (kind === "recap") setProgress((p) => p + text);
    else setReply((r) => r + text);
  });
  useApiEvent("claude:done", ({ meetingId, kind, error: failure }) => {
    if (meetingId !== id) return;
    if (kind === "chat") setChatError(failure);
    // Swap the streamed text for the saved one only after it arrived, so nothing blinks.
    void refetch().then(() => {
      if (kind === "recap") {
        setProgress("");
      } else {
        setReply("");
        setAsked(null);
      }
    });
  });

  const send = async (text: string) => {
    setChatError(null);
    setReply("");
    setAsked(text);
    try {
      await api.sendChat(id, text);
    } catch (e) {
      setChatError(errorText(e));
      setAsked(null);
    }
  };

  const runRecap = async () => {
    setProgress("");
    await api.runRecap(id);
    await refetch();
  };

  return { detail, error, progress, reply, asked, chatError, before, refetch, send, runRecap };
}

export type MeetingState = ReturnType<typeof useMeetingDetail>;
