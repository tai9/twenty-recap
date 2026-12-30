import { describe, expect, it } from "vitest";
import type { ClaudeSetup } from "../api/types";
import { connectView, needsDesktop } from "./claude";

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
    for (const refused of [
      "Claude is not signed in. Open Claude Code and sign in again. (401)",
      "Claude chưa đăng nhập. Mở Claude Code và đăng nhập lại. (401)",
    ]) {
      expect(connectView("ready", setup("idle"), refused)).toBe("login");
      expect(connectView("ready", setup("done"), refused)).toBe("connected");
    }
    expect(connectView("ready", setup("idle"), "Claude has reached its usage limit.")).toBe("hidden");
    expect(connectView("ready", setup("idle"), "Claude đã hết hạn mức.")).toBe("hidden");
  });
});

it("offers the download when Claude Desktop is missing, in both languages", () => {
  expect(needsDesktop("Could not open Claude Desktop. Install Claude Desktop and try again.")).toBe(true);
  expect(needsDesktop("Không mở được Claude Desktop. Hãy cài Claude Desktop rồi thử lại.")).toBe(true);
  expect(needsDesktop("Claude is still answering in the app.")).toBe(false);
});
