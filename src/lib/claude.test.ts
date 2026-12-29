import { describe, expect, it } from "vitest";
import type { ClaudeSetup } from "../api/types";
import { connectView } from "./claude";

const setup = (phase: ClaudeSetup["phase"]): ClaudeSetup => ({ phase, message: null, canReopen: false });

describe("connectView", () => {
  it("offers what is missing", () => {
    expect(connectView("missing", setup("idle"))).toBe("install");
    expect(connectView("logged_out", setup("idle"))).toBe("login");
    expect(connectView("ready", setup("idle"))).toBe("hidden");
    expect(connectView(undefined, setup("idle"))).toBe("hidden");
  });

  it("follows a run, also on a screen opened halfway", () => {
    for (const phase of ["checking", "installing", "signing_in", "error"] as const) {
      expect(connectView("missing", setup(phase))).toBe(phase);
    }
  });

  it("says connected after a run, unless Claude is gone again", () => {
    expect(connectView("ready", setup("done"))).toBe("connected");
    expect(connectView("logged_out", setup("done"))).toBe("login");
  });

  it("offers to sign in again when Claude refuses an account the CLI calls signed in", () => {
    const refused = "Claude chưa đăng nhập. Mở Claude Code và đăng nhập lại. (401)";
    expect(connectView("ready", setup("idle"), refused)).toBe("login");
    expect(connectView("ready", setup("done"), refused)).toBe("connected");
    expect(connectView("ready", setup("idle"), "Claude đã hết hạn mức.")).toBe("hidden");
  });
});
