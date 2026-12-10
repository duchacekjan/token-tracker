import type { BillingCycleStarts, SessionDetail, SessionSummary, Source } from "../types";
import { cycleLength, cycleMonthKey, resolveCycleRange } from "../billingCycle";
import { SOURCE_LABEL } from "../sourceLabels";
import { keyOf } from "../filters";
import { projectName, totalTokens } from "../format";
import type { DateRange } from "../dateRange";

export type Bucket = "day" | "week" | "month";
export type Metric = "tokens" | "cost";
export type Dim = "source" | "model" | "project";

export const TOP_N = 10;
export const OTHER = "Other";

const p2 = (n: number) => String(n).padStart(2, "0");
const ymd = (d: Date) => `${d.getFullYear()}-${p2(d.getMonth() + 1)}-${p2(d.getDate())}`;

/** Bucket key in local time; null for unparsable input. */
export function bucketKey(iso: string, b: Bucket, source?: Source, cycles?: BillingCycleStarts): string | null {
  const d = new Date(iso);
  if (isNaN(d.getTime())) return null;
  if (b === "month" && source && cycles) return cycleMonthKey(iso, source, cycles);
  if (b === "month") return `${d.getFullYear()}-${p2(d.getMonth() + 1)}`;
  if (b === "week") {
    const back = (d.getDay() + 6) % 7; // Monday = 0
    return ymd(new Date(d.getFullYear(), d.getMonth(), d.getDate() - back));
  }
  return ymd(d);
}

function parseKey(key: string): Date {
  const [y, m, d] = key.split("-").map(Number);
  return new Date(y, m - 1, d ?? 1);
}

/** Continuous list of bucket keys from min to max inclusive (keys from bucketKey). */
export function bucketRange(min: string, max: string, b: Bucket): string[] {
  const out: string[] = [];
  if (min > max) return out;
  const start = parseKey(min);
  let i = 0;
  for (;;) {
    const d =
      b === "month"
        ? new Date(start.getFullYear(), start.getMonth() + i, 1)
        : new Date(start.getFullYear(), start.getMonth(), start.getDate() + i * (b === "week" ? 7 : 1));
    const k = b === "month" ? `${d.getFullYear()}-${p2(d.getMonth() + 1)}` : ymd(d);
    if (k > max) break;
    out.push(k);
    i++;
  }
  return out;
}

interface Keyed {
  key: string;
  s: SessionSummary;
}

function keyedSessions(sessions: SessionSummary[], b: Bucket, cycles?: BillingCycleStarts): { items: Keyed[]; skipped: number } {
  const items: Keyed[] = [];
  let skipped = 0;
  for (const s of sessions) {
    const key = s.startedAt ? bucketKey(s.startedAt, b, s.source, cycles) : null;
    if (key == null) skipped++;
    else items.push({ key, s });
  }
  return { items, skipped };
}

function bucketsOf(items: Keyed[], b: Bucket): string[] {
  if (items.length === 0) return [];
  let min = items[0].key;
  let max = min;
  for (const { key } of items) {
    if (key < min) min = key;
    if (key > max) max = key;
  }
  return bucketRange(min, max, b);
}

export interface TimeSeries {
  buckets: string[];
  tokens: number[];
  cost: number[];
  skipped: number;
}

export function timeSeries(sessions: SessionSummary[], b: Bucket, cycles?: BillingCycleStarts): TimeSeries {
  const { items, skipped } = keyedSessions(sessions, b, cycles);
  const buckets = bucketsOf(items, b);
  const idx = new Map(buckets.map((k, i) => [k, i]));
  const tokens = buckets.map(() => 0);
  const cost = buckets.map(() => 0);
  for (const { key, s } of items) {
    const i = idx.get(key)!;
    tokens[i] += totalTokens(s.usage);
    if (s.costUsd != null) cost[i] += s.costUsd;
  }
  return { buckets, tokens, cost, skipped };
}

export interface NamedSeries {
  name: string;
  data: number[];
}

export interface TokenTypeSeries {
  buckets: string[];
  series: NamedSeries[];
  skipped: number;
}

