import type { BillingCycleStarts, Source } from "./types";

export interface CycleRange {
  /** Inclusive start, "YYYY-MM-DD". */
  from: string;
  /** Inclusive end, "YYYY-MM-DD". */
  to: string;
  /** Month containing the cycle start, "YYYY-MM". */
  month: string;
}

const p2 = (n: number) => String(n).padStart(2, "0");
const ymd = (d: Date) => `${d.getFullYear()}-${p2(d.getMonth() + 1)}-${p2(d.getDate())}`;

/** Day-of-month of the anchor; 1 when unset or invalid. */
export function cycleStartDay(cycles: BillingCycleStarts, source: Source): number {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(cycles[source] ?? "");
  if (!m) return 1;
  const month = Number(m[2]);
  const day = Number(m[3]);
  return month >= 1 && month <= 12 && day >= 1 && day <= 31 ? day : 1;
}

/** Cycle start in the given month (month0 may overflow), day clamped to month length. */
export function cycleStartIn(year: number, month0: number, day: number): string {
  const first = new Date(year, month0, 1);
  const last = new Date(first.getFullYear(), first.getMonth() + 1, 0).getDate();
  return ymd(new Date(first.getFullYear(), first.getMonth(), Math.min(day, last)));
}

function localDate(v: string | Date): Date | null {
  if (v instanceof Date) return isNaN(v.getTime()) ? null : v;
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(v);
  const d = m ? new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3])) : new Date(v);
  return isNaN(d.getTime()) ? null : d;
}

function rangeFromStart(year: number, month0: number, day: number): CycleRange {
  const from = cycleStartIn(year, month0, day);
  const next = cycleStartIn(year, month0 + 1, day).split("-").map(Number);
  return {
    from,
    to: ymd(new Date(next[0], next[1] - 1, next[2] - 1)),
    month: from.slice(0, 7),
  };
}

function rangeAtDate(d: Date, day: number): CycleRange {
  const key = ymd(d);
  const y = d.getFullYear();
  const m = d.getMonth();
  return key < cycleStartIn(y, m, day) ? rangeFromStart(y, m - 1, day) : rangeFromStart(y, m, day);
}

/** Cycle containing the given local date (or ISO timestamp, read in local time). */
export function cycleRangeAt(dateOrIso: string | Date, source: Source, cycles: BillingCycleStarts): CycleRange {
  const d = localDate(dateOrIso) ?? new Date();
  return rangeAtDate(d, cycleStartDay(cycles, source));
}

/** Cycle `offset` cycles from the current one (0 current, -1 previous). */
export function resolveCycleRange(source: Source, cycles: BillingCycleStarts, offset: number, now = new Date()): CycleRange {
  const day = cycleStartDay(cycles, source);
  const cur = rangeAtDate(now, day);
  const [y, m] = cur.month.split("-").map(Number);
  return rangeFromStart(y, m - 1 + offset, day);
}

/** Month label of the cycle containing the timestamp; null for unparsable input. */
export function cycleMonthKey(iso: string | null | undefined, source: Source, cycles: BillingCycleStarts): string | null {
  if (!iso) return null;
  const d = localDate(iso);
  return d ? rangeAtDate(d, cycleStartDay(cycles, source)).month : null;
}

/** Days in the cycle, inclusive. */
export function cycleLength(range: CycleRange): number {
  const [fy, fm, fd] = range.from.split("-").map(Number);
  const [ty, tm, td] = range.to.split("-").map(Number);
  return Math.round((Date.UTC(ty, tm - 1, td) - Date.UTC(fy, fm - 1, fd)) / 86400000) + 1;
}
