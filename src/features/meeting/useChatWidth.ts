import { useCallback, useState } from "react";

const KEY = "chat-width";

/** Width chosen by dragging; null follows the window. CSS keeps it inside what the window allows. */
export function useChatWidth() {
  const [width, setWidth] = useState<number | null>(() => Number(localStorage.getItem(KEY)) || null);
  const change = useCallback((next: number | null) => {
    setWidth(next);
    if (next === null) localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, String(Math.round(next)));
  }, []);
  return [width, change] as const;
}
