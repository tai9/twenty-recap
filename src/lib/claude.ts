import type { AppStatus, ClaudeSetup } from "../api/types";

export type ConnectView = "hidden" | "install" | "login" | "checking" | "installing" | "signing_in" | "error" | "connected";

/**
 * Recognised by the backend's words, in both languages: a saved message keeps the language it was written in.
 * How it begins when Claude refuses the account.
 */
const SIGNED_OUT = ["Claude is not signed in", "Claude chưa đăng nhập"];
/** Part of it when Claude Desktop cannot be opened. */
const NO_DESKTOP = ["Install Claude Desktop", "Hãy cài Claude Desktop"];

export const needsDesktop = (message: string) => NO_DESKTOP.some((words) => message.includes(words));

/** What the connect card shows. `failure` is the error of the recap or chat next to it. */
export function connectView(claude: AppStatus["claude"] | undefined, setup: ClaudeSetup, failure?: string | null): ConnectView {
  const { phase } = setup;
  if (phase === "checking" || phase === "installing" || phase === "signing_in" || phase === "error") return phase;
  if (claude === "missing") return "install";
  if (claude === "logged_out") return "login";
  if (claude !== "ready") return "hidden";
  if (phase === "done") return "connected";
  return failure && SIGNED_OUT.some((words) => failure.startsWith(words)) ? "login" : "hidden";
}
