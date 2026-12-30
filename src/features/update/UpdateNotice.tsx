import { useRef } from "react";
import { dismissUpdate, quarter, updateNotice, useUpdate } from "../../lib/update";
import { t } from "../../strings";
import { UpdatePanel, updateTitle } from "./UpdatePanel";

/** At the foot of the meetings on the home screen, so that nothing moves away under the pointer when it appears. */
export function UpdateNotice() {
  const { info, dismissed, problem, install, openPage } = useUpdate();
  const box = useRef<HTMLElement>(null);
  const state = updateNotice(info?.state, dismissed);
  const percent = state?.kind === "downloading" ? quarter(state.received, state.total) : 0;
  return (
    <>
      <p role="status" className="sr-only">{state && state.kind !== "error" && `${updateTitle(state)}${percent ? `, ${percent}%` : ""}`}</p>
      {state && (
        <section ref={box} tabIndex={-1} aria-label={t.update.label} className="shrink-0 border-t border-line px-6 py-3.5 outline-none">
          <UpdatePanel
            state={state}
            problem={problem}
            onInstall={() => {
              // The button goes away; the keyboard stays here.
              box.current?.focus();
              void install();
            }}
            onOpenPage={() => void openPage()}
            onDismiss={state.version === null ? undefined : () => state.version && dismissUpdate(state.version)}
          />
        </section>
      )}
    </>
  );
}
