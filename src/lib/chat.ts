import type { KeyboardEvent } from "react";
import type { ChatStep } from "../api";
import { t } from "../strings";

/** Last part of a macOS or Windows path. */
export const baseName = (path: string) => path.split(/[\\/]/).pop() || path;

/** 8640 -> "8,6 KB" */
export function formatBytes(bytes: number): string {
  if (bytes < 1000) return `${bytes} B`;
  const [value, unit] = bytes < 1e6 ? [bytes / 1e3, "KB"] : bytes < 1e9 ? [bytes / 1e6, "MB"] : [bytes / 1e9, "GB"];
  return `${value.toLocaleString(t.locale, { maximumFractionDigits: 1 })} ${unit}`;
}

/** Joins a snapshot with text streamed while it was being fetched, without repeating the shared part. */
export function joinStream(snapshot: string, streamed: string): string {
  for (let n = Math.min(snapshot.length, streamed.length); n > 0; n -= 1) {
    if (snapshot.endsWith(streamed.slice(0, n))) return snapshot + streamed.slice(n);
  }
  return snapshot + streamed;
}

/** Adds a step, or updates the one with the same id in place. */
export function putStep(steps: ChatStep[], step: ChatStep): ChatStep[] {
  return steps.some((s) => s.id === step.id) ? steps.map((s) => (s.id === step.id ? step : s)) : [...steps, step];
}

/** Enter that means "send": not a new line, and not the end of a Vietnamese composition (229 in WebKit). */
export const isSendKey = (e: KeyboardEvent) =>
  e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing && e.keyCode !== 229;

export function readBase64(file: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).replace(/^[^,]*,/, ""));
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
}

/** Characters that reorder or hide text are spelled out, so that what the user approves is what they read. */
export function showHidden(text: string): string {
  return text.replace(/\r\n/g, "\n").replace(/[\u0000-\u0008\u000b-\u001f\u007f-\u009f\u200b-\u200f\u2028-\u202e\u2060-\u2069\ufeff]/g, (c) => `[U+${c.charCodeAt(0).toString(16).toUpperCase().padStart(4, "0")}]`);
}
