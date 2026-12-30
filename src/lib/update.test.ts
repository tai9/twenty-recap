import { expect, it, vi } from "vitest";
import type { UpdateState } from "../api";
import { quarter, updateNotice } from "./update";

vi.mock("../api", () => ({ api: {} }));

const version = "0.4.0";
const failed = (step: "check" | "download" | "install"): UpdateState => ({ kind: "error", step, reason: "offline", message: "", version: step === "check" ? null : version });

it("shows on the home screen only what has a version, and a failure only after a click on update", () => {
  const shown = (state: UpdateState | undefined) => updateNotice(state, null) !== null;
  expect([undefined, { kind: "idle" } as const, { kind: "checking" } as const, failed("check")].some(shown)).toBe(false);
  expect([{ kind: "available", version, notes: null } as const, { kind: "ready", version, notes: null } as const, failed("download"), failed("install")].every(shown)).toBe(true);
});

it("stays away after not now, until there is a newer version or work going on", () => {
  const shown = (state: UpdateState) => updateNotice(state, version) !== null;
  expect(shown({ kind: "available", version, notes: null })).toBe(false);
  expect(shown({ kind: "ready", version, notes: null })).toBe(false);
  expect(shown(failed("install"))).toBe(false);
  expect(shown({ kind: "available", version: "0.4.1", notes: null })).toBe(true);
  expect(shown({ kind: "downloading", version, received: 0, total: null })).toBe(true);
  expect(shown({ kind: "installing", version })).toBe(true);
});

it("keeps an installation that cannot be tried again on the screen", () => {
  const lost: UpdateState = { kind: "error", step: "install", reason: "other", message: "moved to /x/old.app", version: null };
  expect(updateNotice(lost, null)).toBe(lost);
  expect(updateNotice(lost, version)).toBe(lost);
});

it("tells the progress in quarters", () => {
  expect([0, 24, 25, 74, 99, 100, 130].map((n) => quarter(n, 100))).toEqual([0, 0, 25, 50, 75, 100, 100]);
  expect(quarter(50, null)).toBe(0);
});
