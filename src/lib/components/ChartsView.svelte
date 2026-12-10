<script lang="ts">
  import { onMount } from "svelte";
  import type { SessionDetail, SessionSummary } from "../types";
  import type { DateRange } from "../dateRange";
  import { keyOf } from "../filters";
  import { getSessionsDetail } from "../api";
  import { fmtCompact, fmtInt, fmtUsd } from "../format";
  import {
    breakdown,
    forecastByHarness,
    monthlyHarnessSummary,
    timeSeries,
    type Bucket,
    type Dim,
    type Metric,
  } from "../charts/data";
  import { colorFor, onThemeChange, readTheme } from "../charts/theme";
  import type { EChartsOption } from "../charts/echarts";
  import EChart from "./EChart.svelte";

  interface Props {
    sessions: SessionSummary[];
    dateRange: DateRange;
  }
  let { sessions, dateRange }: Props = $props();

  let bucket = $state<Bucket>("day");
  let metric = $state<Metric>("tokens");
  let pieDim = $state<Dim>("source");

  let themeTick = $state(0);
  onMount(() => onThemeChange(() => themeTick++));

  // ---- model detail cache ----
  const cache = new Map<string, SessionDetail>();
  // signature of the summary each cached detail was fetched for; mismatch => refetch
  const sigs = new Map<string, string>();
  const sigOf = (s: SessionSummary) => `${s.endedAt}|${s.turnCount}`;
  let cacheVer = $state(0);
  let loading = $state(false);
  let loadError = $state<string | null>(null);

  const needModels = $derived(pieDim === "model");

  $effect(() => {
    if (!needModels) {
      loading = false;
      return;
    }
    const missing = sessions.filter((s) => sigs.get(keyOf(s)) !== sigOf(s));
    if (missing.length === 0) {
      loading = false;
      return;
    }
    let cancelled = false;
    loading = true;
    loadError = null;
    (async () => {
      try {
        const CHUNK = 100;
        for (let i = 0; i < missing.length; i += CHUNK) {
          const chunk = missing.slice(i, i + CHUNK);
          const keys = chunk.map((s) => ({ source: s.source, id: s.id }));
          const res = await getSessionsDetail(keys);
          const want = new Map(chunk.map((s) => [keyOf(s), sigOf(s)]));
          for (const d of res) {
            const k = keyOf(d.summary);
            cache.set(k, d);
            sigs.set(k, want.get(k) ?? sigOf(d.summary));
          }
          if (cancelled) return;
          cacheVer++;
        }
      } catch (e) {
        if (!cancelled) loadError = String(e);
      } finally {
        if (!cancelled) loading = false;
      }
    })();
    return () => {
      cancelled = true;
    };
  });

  const modelsReady = $derived(!needModels || (!loading && loadError == null));

  // ---- formatting ----
  const fmtVal = (m: Metric) => (m === "cost" ? (v: number) => fmtUsd(v) : (v: number) => fmtInt(v));
  const fmtAxis = (m: Metric) => (m === "cost" ? (v: number) => fmtUsd(v) : (v: number) => fmtCompact(v));

  // ---- data ----
  const stacked = $derived(forecastByHarness(sessions, bucket, metric, dateRange));
  const monthly = $derived(monthlyHarnessSummary(sessions));
  const timeData = $derived(timeSeries(sessions, bucket));
  const pie = $derived.by(() => {
    cacheVer;
    return breakdown(sessions, pieDim, metric, cache);
  });
  const skipped = $derived(stacked.skipped);

  // ---- options ----
  function baseAxes(buckets: string[], th: ReturnType<typeof readTheme>) {
    return {
      grid: { left: 8, right: 12, top: 36, bottom: 8, containLabel: true },
      xAxis: {
        type: "category" as const,
        data: buckets,
        axisLine: { lineStyle: { color: th.border } },
        axisLabel: { color: th.muted },
      },
      legend: { top: 0, textStyle: { color: th.muted }, type: "scroll" as const },
    };
  }
  const tooltipBase = (th: ReturnType<typeof readTheme>) => ({
    backgroundColor: th.surface,
    borderColor: th.border,
    textStyle: { color: th.text },
  });
  const yAxis = (th: ReturnType<typeof readTheme>, m: Metric, opts: object = {}) => ({
    type: "value" as const,
    axisLabel: { color: th.muted, formatter: fmtAxis(m) },
    splitLine: { lineStyle: { color: th.border } },
    ...opts,
  });

  const optA = $derived.by((): EChartsOption => {
    themeTick;
    const th = readTheme();
    const hasForecast = stacked.series.some((s) => s.estimate.some((value) => value > 0));
    const other: Metric = metric === "tokens" ? "cost" : "tokens";
    const otherValues = other === "tokens" ? timeData.tokens : timeData.cost;
    const otherByBucket = new Map(timeData.buckets.map((key, i) => [key, otherValues[i]]));
    return {
      ...baseAxes(stacked.buckets, th),
      tooltip: { ...tooltipBase(th), trigger: "axis", valueFormatter: (v: any) => fmtVal(metric)(Number(v)) },
      yAxis: [yAxis(th, metric), yAxis(th, other, { splitLine: { show: false } })],
      series: [...stacked.series.flatMap((s, i) => {
        const color = colorFor(th, s.name, i);
        const actual = {
          name: s.name,
          type: "bar" as const,
          stack: "usage",
          data: s.actual,
          itemStyle: { color },
        };
        if (!hasForecast) return [actual];
        return [actual, {
          name: `${s.name} estimate`,
          type: "bar" as const,
          stack: "usage",
          data: s.estimate,
          itemStyle: { color, opacity: 0.4, decal: { symbol: "rect", dashArrayX: [1, 0], dashArrayY: [2, 4], rotation: -0.5 } },
        }];
      }), {
        name: other === "tokens" ? "Tokens" : "Cost (USD)",
        type: "line",
        yAxisIndex: 1,
        data: stacked.buckets.map((key) => otherByBucket.get(key) ?? null),
        showSymbol: stacked.buckets.length < 60,
        tooltip: { valueFormatter: fmtVal(other) },
      }],
    };
  });

  const optB = $derived.by((): EChartsOption => {
    themeTick;
    const th = readTheme();
    const total = pie.reduce((a, p) => a + p.value, 0);
    return {
      tooltip: {
        ...tooltipBase(th),
        trigger: "item",
        formatter: (p: any) =>
          `${p.marker}${p.name}<br/><b>${fmtVal(metric)(p.value)}</b> (${total ? ((p.value / total) * 100).toFixed(1) : "0"}%)`,
      },
      legend: { type: "scroll", orient: "vertical", right: 0, top: 8, textStyle: { color: th.muted } },
      series: [
        {
          type: "pie",
          radius: ["40%", "70%"],
          center: ["38%", "50%"],
          label: { show: false },
          itemStyle: { borderColor: th.surface, borderWidth: 2 },
          data: pie.map((p, i) => ({
            name: p.name,
            value: p.value,
            itemStyle: { color: colorFor(th, p.name, i) },
          })),
        },
      ],
    };
  });
