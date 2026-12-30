import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { api, type UpdateInfo, type UpdateState } from "../api";
import { errorText } from "./errors";

interface Store {
  /** Null until the backend answered. */
  info: UpdateInfo | null;
  /** The version the user said "not now" to, until the app is closed. */
  dismissed: string | null;
}
let store: Store = { info: null, dismissed: null };
const listeners = new Set<() => void>();
const set = (patch: Partial<Store>) => {
  store = { ...store, ...patch };
  listeners.forEach((listener) => listener());
};

let listening = false;
/** Once, for as long as the window lives: a download goes on while no screen shows it. */
function listen() {
  if (listening) return;
  listening = true;
  api.on("update:changed", (info) => set({ info }));
  // An event that came first is newer than this answer. Without an answer the next event fills it in.
  api.getUpdate().then((info) => store.info ?? set({ info }), () => {});
}

export const dismissUpdate = (version: string) => set({ dismissed: version });

/** `problem`: why the last click here led nowhere, e.g. a meeting is being recorded. It is gone with the screen, when it may no longer be true. */
export function useUpdate() {
  useEffect(listen, []);
  const { info, dismissed } = useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    () => store,
  );
  const [problem, setProblem] = useState<string | null>(null);
  const running = useRef(false);
  const run = async (action: () => Promise<unknown>) => {
    // A double click is one click.
    if (running.current) return;
    running.current = true;
    setProblem(null);
    try {
      await action();
    } catch (e) {
      setProblem(errorText(e));
    } finally {
      running.current = false;
    }
  };
  return {
    info,
    dismissed,
    problem,
    check: () => run(async () => set({ info: await api.checkForUpdate() })),
    install: () => {
      // From now on the user wants to know how it goes.
      set({ dismissed: null });
      return run(() => api.installUpdate());
    },
    openPage: () => run(() => api.openDownloadPage()),
  };
}

/** States with a version to talk about. A failed check is only told where it was asked for, in Settings. */
export type VersionState = Exclude<UpdateState, { kind: "idle" | "checking" }>;

/** What the home screen shows. */
export function updateNotice(state: UpdateState | undefined, dismissed: string | null): VersionState | null {
  if (!state || state.kind === "idle" || state.kind === "checking") return null;
  if (state.kind === "error" && state.step === "check") return null;
  const canWait = state.kind !== "downloading" && state.kind !== "installing";
  // Without a version there is a message that must not go away: where the app was moved to.
  return canWait && state.version !== null && state.version === dismissed ? null : state;
}

/** Percent of a download, in quarters: a screen reader says every change. */
export const quarter = (received: number, total: number | null) => (total ? Math.min(100, Math.floor((received / total) * 4) * 25) : 0);