export function tokenTypeSeries(sessions: SessionSummary[], b: Bucket, cycles?: BillingCycleStarts): TokenTypeSeries {
  const { items, skipped } = keyedSessions(sessions, b, cycles);
  const buckets = bucketsOf(items, b);
  const idx = new Map(buckets.map((k, i) => [k, i]));
  const mk = (name: string): NamedSeries => ({ name, data: buckets.map(() => 0) });
  const input = mk("Input");
  const output = mk("Output");
  const cacheCreation = mk("Cache creation");
  const cacheRead = mk("Cache read");
  for (const { key, s } of items) {
    const i = idx.get(key)!;
    input.data[i] += s.usage.input;
    output.data[i] += s.usage.output;
    cacheCreation.data[i] += s.usage.cacheCreation;
    cacheRead.data[i] += s.usage.cacheRead;
  }
  return { buckets, series: [input, output, cacheCreation, cacheRead], skipped };
}

export type Details = Map<string, SessionDetail>;

/** Value contributions of one session split by dim: [name, value][]. Empty when detail missing for model dim. */
function contributions(
  s: SessionSummary,
  dim: Dim,
  metric: Metric,
  details: Details | undefined,
): [string, number][] {
  if (dim === "source") {
    const v = metric === "tokens" ? totalTokens(s.usage) : (s.costUsd ?? 0);
    return [[SOURCE_LABEL[s.source], v]];
  }
  if (dim === "project") {
    const v = metric === "tokens" ? totalTokens(s.usage) : (s.costUsd ?? 0);
    return [[projectName(s.project), v]];
  }
  const d = details?.get(keyOf(s));
  if (!d) return [];
  const acc = new Map<string, number>();
  for (const t of d.turns) {
    const v = metric === "tokens" ? totalTokens(t.usage) : (t.costUsd ?? 0);
    acc.set(t.model, (acc.get(t.model) ?? 0) + v);
  }
  return [...acc];
}

export interface StackedSeries {
  buckets: string[];
  series: NamedSeries[];
  skipped: number;
}

export function stackedBy(
  sessions: SessionSummary[],
  b: Bucket,
  dim: "source" | "model",
  metric: Metric,
  details?: Details,
  cycles?: BillingCycleStarts,
): StackedSeries {
  const { items, skipped } = keyedSessions(sessions, b, cycles);
  const buckets = bucketsOf(items, b);
  const idx = new Map(buckets.map((k, i) => [k, i]));
  const byName = new Map<string, number[]>();
  for (const { key, s } of items) {
    const i = idx.get(key)!;
    for (const [name, v] of contributions(s, dim, metric, details)) {
      let arr = byName.get(name);
      if (!arr) byName.set(name, (arr = buckets.map(() => 0)));
      arr[i] += v;
    }
  }
  let series: NamedSeries[] = [...byName].map(([name, data]) => ({ name, data }));
  const sum = (a: number[]) => a.reduce((x, y) => x + y, 0);
  series.sort((a, b2) => sum(b2.data) - sum(a.data) || a.name.localeCompare(b2.name));
  if (series.length > TOP_N) {
    const rest = series.slice(TOP_N);
    const other = buckets.map((_, i) => rest.reduce((x, r) => x + r.data[i], 0));
    series = [...series.slice(0, TOP_N), { name: OTHER, data: other }];
  }
  return { buckets, series, skipped };
}

interface DailyUsage {
  tokens: number;
  cost: number;
}

function shift(day: string, days: number): string {
  const date = parseKey(day);
  date.setDate(date.getDate() + days);
  return ymd(date);
}

