import { describe, expect, it } from "vitest";
import type { BillingCycleStarts, SessionDetail, SessionSummary, TokenUsage } from "../types";
import { keyOf } from "../filters";
import { breakdown, breakdownCosts, bucketKey, bucketRange, cumulativeCycleForecast, cumulativeForecast, monthlyHarnessSummary, stackedBy, timeSeries, tokenTypeSeries } from "./data";

const local = (y: number, m: number, d: number, h = 12) => new Date(y, m - 1, d, h).toISOString();
const usage = (o: Partial<TokenUsage> = {}): TokenUsage => ({
  input: 0,
  output: 0,
  cacheCreation: 0,
  cacheRead: 0,
  reasoning: 0,
  ...o,
});

function sess(id: string, startedAt: string | null, o: Partial<SessionSummary> = {}): SessionSummary {
  return {
    id,
    source: "claude",
    project: "/home/u/proj",
    filePath: `/f/${id}`,
    models: [],
    startedAt,
    endedAt: null,
    usage: usage({ input: 10 }),
    costUsd: 1,
    unpricedModels: [],
    turnCount: 1,
    subagentCount: 0,
    logDeleted: false,
    transcripts: [],
    ...o,
  };
}

describe("bucketKey", () => {
  it("day and month at edges", () => {
    expect(bucketKey(local(2024, 12, 31, 23), "day")).toBe("2024-12-31");
    expect(bucketKey(local(2025, 1, 1, 0), "day")).toBe("2025-01-01");
    expect(bucketKey(local(2024, 2, 29), "month")).toBe("2024-02");
    expect(bucketKey(local(2025, 1, 1, 0), "month")).toBe("2025-01");
  });
  it("week is Monday, across year boundary", () => {
    // 2025-01-01 is a Wednesday -> Monday 2024-12-30
    expect(bucketKey(local(2025, 1, 1), "week")).toBe("2024-12-30");
    expect(bucketKey(local(2024, 12, 30), "week")).toBe("2024-12-30");
    // Sunday 2025-01-05 still in that week
    expect(bucketKey(local(2025, 1, 5, 23), "week")).toBe("2024-12-30");
    expect(bucketKey(local(2025, 1, 6), "week")).toBe("2025-01-06");
  });
  it("invalid -> null", () => {
    expect(bucketKey("nope", "day")).toBeNull();
  });
});

describe("bucketRange", () => {
  it("fills gaps", () => {
    expect(bucketRange("2024-12-30", "2025-01-02", "day")).toEqual([
      "2024-12-30",
      "2024-12-31",
      "2025-01-01",
      "2025-01-02",
    ]);
    expect(bucketRange("2024-11", "2025-02", "month")).toEqual(["2024-11", "2024-12", "2025-01", "2025-02"]);
    expect(bucketRange("2024-12-23", "2025-01-06", "week")).toEqual(["2024-12-23", "2024-12-30", "2025-01-06"]);
  });
});

describe("timeSeries", () => {
  it("gap fills, skips null start, ignores null cost", () => {
    const ss = [
      sess("a", local(2025, 3, 1), { usage: usage({ input: 5, output: 5 }), costUsd: 2 }),
      sess("b", local(2025, 3, 4), { usage: usage({ cacheRead: 7, reasoning: 99 }), costUsd: null }),
      sess("c", null),
    ];
    const r = timeSeries(ss, "day");
    expect(r.buckets).toEqual(["2025-03-01", "2025-03-02", "2025-03-03", "2025-03-04"]);
    expect(r.tokens).toEqual([10, 0, 0, 7]);
    expect(r.cost).toEqual([2, 0, 0, 0]);
    expect(r.skipped).toBe(1);
  });
  it("empty", () => {
    expect(timeSeries([], "day").buckets).toEqual([]);
  });
});

