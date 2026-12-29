import { useLayoutEffect, useRef, useState } from "react";
import { api, type ChatAnswer, type ChatOptions, type ChatRequest, type ChatStep, type MeetingDetail } from "../../api";
import { baseName, joinStream, putStep } from "../../lib/chat";
import { errorText } from "../../lib/errors";
import { useApiEvent } from "../../lib/hooks";

export interface Turn {
  /** The message being answered; null when it was sent before this page opened. */
  asked: { text: string; attachments: string[] } | null;
  running: boolean;
  text: string;
  steps: ChatStep[];
  requests: ChatRequest[];
}

const IDLE: Turn = { asked: null, running: false, text: "", steps: [], requests: [] };

/** The turn Claude is working on now. Finished turns live in `detail.chat`. */
export function useChatTurn(id: string, detail: MeetingDetail | null, refetch: () => Promise<boolean>) {
  const [turn, setTurn] = useState<Turn>(IDLE);
  const [error, setError] = useState<string | null>(null);
  const restored = useRef(false);
  const closed = useRef(new Set<string>());

  // Opened in the middle of a turn: put the snapshot in front of what was streamed meanwhile.
  useLayoutEffect(() => {
    if (!detail || restored.current) return;
    restored.current = true;
    if (!detail.busy || detail.status === "recapping") return;
    setTurn((now) => ({
      ...now,
      running: true,
      text: joinStream(detail.chatText, now.text),
      steps: now.steps.reduce(putStep, detail.chatSteps),
      requests: [...detail.chatRequests, ...now.requests.filter((r) => !detail.chatRequests.some((s) => s.id === r.id))].filter(
        (r) => !closed.current.has(r.id),
      ),
    }));
  }, [detail]);

  const close = (requestId: string) => {
    closed.current.add(requestId);
    setTurn((now) => ({ ...now, requests: now.requests.filter((r) => r.id !== requestId) }));
  };

  useApiEvent("claude:delta", ({ meetingId, kind, text }) => {
    if (meetingId === id && kind === "chat") setTurn((now) => ({ ...now, running: true, text: now.text + text }));
  });
  useApiEvent("chat:step", ({ meetingId, step }) => {
    if (meetingId === id) setTurn((now) => ({ ...now, running: true, steps: putStep(now.steps, step) }));
  });
  useApiEvent("chat:request", ({ meetingId, request }) => {
    if (meetingId !== id || closed.current.has(request.id)) return;
    setTurn((now) => ({ ...now, running: true, requests: [...now.requests.filter((r) => r.id !== request.id), request] }));
  });
  useApiEvent("chat:request-closed", ({ meetingId, requestId }) => {
    if (meetingId === id) close(requestId);
  });
  useApiEvent("claude:done", ({ meetingId, kind, error: failure }) => {
    if (meetingId !== id || kind !== "chat") return;
    setError(failure);
    // Swap the streamed text for the saved one only after it arrived, so nothing blinks.
    void refetch().then((ok) => setTurn((now) => (ok ? IDLE : { ...now, running: false, requests: [] })));
  });

  /** False when the message was not accepted, so the composer can give it back. */
  const send = async (text: string, options: ChatOptions): Promise<boolean> => {
    setError(null);
    setTurn({ ...IDLE, running: true, asked: { text, attachments: options.attachments.map(baseName) } });
    try {
      await api.sendChat(id, text, options);
      return true;
    } catch (e) {
      setError(errorText(e));
      setTurn(IDLE);
      return false;
    }
  };

  const answer = async (requestId: string, value: ChatAnswer) => {
    await api.answerChat(id, requestId, value);
    close(requestId);
  };

  return { turn, error, send, answer };
}

export type ChatState = ReturnType<typeof useChatTurn>;