/** Forecast for days after today up to end: mean of same weekday at -7..-28 days, rolling estimates forward. */
function forecastDaily(
  daily: Map<string, DailyUsage>, firstHistory: string | null, today: string, end: string,
): Map<string, DailyUsage> {
  const future = new Map<string, DailyUsage>();
  const observed = (day: string): DailyUsage | null => {
    if (day > today) return future.get(day) ?? null;
    if (day === today || !firstHistory || day < firstHistory) return null;
    return daily.get(day) ?? { tokens: 0, cost: 0 };
  };
  for (let day = shift(today, 1); day <= end; day = shift(day, 1)) {
    const existing = daily.get(day);
    if (existing) {
      future.set(day, existing);
      continue;
    }
    let samples = [7, 14, 21, 28].map((days) => observed(shift(day, -days))).filter((v): v is DailyUsage => v !== null);
    if (!samples.length) {
      samples = Array.from({ length: 28 }, (_, i) => observed(shift(day, -i - 1))).filter((v): v is DailyUsage => v !== null);
    }
    future.set(day, samples.length ? {
      tokens: samples.reduce((sum, v) => sum + v.tokens, 0) / samples.length,
      cost: samples.reduce((sum, v) => sum + v.cost, 0) / samples.length,
    } : { tokens: 0, cost: 0 });
  }
  return future;
}

type CumulativeResult = {
  buckets: string[];
  tokensActual: (number | null)[];
  tokensForecast: (number | null)[];
  costActual: (number | null)[];
  costForecast: (number | null)[];
  skipped: number;
};

/** Monthly points per billing-cycle month label: each harness's cumulative at its last day of that month, summed. */
function cycleMonthBuckets(
  history: SessionSummary[], cycles: BillingCycleStarts, start: string, end: string, today: string, result: CumulativeResult,
): CumulativeResult {
  const bySource = new Map<Source, { daily: Map<string, DailyUsage>; first: string }>();
  for (const session of history) {
    const day = session.startedAt ? bucketKey(session.startedAt, "day") : null;
    if (!day) continue;
    let entry = bySource.get(session.source);
    if (!entry) bySource.set(session.source, (entry = { daily: new Map(), first: day }));
    if (day < entry.first) entry.first = day;
    const value = entry.daily.get(day) ?? { tokens: 0, cost: 0 };
    value.tokens += totalTokens(session.usage);
    value.cost += session.costUsd ?? 0;
    entry.daily.set(day, value);
  }
  // Per harness: cumulative at the last range day of each cycle month label.
  const lines = [...bySource].map(([source, { daily, first }]) => {
    const future = forecastDaily(daily, first, today, end);
    const points = new Map<string, { tokens: number; cost: number; day: string }>();
    let tokens = 0;
    let cost = 0;
    for (let day = start; day <= end; day = shift(day, 1)) {
      const value = day > today ? future.get(day) : daily.get(day);
      tokens += value?.tokens ?? 0;
      cost += value?.cost ?? 0;
      points.set(cycleMonthKey(day, source, cycles)!, { tokens, cost, day });
    }
    return points;
  });
  const labels = [...new Set(lines.flatMap((points) => [...points.keys()]))].sort();
  const rows = labels.map((label) => {
    let tokens = 0;
    let cost = 0;
    let last = start;
    for (const points of lines) {
      // Harness without this label carries its latest earlier point.
      let point = points.get(label);
      if (!point) {
        for (const [key, value] of points) if (key < label) point = value;
      }
      if (!point) continue;
      tokens += point.tokens;
      cost += point.cost;
      if (point.day > last) last = point.day;
    }
    return { label, tokens, cost, forecast: last > today };
  });
  rows.forEach((row, i) => {
    const bridge = !row.forecast && rows[i + 1]?.forecast === true;
    result.buckets.push(row.label);
    result.tokensActual.push(row.forecast ? null : row.tokens);
    result.costActual.push(row.forecast ? null : row.cost);
    result.tokensForecast.push(row.forecast || bridge ? row.tokens : null);
    result.costForecast.push(row.forecast || bridge ? row.cost : null);
  });
  return result;
}