describe("cumulativeForecast", () => {
  const now = new Date(2026, 11, 4, 12);
  const range = { preset: "custom" as const, from: "2026-12-04", to: "2026-12-12" };
  const today = sess("today", local(2026, 12, 4), { usage: usage({ input: 100 }), costUsd: 10 });
  const history = [
    sess("week4", local(2026, 11, 7), { usage: usage({ input: 4 }), costUsd: 0.4 }),
    sess("week3", local(2026, 11, 14), { usage: usage({ input: 8 }), costUsd: 0.8 }),
    sess("week2", local(2026, 11, 21), { usage: usage({ input: 12 }), costUsd: 1.2 }),
    sess("week1", local(2026, 11, 28), { source: "codex", usage: usage({ input: 16 }), costUsd: 1.6 }),
    today,
  ];

  it("uses matching weekdays and recursively includes earlier forecasts", () => {
    const result = cumulativeForecast([today], history, "day", range, now);
    expect(result.buckets[0]).toBe("2026-12-04");
    expect(result.buckets.at(-1)).toBe("2026-12-12");
    expect(result.tokensActual[0]).toBe(100);
    const firstSaturday = result.buckets.indexOf("2026-12-05");
    const secondSaturday = result.buckets.indexOf("2026-12-12");
    expect(result.tokensForecast[firstSaturday]).toBeCloseTo(110);
    expect(result.tokensForecast[secondSaturday]).toBeCloseTo(121.5);
    expect(result.costActual[0]).toBe(10);
    expect(result.costForecast[firstSaturday]).toBeCloseTo(11);
    expect(result.costForecast[secondSaturday]).toBeCloseTo(12.15);
  });

  it("keeps running totals within the selected range", () => {
    const earlier = sess("earlier", local(2026, 12, 1), { usage: usage({ input: 500 }), costUsd: 50 });
    const selected = [sess("first", local(2026, 12, 2), { usage: usage({ input: 20 }), costUsd: 2 }), today];
    const result = cumulativeForecast(selected, [earlier, ...selected], "day", { ...range, from: "2026-12-02", to: "2026-12-04" }, now);
    expect(result.tokensActual).toEqual([20, 20, 120]);
    expect(result.costActual).toEqual([2, 2, 12]);
    expect(result.tokensForecast.every((value) => value === null)).toBe(true);
  });

  it("counts missing historical days as zero when history covers them", () => {
    const sparse = [history[0], history[3], today];
    const result = cumulativeForecast([today], sparse, "day", { ...range, to: "2026-12-05" }, now);
    expect(result.tokensForecast.at(-1)).toBeCloseTo(105);
    expect(result.costForecast.at(-1)).toBeCloseTo(10.5);
  });

  it("preserves cumulative actual and forecast endpoints for weekly and monthly buckets", () => {
    for (const bucket of ["week", "month"] as const) {
      const result = cumulativeForecast([today], history, bucket, range, now);
      expect(result.tokensActual.filter((value) => value !== null).at(-1)).toBe(100);
      expect(result.tokensForecast.filter((value) => value !== null).at(-1)).toBeCloseTo(121.5);
      expect(result.costActual.filter((value) => value !== null).at(-1)).toBe(10);
      expect(result.costForecast.filter((value) => value !== null).at(-1)).toBeCloseTo(12.15);
    }
  });

  it("month bucket groups each harness by billing-cycle month", () => {
    const now2 = new Date(2026, 11, 10, 12);
    const hist = [
      sess("a", local(2026, 10, 5), { usage: usage({ input: 1 }), costUsd: 1 }),
      sess("b", local(2026, 10, 20), { usage: usage({ input: 10 }), costUsd: 10 }),
      sess("c", local(2026, 11, 20), { usage: usage({ input: 100 }), costUsd: 100 }),
      sess("d", local(2026, 10, 5), { source: "codex", usage: usage({ input: 1000 }), costUsd: 0 }),
    ];
    const r2 = { preset: "custom" as const, from: "2026-10-01", to: "2026-12-10" };
    const cycles = { claude: "2026-10-09" };
    const out = cumulativeForecast(hist, hist, "month", r2, now2, cycles);
    // claude: Oct label = 10-09..11-08 (10 at 10-20), Nov label = 11-09..12-08, Dec label = 12-09..12-10; codex calendar months
    expect(out.buckets).toEqual(["2026-09", "2026-10", "2026-11", "2026-12"]);
    expect(out.tokensActual).toEqual([1, 1011 + 0, 1111, 1111]);
    expect(out.tokensForecast.every((v) => v === null)).toBe(true);
    const early = cumulativeForecast(hist, hist, "month", r2, new Date(2026, 10, 15, 12), cycles);
    expect(early.tokensActual.map((v) => v !== null)).toEqual([true, true, false, false]);
    expect(early.tokensForecast.map((v) => v !== null)).toEqual([false, true, true, true]);
    const calendar = cumulativeForecast(hist, hist, "month", r2, now2);
    expect(cumulativeForecast(hist, hist, "month", r2, now2, {})).toEqual(calendar);
  });

  it("includes future-dated actual usage only once", () => {
    const future = sess("future", local(2026, 12, 5), { usage: usage({ input: 30 }), costUsd: 3 });
    const result = cumulativeForecast([today, future], [...history, future], "day", { ...range, to: "2026-12-05" }, now);
    expect(result.tokensForecast.at(-1)).toBe(130);
    expect(result.costForecast.at(-1)).toBe(13);
  });
});

