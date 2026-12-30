import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { api, type LanguageCode, type MediaFile, type Settings } from "../../api";
import { errorText } from "../../lib/errors";
import { dropOf, isGone, noteImport, useImport } from "../../lib/importing";
import { readSettings } from "../../lib/settings";
import { t } from "../../strings";

export interface ChosenFile extends MediaFile {
  path: string;
  /** Null when the settings cannot be read. */
  settings: Settings | null;
}

/** From a file to its meeting: choose or drop one, look into it, ask for the language, start. `open`: the home screen is showing and nothing is recorded. */
export function useImportFlow({ open, onStarted, onError }: {
  open: boolean;
  onStarted: (meetingId: string) => void;
  /** Null: a new try, so the last failure is old. */
  onError: (message: string | null, title?: string) => void;
}) {
  const importing = useImport() !== null;
  const [busy, setBusy] = useState<"reading" | "starting" | null>(null);
  const [chosen, setChosen] = useState<ChosenFile | null>(null);
  const [dragged, setDragged] = useState<string[] | null>(null);
  const latest = useRef({ open, busy, importing });
  useLayoutEffect(() => {
    latest.current = { open, busy, importing };
  });
  useEffect(() => {
    if (open) return;
    setChosen(null);
    setDragged(null);
  }, [open]);

  const attempt = async (what: "reading" | "starting", action: () => Promise<void>) => {
    setBusy(what);
    onError(null);
    try {
      await action();
    } catch (e) {
      onError(errorText(e), t.importing.failed);
    } finally {
      setBusy(null);
    }
  };
  const read = async (path: string) => {
    const [file, settings] = await Promise.all([api.inspectFile(path), readSettings().catch(() => null)]);
    // A recording may have started meanwhile, or another screen was opened.
    if (latest.current.open) setChosen({ ...file, path, settings });
  };

  const drag = useRef<Parameters<typeof api.onFileDrag>[0]>(() => {});
  useLayoutEffect(() => {
    drag.current = (event) => {
      const { open, busy, importing } = latest.current;
      setDragged(null);
      // A dialog is open: that question comes first.
      if (event.kind === "leave" || event.paths.length === 0 || !open || busy || document.querySelector("dialog[open]")) return;
      if (event.kind === "enter") return setDragged(event.paths);
      const drop = dropOf(event.paths, importing);
      if (drop === "import") void attempt("reading", () => read(event.paths[0]!));
      else onError(drop === "several" ? t.importing.several : t.importing.busy);
    };
  });
  useEffect(() => api.onFileDrag((event) => drag.current(event)), []);

  return {
    busy,
    chosen,
    drop: dragged && { paths: dragged, kind: dropOf(dragged, importing) },
    pick: () =>
      attempt("reading", async () => {
        const path = await api.pickMediaFile();
        if (path && latest.current.open) await read(path);
      }),
    start: (language: LanguageCode) => {
      if (!chosen) return;
      void attempt("starting", async () => {
        const { id } = await api.importFile(chosen.path, language);
        noteImport({ meetingId: id, fraction: 0, paused: false });
        if (latest.current.open && !isGone(id)) onStarted(id);
      });
    },
    close: () => setChosen(null),
  };
}

export type ImportFlow = ReturnType<typeof useImportFlow>;
