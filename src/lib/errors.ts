import { t } from "../strings";

/** The backend rejects with a sentence in the UI language; anything else falls back to a readable message. */
export function errorText(error: unknown): string {
  if (typeof error === "string" && error.trim()) return error;
  if (error instanceof Error && error.message) return error.message;
  return t.common.unknownError;
}