describe("monthlyHarnessSummary", () => {
  it("returns six months across a year boundary with totals and placeholders", () => {
    const rows = monthlyHarnessSummary([
      sess("a", local(2027, 1, 1), { usage: usage({ input: 20, cacheRead: 5 }), costUsd: 4 }),
      sess("b", local(2027, 1, 2), { usage: usage({ output: 7 }), costUsd: null }),
      sess("d", local(2027, 1, 4), { source: "codex", usage: usage({ input: 8 }), costUsd: 2 }),
      sess("c", local(2026, 12, 30), { source: "codex", costUsd: null }),
      sess("before-window", local(2026, 7, 31), { costUsd: 999 }),
      sess("future", local(2027, 2, 1), { costUsd: 999 }),
      sess("undated", null),
    ], new Date(2027, 0, 15, 12));
    expect(rows).toEqual([
      { month: "2027-01", tokens: 40, cost: 6, harnesses: [
        { harness: "Claude", tokens: 32, cost: 4 },
        { harness: "Codex", tokens: 8, cost: 2 },
      ] },
      { month: "2026-12", tokens: 10, cost: 0, harnesses: [{ harness: "Codex", tokens: 10, cost: 0 }] },
      ...["2026-11", "2026-10", "2026-09", "2026-08"].map((month) => ({
        month, tokens: null, cost: null, harnesses: [],
      })),
    ]);
  });

  it("returns one empty row for each of the last six months with no data", () => {
    const rows = monthlyHarnessSummary([], new Date(2027, 0, 15, 12));
    expect(rows.map((row) => row.month)).toEqual(["2027-01", "2026-12", "2026-11", "2026-10", "2026-09", "2026-08"]);
    expect(rows.every((row) => row.harnesses.length === 0 && row.tokens === null && row.cost === null)).toBe(true);
  });
});

describe("tokenTypeSeries", () => {
  it("has four series, no reasoning", () => {
    const r = tokenTypeSeries(
      [sess("a", local(2025, 3, 1), { usage: usage({ input: 1, output: 2, cacheCreation: 3, cacheRead: 4, reasoning: 9 }) })],
      "month",
    );
    expect(r.series.map((s) => s.name)).toEqual(["Input", "Output", "Cache creation", "Cache read"]);
    expect(r.series.map((s) => s.data[0])).toEqual([1, 2, 3, 4]);
  });
});

