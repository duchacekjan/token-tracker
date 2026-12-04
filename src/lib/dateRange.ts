export type DatePreset = "all" | "today" | "yesterday" | "this-week" | "last-week" | "this-month" | "last-month" | "custom";
export interface DateRange { preset: DatePreset; from: string | null; to: string | null }
export const defaultDateRange = (now = new Date()): DateRange => resolveDateRange({ preset: "this-month", from: null, to: null }, now);
const presets: DatePreset[] = ["all", "today", "yesterday", "this-week", "last-week", "this-month", "last-month", "custom"];
const dayString = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;

/** Resolve presets in local calendar time; weeks start on Monday. */
export function resolveDateRange(range: DateRange, now = new Date()): DateRange {
  if (range.preset === "custom") return range;
  if (range.preset === "all") return { preset: "all", from: null, to: null };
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
export function parseDateRange(raw: string | null, now = new Date()): DateRange {
  try {
    const value = JSON.parse(raw ?? "null");
    if (!value || !presets.includes(value.preset) || !validDate(value.from) || !validDate(value.to)) return defaultDateRange(now);
    return resolveDateRange({ preset: value.preset, from: value.from, to: value.to }, now);
  } catch { return defaultDateRange(now); }
}