/** Cumulative selected-range usage, forecasting future days from matching weekdays. */
export function cumulativeForecast(
  sessions: SessionSummary[], history: SessionSummary[], b: Bucket, range: DateRange, now = new Date(), cycles?: BillingCycleStarts,
): {
  buckets: string[];
  tokensActual: (number | null)[];
  tokensForecast: (number | null)[];
  costActual: (number | null)[];
  costForecast: (number | null)[];
  skipped: number;
} {
  const today = ymd(now);
  const daily = new Map<string, DailyUsage>();
  let firstHistory: string | null = null;
  for (const session of history) {
    const day = session.startedAt ? bucketKey(session.startedAt, "day") : null;
    if (!day) continue;
    if (!firstHistory || day < firstHistory) firstHistory = day;
    const value = daily.get(day) ?? { tokens: 0, cost: 0 };
    value.tokens += totalTokens(session.usage);
    value.cost += session.costUsd ?? 0;
    daily.set(day, value);
  }
  const skipped = keyedSessions(sessions, b, cycles).skipped;
  const start = range.from ?? firstHistory;
  const result = { buckets: [] as string[], tokensActual: [] as (number | null)[], tokensForecast: [] as (number | null)[], costActual: [] as (number | null)[], costForecast: [] as (number | null)[], skipped };
  if (!start) return result;
  const lastSession = sessions.reduce<string | null>((last, session) => {
    const day = session.startedAt ? bucketKey(session.startedAt, "day") : null;
    return day && (!last || day > last) ? day : last;
  }, null);
  const end = range.to ?? (lastSession && lastSession > today ? lastSession : today);
  if (end < start) return result;

  if (b === "month" && cycles && Object.values(cycles).some(Boolean)) {
    return cycleMonthBuckets(history, cycles, start, end, today, result);
  }
  const future = forecastDaily(daily, firstHistory, today, end);

  let tokens = 0;
  let cost = 0;
  for (let day = start; day <= end; day = shift(day, 1)) {
    const forecast = day > today;
    const value = forecast ? future.get(day) : daily.get(day);
    tokens += value?.tokens ?? 0;
    cost += value?.cost ?? 0;
    const next = shift(day, 1);
    const bucket = bucketKey(`${day}T12:00:00`, b);
    const nextBucket = bucketKey(`${next}T12:00:00`, b);
    if (day !== start && day !== today && day !== end && bucket === nextBucket) continue;
    result.buckets.push(day);
    result.tokensActual.push(forecast ? null : tokens);
    result.costActual.push(forecast ? null : cost);
    result.tokensForecast.push(forecast || (day === today && day < end) ? tokens : null);
    result.costForecast.push(forecast || (day === today && day < end) ? cost : null);
  }
  return result;
}

/** Cumulative usage per billing cycle summed over harnesses, on a shared "Day 1".."Day N" axis. */
export function cumulativeCycleForecast(
  history: SessionSummary[], cycles: BillingCycleStarts, offset: number, now = new Date(),
): ReturnType<typeof cumulativeForecast> {
  const today = ymd(now);
  const result = { buckets: [] as string[], tokensActual: [] as (number | null)[], tokensForecast: [] as (number | null)[], costActual: [] as (number | null)[], costForecast: [] as (number | null)[], skipped: 0 };
  const bySource = new Map<Source, SessionSummary[]>();
  for (const session of history) {
    if (!session.startedAt || !bucketKey(session.startedAt, "day")) {
      result.skipped++;
      continue;
    }
    const list = bySource.get(session.source);
    if (list) list.push(session);
    else bySource.set(session.source, [session]);
  }
  const lines = [...bySource].map(([source, list]) => {
    const daily = new Map<string, DailyUsage>();
    let firstHistory: string | null = null;
    for (const session of list) {
      const day = bucketKey(session.startedAt!, "day")!;
      if (!firstHistory || day < firstHistory) firstHistory = day;
      const value = daily.get(day) ?? { tokens: 0, cost: 0 };
      value.tokens += totalTokens(session.usage);
      value.cost += session.costUsd ?? 0;
      daily.set(day, value);
    }
    const range = resolveCycleRange(source, cycles, offset, now);
    const length = cycleLength(range);
    const future = forecastDaily(daily, firstHistory, today, range.to);
    const days: string[] = [];
    const tokens: number[] = [];
    const cost: number[] = [];
    let t = 0;
    let c = 0;
    for (let i = 0; i < length; i++) {
      const day = shift(range.from, i);
      const value = day > today ? future.get(day) : daily.get(day);
      t += value?.tokens ?? 0;
      c += value?.cost ?? 0;
      days.push(day);
      tokens.push(t);
      cost.push(c);
    }
    return { days, tokens, cost };
  });
  if (!lines.length) return result;
  const n = Math.max(...lines.map((l) => l.days.length));
  let firstForecast = n;
  for (let i = 0; i < n && firstForecast === n; i++) {
    if (lines.some((l) => l.days[Math.min(i, l.days.length - 1)] > today)) firstForecast = i;
  }
  for (let i = 0; i < n; i++) {
    const at = (key: "tokens" | "cost") => lines.reduce((sum, l) => sum + l[key][Math.min(i, l.days.length - 1)], 0);
    const tokens = at("tokens");
    const cost = at("cost");
    const forecast = i >= firstForecast;
    const bridge = i === firstForecast - 1 && firstForecast < n;
    result.buckets.push(`Day ${i + 1}`);
    result.tokensActual.push(forecast ? null : tokens);
    result.costActual.push(forecast ? null : cost);
    result.tokensForecast.push(forecast || bridge ? tokens : null);
    result.costForecast.push(forecast || bridge ? cost : null);
  }
  return result;
}

