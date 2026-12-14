import type { QuotaWindow, Settings } from "./types";

export type WidgetThresholds = NonNullable<Settings["widgetThresholds"]>;

const DEFAULT_THRESHOLDS: WidgetThresholds = { warning: 75, critical: 90, blocked: 100 };

export function amount(usedPercent: number, showRemaining: boolean): number {
  const value = Math.max(0, Math.min(100, usedPercent));
  return showRemaining ? 100 - value : value;
}

export function quotaColor(usedPercent: number, thresholds?: WidgetThresholds): string {
  const limits = thresholds ?? DEFAULT_THRESHOLDS;
  if (usedPercent >= limits.blocked) return "#e74c3c";
  if (usedPercent >= limits.critical) return "#e67e22";
  if (usedPercent >= limits.warning) return "#f1c40f";
  return "var(--harness)";
}

export function quotaTextColor(usedPercent: number, thresholds?: WidgetThresholds): string {
  const limits = thresholds ?? DEFAULT_THRESHOLDS;
  if (usedPercent >= limits.blocked) return "var(--quota-blocked-text)";
  if (usedPercent >= limits.critical) return "var(--quota-critical-text)";
  if (usedPercent >= limits.warning) return "var(--quota-warning-text)";
  return "var(--text)";
}

function highest(windows: QuotaWindow[]): QuotaWindow {
  return windows.reduce((best, entry) => (entry.usedPercent > best.usedPercent ? entry : best));
}

export function selectCollapsedWindow(
  windows: QuotaWindow[],
  value: "session" | "weekly",
): QuotaWindow | null {
  if (windows.length === 0) return null;
  if (windows.length === 1) return windows[0];
  const label = value === "session" ? "Session" : "Weekly";
  const matches = windows.filter((entry) => entry.label === label);
  return matches.length > 0 ? highest(matches) : highest(windows);
}

export function showClaudeDesktopHint(
  id: string,
  quotaCount: number,
  authRequired: readonly string[],
  claudeDesktopOnly: boolean,
): boolean {
  return id === "claude" && quotaCount === 0 && claudeDesktopOnly && authRequired.includes("claude");
}