describe("model split", () => {
  it("splits one transcript with two models exactly", () => {
    const s = sess("a", local(2025, 3, 1), { usage: usage({ input: 30 }), costUsd: 3 });
    const detail: SessionDetail = {
      summary: s,
      turns: [
        { timestamp: null, model: "m1", usage: usage({ input: 10 }), costUsd: 1, transcript: 0 },
        { timestamp: null, model: "m2", usage: usage({ input: 15, output: 5 }), costUsd: null, transcript: 0 },
        { timestamp: null, model: "m1", usage: usage({ input: 5 }), costUsd: 2, transcript: 0 },
      ],
    };
    const details = new Map([[keyOf(s), detail]]);
    expect(breakdown([s], "model", "tokens", details)).toEqual([
      { name: "m2", value: 20 },
      { name: "m1", value: 15 },
    ]);
    expect(breakdown([s], "model", "cost", details)).toEqual([{ name: "m1", value: 3 }]);
    const st = stackedBy([s], "day", "model", "tokens", details);
    expect(st.series).toEqual([
      { name: "m2", data: [20] },
      { name: "m1", data: [15] },
    ]);
  });
});

describe("breakdown", () => {
  it("includes known costs for visible slices and combines remaining projects into Other", () => {
    const sessions = Array.from({ length: 12 }, (_, i) => sess(`cost-${i}`, local(2026, 12, 1), {
      project: `/x/p${i}`, usage: usage({ input: 100 - i }), costUsd: i === 11 ? null : i,
    }));
    const slices = breakdown(sessions, "project", "tokens");
    const costs = breakdownCosts(sessions, "project", slices);
    expect(costs.get("p3")).toBe(3);
    expect(costs.get("Other")).toBe(10);
  });
  it("top 10 + Other, projects by name, includes null start", () => {
    const ss = Array.from({ length: 12 }, (_, i) =>
      sess(`s${i}`, i === 0 ? null : local(2025, 3, 1), {
        project: `/x/p${i}`,
        usage: usage({ input: 100 - i }),
      }),
    );
    const r = breakdown(ss, "project", "tokens");
    expect(r).toHaveLength(11);
    expect(r[0]).toEqual({ name: "p0", value: 100 });
    expect(r[10]).toEqual({ name: "Other", value: 90 + 89 });
  });
  it("source labels", () => {
    const r = breakdown([sess("a", null), sess("b", null, { source: "codex" })], "source", "tokens");
    expect(r.map((x) => x.name).sort()).toEqual(["Claude", "Codex"]);
  });
  it("antigravity label", () => {
    const r = breakdown([sess("a", null, { source: "antigravity" })], "source", "tokens");
    expect(r.map((x) => x.name)).toEqual(["Antigravity"]);
  });
});

describe("billing cycle grouping", () => {
  const cycles: BillingCycleStarts = { claude: "2026-10-09" };
  const edge = [
    sess("a", local(2026, 11, 8), { usage: usage({ input: 5 }) }),
    sess("b", local(2026, 11, 9), { usage: usage({ input: 7 }) }),
    sess("c", local(2026, 11, 8), { source: "codex", usage: usage({ input: 11 }) }),
  ];

  it("bucketKey month uses cycle only with source and cycles", () => {
    expect(bucketKey(local(2026, 11, 8), "month", "claude", cycles)).toBe("2026-10");
    expect(bucketKey(local(2026, 11, 8), "month", "codex", cycles)).toBe("2026-11");
    expect(bucketKey(local(2026, 11, 8), "month")).toBe("2026-11");
    expect(bucketKey(local(2026, 11, 8), "day", "claude", cycles)).toBe("2026-11-08");
  });

  it("monthly summary buckets by cycle and keeps placeholders", () => {
    const rows = monthlyHarnessSummary(edge, new Date(2026, 10, 15, 12), cycles);
    expect(rows.map((r) => r.month)).toEqual(["2026-11", "2026-10", "2026-09", "2026-08", "2026-07", "2026-06"]);
    expect(rows[0]).toMatchObject({ tokens: 18, harnesses: [{ harness: "Claude", tokens: 7 }, { harness: "Codex", tokens: 11 }] });
    expect(rows[1]).toMatchObject({ tokens: 5, harnesses: [{ harness: "Claude", tokens: 5 }] });
    expect(rows[2]).toEqual({ month: "2026-09", tokens: null, cost: null, harnesses: [] });
  });

  it("timeSeries and stackedBy use cycle month keys", () => {
    const ts = timeSeries(edge, "month", cycles);
    expect(ts.buckets).toEqual(["2026-10", "2026-11"]);
    expect(ts.tokens).toEqual([5, 18]);
    const st = stackedBy(edge, "month", "source", "tokens", undefined, cycles);
    expect(st.buckets).toEqual(["2026-10", "2026-11"]);
    expect(st.series.find((x) => x.name === "Claude")!.data).toEqual([5, 7]);
    expect(tokenTypeSeries(edge, "month", cycles).series[0].data).toEqual([5, 18]);
  });
});

