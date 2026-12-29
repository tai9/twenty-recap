import type { Shot } from "../api";

/** Finds the screenshot a Markdown image points to. Anything not taken by the app returns null. */
export function resolveShot(src: string | undefined, shots: Shot[]): Shot | null {
  if (!src) return null;
  let file = src;
  try {
    file = decodeURI(src);
  } catch {
    // Not URI-encoded; compare it as written.
  }
  file = file.replace(/^\.\//, "").replaceAll("\\", "/");
  return shots.find((shot) => shot.file.replaceAll("\\", "/") === file) ?? null;
}

/** Local image paths mean nothing once pasted elsewhere, so they are dropped. */
export function recapForClipboard(recap: string): string {
  return recap
    .replace(/!\[[^\]]*\]\([^)]*\)/g, "")
    .replace(/[ \t]+$/gm, "")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

const normalize = (text: string) => text.trim().replace(/\s+/g, " ").toLocaleLowerCase();

/** The recap often opens with the meeting title, which the page header already shows. */
export function dropTitle(recap: string, title: string): string {
  const match = /^\s*#\s+(.+?)\s*#*\s*(?:\n|$)/.exec(recap);
  return match && normalize(match[1] ?? "") === normalize(title) ? recap.slice(match[0].length) : recap;
}