</script>

<div class="charts">
  <div class="controls">
    <label>
      Bucket
      <select bind:value={bucket}>
        <option value="day">Day</option>
        <option value="week">Week</option>
        <option value="month">Month</option>
      </select>
    </label>
    <label>
      Metric
      <select bind:value={metric}>
        <option value="tokens">Tokens</option>
        <option value="cost">USD</option>
      </select>
    </label>
    <label>
      Pie by
      <select bind:value={pieDim}>
        <option value="source">Harness</option>
        <option value="model">Model</option>
        <option value="project">Project</option>
      </select>
    </label>
    {#if skipped > 0}
      <span class="note">{skipped} sessions without start time not shown</span>
    {/if}
  </div>

  {#if sessions.length === 0}
    <div class="state">No sessions match the filters.</div>
  {:else}
    <div class="grid">
      <section class="card wide">
        <h3>{metric === "tokens" ? "Tokens" : "Cost"} over time</h3>
        <EChart option={optA} />
      </section>
      <section class="card">
        <h3>{metric === "tokens" ? "Tokens" : "Cost"} by {pieDim === "source" ? "harness" : pieDim}</h3>
        {#if pieDim === "model" && !modelsReady}
          <div class="state">{loadError ? `Failed to load turns: ${loadError}` : "Loading turns…"}</div>
        {:else}
          <EChart option={optB} />
        {/if}
      </section>
      <section class="card">
        <h3>Monthly harness summary</h3>
        <div class="table-wrap">
          <table>
            <thead><tr><th>Month</th><th>Harness</th><th>Tokens</th><th>Cost</th></tr></thead>
            <tbody>
              {#each monthly as row (`${row.month}:${row.harness}`)}
                <tr>
                  <td>{row.month}</td><td>{row.harness}</td><td>{fmtInt(row.tokens)}</td>
                  <td>{row.priced ? fmtUsd(row.cost) : "—"}{row.unpriced && row.priced ? " + unpriced" : ""}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </section>
    </div>
  {/if}
</div>

<style>
  .charts {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding-top: 12px;
  }
  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
  }
  .controls label {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--muted);
  }
  .note {
    color: var(--warn);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }
  @media (max-width: 900px) {
    .grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .card {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 10px 12px;
    min-width: 0;
  }
  .wide {
    grid-column: 1 / -1;
  }
  .card h3 {
    margin: 0 0 6px;
    font-size: 13px;
    font-weight: 600;
  }
  .table-wrap { overflow-x: auto; }
  table { width: 100%; border-collapse: collapse; text-align: left; }
  th, td { padding: 8px; border-bottom: 1px solid var(--border); white-space: nowrap; }
  th { color: var(--muted); font-weight: 600; }
  .state {
    padding: 24px;
    text-align: center;
    color: var(--muted);
  }
</style>
