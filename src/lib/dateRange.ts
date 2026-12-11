import { resolveCycleRange } from "./billingCycle";
import { SOURCE_LABEL } from "./sourceLabels";
import type { BillingCycleStarts, Source } from "./types";

export type DatePreset = "all" | "today" | "yesterday" | "this-week" | "last-week" | "this-month" | "last-month" | "this-cycle" | "last-cycle" | "custom";
export interface DateRange { preset: DatePreset; from: string | null; to: string | null }
export const defaultDateRange = (now = new Date()): DateRange => resolveDateRange({ preset: "this-month", from: null, to: null }, now);
const presets: DatePreset[] = ["all", "today", "yesterday", "this-week", "last-week", "this-month", "last-month", "this-cycle", "last-cycle", "custom"];
export const isCyclePreset = (p: DatePreset) => p === "this-cycle" || p === "last-cycle";
const sources = Object.keys(SOURCE_LABEL) as Source[];
const dayString = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;

/** Resolve presets in local calendar time; weeks start on Monday. */
export function resolveDateRange(range: DateRange, now = new Date(), cycles?: BillingCycleStarts): DateRange {
  if (range.preset === "custom") return range;
  if (range.preset === "all") return { preset: "all", from: null, to: null };
  if (isCyclePreset(range.preset)) {
    const spans = sources.map((src) => resolveCycleRange(src, cycles ?? {}, range.preset === "this-cycle" ? 0 : -1, now));
    return {
      preset: range.preset,
      from: spans.reduce((a, c) => (c.from < a ? c.from : a), spans[0].from),
      to: spans.reduce((a, c) => (c.to > a ? c.to : a), spans[0].to),
    };
  }
  const start = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const end = new Date(start);
  switch (range.preset) {
    case "yesterday": start.setDate(start.getDate() - 1); end.setDate(end.getDate() - 1); break;
    case "this-week": start.setDate(start.getDate() - (start.getDay() + 6) % 7); end.setTime(start.getTime()); end.setDate(end.getDate() + 6); break;
    case "last-week": start.setDate(start.getDate() - (start.getDay() + 6) % 7 - 7); end.setTime(start.getTime()); end.setDate(end.getDate() + 6); break;
    case "this-month": start.setDate(1); end.setMonth(end.getMonth() + 1, 0); break;
    case "last-month": start.setDate(1); start.setMonth(start.getMonth() - 1); end.setDate(0); break;
  }
  return { preset: range.preset, from: dayString(start), to: dayString(end) };
}

const validDate = (value: unknown): value is string | null => value === null || (typeof value === "string" && /^\d{4}-\d{2}-\d{2}$/.test(value) && !Number.isNaN(Date.parse(value)) && new Date(`${value}T00:00:00`).getDate() === Number(value.slice(8)));
export interface ParseOptions { allowCycle?: boolean; fallback?: DatePreset; cycles?: BillingCycleStarts }
export function parseDateRange(raw: string | null, now = new Date(), opts: ParseOptions = {}): DateRange {
  const fb = (n: Date) => resolveDateRange({ preset: opts.fallback ?? "this-month", from: null, to: null }, n, opts.cycles);
  try {
    const value = JSON.parse(raw ?? "null");
    if (!value || !presets.includes(value.preset) || (isCyclePreset(value.preset) && !opts.allowCycle) || !validDate(value.from) || !validDate(value.to)) return fb(now);
    return resolveDateRange({ preset: value.preset, from: value.from, to: value.to }, now, opts.cycles);
  } catch { return fb(now); }
}
