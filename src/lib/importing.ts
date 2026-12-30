import { useEffect, useSyncExternalStore } from "react";
import { api, type Events, type ImportProgress } from "../api";

type Outcome = Events["import:ended"]["outcome"];

export interface Imports {
  /** The file being imported; there is one at a time. */
  now: ImportProgress | null;
  /** How the ones that are over ended, by meeting. */
  ended: ReadonlyMap<string, Outcome>;
}

export const NONE: Imports = { now: null, ended: new Map() };

/** What a slower answer says: it only fills in, and never brings back an import that is over. */
export const known = (all: Imports, found: ImportProgress | null): Imports => (all.now || !found || all.ended.has(found.meetingId) ? all : { ...all, now: found });

export const moved = (all: Imports, now: ImportProgress): Imports => (all.ended.has(now.meetingId) ? all : { ...all, now });

export const over = ({ now, ended }: Imports, meetingId: string, outcome: Outcome): Imports => ({
  now: now?.meetingId === meetingId ? null : now,
  ended: new Map(ended).set(meetingId, outcome),
});

let imports = NONE;
const listeners = new Set<() => void>();
const set = (next: Imports) => {
  imports = next;
  listeners.forEach((listener) => listener());
};

let listening = false;
/** Once, for as long as the window lives: an import goes on while no screen shows it. */
function listen() {
  if (listening) return;
  listening = true;
  api.on("import:progress", (now) => set(moved(imports, now)));
  api.on("import:ended", ({ meetingId, outcome }) => set(over(imports, meetingId, outcome)));
}

export const noteImport = (found: ImportProgress | null) => set(known(imports, found));

/** Cancelled or failed: there is no such meeting any more. */
export const isGone = (meetingId: string) => {
  const outcome = imports.ended.get(meetingId);
  return outcome === "cancelled" || outcome === "failed";
};

export function useImport(): ImportProgress | null {
  useEffect(listen, []);
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    () => imports.now,
  );
}

export const percentOf = ({ fraction }: ImportProgress) => Math.floor(Math.min(1, Math.max(0, fraction)) * 100);

/** What dropping these files would do. Whether a single one can be read only the backend knows. */
export const dropOf = (paths: readonly string[], importing: boolean): "import" | "several" | "busy" => (importing ? "busy" : paths.length > 1 ? "several" : "import");

export const fileName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;