describe("cumulativeCycleForecast", () => {
  const now = new Date(2026, 11, 10, 12);
  // claude cycle 2026-12-09..2027-01-08 (31 days), codex cycle 2026-11-11..2026-12-10 (30 days)
  const cycles: BillingCycleStarts = { claude: "2026-01-09", codex: "2026-01-11" };
  const history = [
    sess("c1", local(2026, 12, 9), { usage: usage({ input: 10 }), costUsd: 1 }),
    sess("c2", local(2026, 12, 10), { usage: usage({ input: 20 }), costUsd: 2 }),
    sess("x1", local(2026, 11, 11), { source: "codex", usage: usage({ input: 1 }), costUsd: 0.1 }),
    sess("x2", local(2026, 11, 20), { source: "codex", usage: usage({ input: 2 }), costUsd: 0.2 }),
  ];

  it("shares a Day axis sized by the longest cycle and carries shorter ones", () => {
    const r = cumulativeCycleForecast(history, cycles, 0, now);
    expect(r.buckets).toHaveLength(31);
    expect(r.buckets[0]).toBe("Day 1");
    expect(r.buckets[30]).toBe("Day 31");
    expect(r.tokensActual.slice(0, 3)).toEqual([11, 31, null]);
    expect(r.tokensForecast.slice(0, 4)).toEqual([null, 31, 41, 51]);
    expect(r.tokensForecast[8]).toBe(101);
    expect(r.tokensForecast[9]).toBe(113);
    expect(r.tokensForecast[29]).toBe(30 + 10 * 28 + 3);
    expect(r.tokensForecast[30]).toBe(30 + 10 * 29 + 3);
    expect(r.costActual.slice(0, 2)).toEqual([1.1, 3.1]);
  });

  it("previous cycle is all actual", () => {
    const prev = [
      sess("p1", local(2026, 11, 15), { usage: usage({ input: 4 }) }),
      sess("p2", local(2026, 10, 20), { source: "codex", usage: usage({ input: 1 }) }),
    ];
    const r = cumulativeCycleForecast([...history, ...prev], cycles, -1, now);
    expect(r.buckets).toHaveLength(31);
    expect(r.tokensActual.every((v) => v !== null)).toBe(true);
    expect(r.tokensForecast.every((v) => v === null)).toBe(true);
    expect(r.tokensActual[0]).toBe(0);
    expect(r.tokensActual[30]).toBe(5);
  });

  it("ignores harnesses without sessions and returns empty for no history", () => {
    const r = cumulativeCycleForecast(history.slice(0, 2), { claude: "2026-01-11", codex: "2026-01-09" }, 0, now);
    expect(r.buckets).toHaveLength(30);
    expect(cumulativeCycleForecast([], cycles, 0, now).buckets).toEqual([]);
  });
});
