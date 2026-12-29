import type { AppStatus, ClaudeSetup } from "../api/types";

export type ConnectView = "hidden" | "install" | "login" | "checking" | "installing" | "signing_in" | "error" | "connected";

/** How the backend's message begins when Claude refuses the account. */
const SIGNED_OUT = "Claude chưa đăng nhập";

/** What the connect card shows. `failure` is the error of the recap or chat next to it. */
export function connectView(claude: AppStatus["claude"] | undefined, setup: ClaudeSetup, failure?: string | null): ConnectView {
  const { phase } = setup;
  if (phase === "checking" || phase === "installing" || phase === "signing_in" || phase === "error") return phase;
  if (claude === "missing") return "install";
  if (claude === "logged_out") return "login";
  if (claude !== "ready") return "hidden";
  if (phase === "done") return "connected";
  return failure?.startsWith(SIGNED_OUT) ? "login" : "hidden";
}