export function monthlyHarnessSummary(sessions: SessionSummary[], now = new Date(), cycles: BillingCycleStarts = {}) {
  const months = Array.from({ length: 6 }, (_, index) => {
    const date = new Date(now.getFullYear(), now.getMonth() - index, 1);
    return `${date.getFullYear()}-${p2(date.getMonth() + 1)}`;
  });
  const selectedMonths = new Set(months);
  const rows = new Map<string, Map<string, { harness: string; tokens: number; cost: number }>>();
  for (const session of sessions) {
    const month = session.startedAt ? cycleMonthKey(session.startedAt, session.source, cycles) : null;
    if (!month || !selectedMonths.has(month)) continue;
    const harness = SOURCE_LABEL[session.source];
    let monthRows = rows.get(month);
    if (!monthRows) {
      monthRows = new Map();
      rows.set(month, monthRows);
    }
    let row = monthRows.get(harness);
    if (!row) {
      row = { harness, tokens: 0, cost: 0 };
      monthRows.set(harness, row);
    }
    row.tokens += totalTokens(session.usage);
    row.cost += session.costUsd ?? 0;
  }
  return months.map((month) => {
    const harnesses = [...(rows.get(month)?.values() ?? [])].sort((a, b) => a.harness.localeCompare(b.harness));
    return {
      month,
      tokens: harnesses.length ? harnesses.reduce((sum, row) => sum + row.tokens, 0) : null,
      cost: harnesses.length ? harnesses.reduce((sum, row) => sum + row.cost, 0) : null,
      harnesses,
    };
  });
}

export interface Slice {
  name: string;
  value: number;
}

export function breakdown(
  sessions: SessionSummary[],
  dim: Dim,
  metric: Metric,
  details?: Details,
): Slice[] {
  const acc = new Map<string, number>();
  for (const s of sessions) {
    for (const [name, v] of contributions(s, dim, metric, details)) {
      acc.set(name, (acc.get(name) ?? 0) + v);
    }
  }
  const all = [...acc]
    .map(([name, value]) => ({ name, value }))
    .filter((x) => x.value > 0)
    .sort((a, b) => b.value - a.value || a.name.localeCompare(b.name));
  if (all.length <= TOP_N) return all;
  const rest = all.slice(TOP_N).reduce((x, r) => x + r.value, 0);
  return [...all.slice(0, TOP_N), { name: OTHER, value: rest }];
}

/** Known costs grouped into the same slices as the displayed breakdown. */
export function breakdownCosts(
  sessions: SessionSummary[], dim: Dim, slices: Slice[], details?: Details,
): Map<string, number> {
  const names = new Set(slices.map((slice) => slice.name));
  const costs = new Map<string, number>();
  for (const session of sessions) {
    for (const [name, value] of contributions(session, dim, "cost", details)) {
      const slice = names.has(name) ? name : OTHER;
      if (names.has(slice)) costs.set(slice, (costs.get(slice) ?? 0) + value);
    }
  }
  return costs;
}
