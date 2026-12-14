import { describe, expect, it } from "vitest";
import { amount, quotaColor, quotaTextColor, selectCollapsedWindow, showClaudeDesktopHint } from "./widgetQuota";
import type { QuotaWindow } from "./types";

const win = (label: string, usedPercent: number, harness: QuotaWindow["harness"] = "claude"): QuotaWindow => ({
  harness,
  label,
  usedPercent,
  resetsAt: null,
});

describe("amount", () => {
  it("returns used percent when not showing remaining", () => {
    expect(amount(30, false)).toBe(30);
  });

  it("inverts to remaining percent when showing remaining", () => {
    expect(amount(30, true)).toBe(70);
  });

  it("clamps used percent below 0 to 0", () => {
    expect(amount(-10, false)).toBe(0);
    expect(amount(-10, true)).toBe(100);
  });

  it("clamps used percent above 100 to 100", () => {
    expect(amount(150, false)).toBe(100);
    expect(amount(150, true)).toBe(0);
  });
});

describe("quotaColor default thresholds", () => {
  it("uses harness colour below warning", () => {
    expect(quotaColor(74.9)).toBe("var(--harness)");
  });

  it("uses yellow at warning boundary (75)", () => {
    expect(quotaColor(75)).toBe("#f1c40f");
    expect(quotaColor(89.9)).toBe("#f1c40f");
  });

  it("uses orange at critical boundary (90)", () => {
    expect(quotaColor(90)).toBe("#e67e22");
    expect(quotaColor(99.9)).toBe("#e67e22");
  });

  it("uses red at blocked boundary (100)", () => {
    expect(quotaColor(100)).toBe("#e74c3c");
    expect(quotaColor(120)).toBe("#e74c3c");
  });
});

describe("quotaColor custom thresholds", () => {
  const thresholds = { warning: 50, critical: 80, blocked: 95 };

  it("applies custom boundaries", () => {
    expect(quotaColor(49.9, thresholds)).toBe("var(--harness)");
    expect(quotaColor(50, thresholds)).toBe("#f1c40f");
    expect(quotaColor(80, thresholds)).toBe("#e67e22");
    expect(quotaColor(95, thresholds)).toBe("#e74c3c");
  });

  it("ignores defaults when thresholds supplied", () => {
    expect(quotaColor(75, thresholds)).toBe("#f1c40f");
  });
});

describe("selectCollapsedWindow", () => {
  it("returns null for empty list", () => {
    expect(selectCollapsedWindow([], "session")).toBeNull();
    expect(selectCollapsedWindow([], "weekly")).toBeNull();
  });

  it("returns the only window regardless of label or value", () => {
    const only = win("Opus", 12);
    expect(selectCollapsedWindow([only], "session")).toBe(only);
    expect(selectCollapsedWindow([only], "weekly")).toBe(only);
  });

  it("selects the Session window when present", () => {
    const session = win("Session", 20);
    const weekly = win("Weekly", 90);
    expect(selectCollapsedWindow([weekly, session], "session")).toBe(session);
  });

  it("selects the Weekly window when present", () => {
    const session = win("Session", 90);
    const weekly = win("Weekly", 20);
    expect(selectCollapsedWindow([session, weekly], "weekly")).toBe(weekly);
  });

  it("falls back to highest usedPercent overall when no label matches", () => {
    const a = win("Opus", 40);
    const b = win("Sonnet", 80);
    const c = win("Haiku", 60);
    expect(selectCollapsedWindow([a, b, c], "session")).toBe(b);
    expect(selectCollapsedWindow([a, b, c], "weekly")).toBe(b);
  });

  it("picks highest usedPercent among several matching windows", () => {
    const low = win("Session", 10, "claude");
    const high = win("Session", 70, "codex");
    const other = win("Session", 50, "gemini");
    expect(selectCollapsedWindow([low, high, other], "session")).toBe(high);
  });
});

describe("showClaudeDesktopHint", () => {
  it("shows only for claude without quota, auth required, desktop-only", () => {
    expect(showClaudeDesktopHint("claude", 0, ["claude"], true)).toBe(true);
    expect(showClaudeDesktopHint("claude", 0, ["claude"], false)).toBe(false);
    expect(showClaudeDesktopHint("claude", 1, ["claude"], true)).toBe(false);
    expect(showClaudeDesktopHint("claude", 0, [], true)).toBe(false);
    expect(showClaudeDesktopHint("codex", 0, ["claude"], true)).toBe(false);
  });
});

describe("quotaTextColor", () => {
  it("uses text colour below the default warning threshold", () => {
    expect(quotaTextColor(74)).toBe("var(--text)");
  });

  it("uses text tokens at the default thresholds", () => {
    expect(quotaTextColor(75)).toBe("var(--quota-warning-text)");
    expect(quotaTextColor(90)).toBe("var(--quota-critical-text)");
    expect(quotaTextColor(100)).toBe("var(--quota-blocked-text)");
  });

  it("honours custom thresholds", () => {
    const limits = { warning: 50, critical: 60, blocked: 70 };
    expect(quotaTextColor(49, limits)).toBe("var(--text)");
    expect(quotaTextColor(50, limits)).toBe("var(--quota-warning-text)");
    expect(quotaTextColor(60, limits)).toBe("var(--quota-critical-text)");
    expect(quotaTextColor(70, limits)).toBe("var(--quota-blocked-text)");
  });
});
