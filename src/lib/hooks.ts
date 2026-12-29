import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { api, type Events } from "../api";
import { t } from "../strings";

/** Subscribes once and always calls the latest handler. */
export function useApiEvent<K extends keyof Events>(event: K, handler: (payload: Events[K]) => void) {
  const latest = useRef(handler);
  useLayoutEffect(() => {
    latest.current = handler;
  });
  useEffect(() => api.on(event, (payload) => latest.current(payload)), [event]);
}

/** Runs when the user comes back to the window, e.g. from System Settings. */
export function useWindowFocus(handler: () => void) {
  const latest = useRef(handler);
  useLayoutEffect(() => {
    latest.current = handler;
  });
  useEffect(() => {
    const run = () => latest.current();
    window.addEventListener("focus", run);
    return () => window.removeEventListener("focus", run);
  }, []);
}

export function useCopy(onError: (message: string) => void) {
  const [copied, setCopied] = useState(false);
  const timer = useRef(0);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  const copy = useCallback(
    async (text: string) => {
      try {
        await navigator.clipboard.writeText(text);
        setCopied(true);
        window.clearTimeout(timer.current);
        timer.current = window.setTimeout(() => setCopied(false), 1800);
      } catch {
        onError(t.common.copyFailed);
      }
    },
    [onError],
  );
  return { copied, copy };
}
