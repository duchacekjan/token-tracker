<script lang="ts">
  import type { SessionSummary } from "../types";
  import { keyOf, trLabel } from "../filters";
  import { SOURCE_LABEL } from "../sourceLabels";
  import type { Source } from "../types";
  import {
    durationMs,
    fmtCompact,
    fmtTableDateTime,
    fmtDuration,
    fmtInt,
    fmtUsd,
    sessionTotal,
    totalTokens,
  } from "../format";

  interface Props {
    sessions: SessionSummary[];
    totalCount: number;
    loading: boolean;
    error: string | null;
    onopen: (s: SessionSummary) => void;
  }
  let { sessions, totalCount, loading, error, onopen }: Props = $props();

  type SortKey =
    | "source"
    | "models"
    | "startedAt"
    | "duration"
    | "total"
    | "cost";

  let sortKey = $state<SortKey>("startedAt");
  let sortDir = $state<"asc" | "desc">("desc");
  let page = $state(1);
  let pageSize = $state(20);
  let totalHovered = $state(false);
  let totalFocused = $state(false);
  let tooltipLeft = $state(8);
  let tooltipBottom = $state(8);

  function positionTooltip(row: HTMLTableRowElement) {
    const bounds = row.getBoundingClientRect();
    const width = Math.min(352, window.innerWidth - 16);
    tooltipLeft = Math.max(8, Math.min(bounds.left, window.innerWidth - width - 8));
    tooltipBottom = Math.max(8, window.innerHeight - bounds.top + 6);
  }

  let expanded = $state<Record<string, boolean>>({});
  const LOG_DELETED_TIP = "Original log file was removed; data kept in local database";

  const columns: { key: SortKey; label: string; num?: boolean }[] = [
    { key: "source", label: "Source" },
    { key: "startedAt", label: "Started" },
    { key: "duration", label: "Duration", num: true },
    { key: "models", label: "Model" },
    { key: "total", label: "Total tokens", num: true },
    { key: "cost", label: "Cost USD", num: true },
  ];

  function sortValue(s: SessionSummary, k: SortKey): string | number | null {
    switch (k) {
      case "source":
        return s.source;
      case "models":
        return s.models.join(", ").toLowerCase();
      case "startedAt":
        return s.startedAt ? new Date(s.startedAt).getTime() : null;
      case "duration":
        return durationMs(s.startedAt, s.endedAt);
      case "total":
        return sessionTotal(s);
      case "cost":
        return s.costUsd;
    }
  }

  function setSort(k: SortKey) {
    if (sortKey === k) {
      sortDir = sortDir === "asc" ? "desc" : "asc";
    } else {
      sortKey = k;
      sortDir = k === "source" || k === "models" ? "asc" : "desc";
    }
  }

  const sorted = $derived.by(() => {
    const dir = sortDir === "asc" ? 1 : -1;
    return [...sessions].sort((a, b) => {
      const va = sortValue(a, sortKey);
      const vb = sortValue(b, sortKey);
      if (va == null && vb == null) return 0;
      if (va == null) return 1; // nulls always last
      if (vb == null) return -1;
      if (va < vb) return -dir;
      if (va > vb) return dir;
      return 0;
    });
  });

  const totals = $derived.by(() => {
    const t = { input: 0, output: 0, cacheCreation: 0, cacheRead: 0, cost: 0, unpriced: 0, partial: 0 };
    for (const s of sessions) {
      t.input += s.usage.input;
      t.output += s.usage.output;
      t.cacheCreation += s.usage.cacheCreation;
      t.cacheRead += s.usage.cacheRead;
      t.cost += s.costUsd ?? 0;
      if (s.costUsd == null) t.unpriced++;
      else if (s.unpricedModels.length > 0) t.partial++;
    }
    return t;
  });

  const pageCount = $derived(Math.max(1, Math.ceil(sorted.length / pageSize)));
  $effect(() => {
    if (page > pageCount) page = pageCount;
  });
  const currentPage = $derived(Math.min(page, pageCount));
  const pageSessions = $derived(sorted.slice((currentPage - 1) * pageSize, currentPage * pageSize));
  const harnesses = $derived.by(() => {
    const groups = new Map<Source, { source: Source; tokens: number; cost: number; priced: number }>();
    for (const s of sessions) {
      const group = groups.get(s.source) ?? { source: s.source, tokens: 0, cost: 0, priced: 0 };
      group.tokens += sessionTotal(s);
      if (s.costUsd != null) { group.cost += s.costUsd; group.priced++; }
      groups.set(s.source, group);
    }
    const total = [...groups.values()].reduce((sum, group) => sum + group.tokens, 0);
    return [...groups.values()].map(group => {
      const share = total ? group.tokens / total * 100 : 0;
      return { ...group, share };
    });
  });
</script>

{#if error}
  <div class="state error">Failed to load sessions: {error}</div>
{:else if loading && totalCount === 0}
  <div class="state">Loading sessions…</div>
{:else if totalCount === 0}
  <div class="state">No sessions found. Add extra directories in Settings if your logs live elsewhere.</div>
{:else}
  <div class="table-wrap">
    <table>
      <thead>
        <tr>
          {#each columns as c (c.key)}
            <th
              class="sortable"
              class:num={c.num}
              aria-sort={sortKey === c.key ? (sortDir === "asc" ? "ascending" : "descending") : "none"}
              onclick={() => setSort(c.key)}
            >
              {c.label}{sortKey === c.key ? (sortDir === "asc" ? " ▲" : " ▼") : ""}
            </th>
          {/each}
        </tr>
      </thead>
      <tbody>
        {#each pageSessions as s (keyOf(s))}
          {@const open = !!expanded[keyOf(s)]}
          <tr
            data-testid="session-row"
            class="clickable"
            tabindex="0"
            onclick={() => onopen(s)}
            onkeydown={(e) => e.key === "Enter" && onopen(s)}
          >
            <td class="nowrap">
              {#if s.subagentCount > 0}
                <button
                  class="chevron"
                  aria-label={open ? "Collapse workers" : "Expand workers"}
                  aria-expanded={open}
                  onclick={(e) => {
                    e.stopPropagation();
                    expanded[keyOf(s)] = !open;
                  }}
                  onkeydown={(e) => e.stopPropagation()}>{open ? "▾" : "▸"}</button
                >
              {:else}
                <span class="chevron-gap"></span>
              {/if}
              <span class="badge {s.source}">{SOURCE_LABEL[s.source]}</span>
              {#if s.subagentCount > 0}
                <span class="badge workers" title="{s.subagentCount} subagent transcripts">+{s.subagentCount} workers</span>
              {/if}
              {#if s.logDeleted}
                <span class="badge muted-badge" title={LOG_DELETED_TIP}>log deleted</span>
              {/if}
            </td>
            <td>{fmtTableDateTime(s.startedAt)}</td>
            <td class="num">{fmtDuration(durationMs(s.startedAt, s.endedAt))}</td>
            <td class="ellipsis" title={s.models.join(", ")}>{s.models.join(", ") || "—"}</td>
            <td class="num" title={fmtInt(sessionTotal(s))}>{fmtCompact(sessionTotal(s))}</td>
            <td class="num">
              {#if s.costUsd == null}
                <span title="No price for {s.unpricedModels.join(', ') || s.models.join(', ')}">—</span>
              {:else}
                {fmtUsd(s.costUsd)}
                {#if s.unpricedModels.length > 0}
                  <span class="badge warn" title="No price for {s.unpricedModels.join(', ')}">partial</span>
                {/if}
              {/if}
            </td>
          </tr>
          {#if open}
            {#each s.transcripts as t, ti (ti)}
              <tr class="sub">
                <td class="sub-label">
                  <span class="badge {s.source}">{SOURCE_LABEL[s.source]}</span>
                  <span class="indent" title={t.filePath}>{trLabel(t)}</span>
                  {#if t.isSubagent && t.agentType}
                    <span class="tag">{t.agentType}</span>
                  {/if}
                  {#if t.logDeleted}
                    <span class="badge muted-badge" title={LOG_DELETED_TIP}>log deleted</span>
                  {/if}
                </td>
                <td>{fmtTableDateTime(t.startedAt)}</td>
                <td class="num">{fmtDuration(durationMs(t.startedAt, t.endedAt))}</td>
                <td class="ellipsis" title={t.models.join(", ")}>{t.models.join(", ") || "—"}</td>
                <td class="num" title={fmtInt(totalTokens(t.usage))}>{fmtCompact(totalTokens(t.usage))}</td>
                <td class="num">
                  {#if t.costUsd == null}
                    <span title="No price for {t.unpricedModels.join(', ') || t.models.join(', ')}">—</span>
                  {:else}
                    {fmtUsd(t.costUsd)}
                    {#if t.unpricedModels.length > 0}
                      <span class="badge warn" title="No price for {t.unpricedModels.join(', ')}">partial</span>
                    {/if}
                  {/if}
                </td>
              </tr>
            {/each}
          {/if}
        {:else}
          <tr><td data-testid="no-matches" colspan={columns.length} class="state">No sessions match the filters.</td></tr>
        {/each}
        <tr class="table-spacer" aria-hidden="true"><td colspan={columns.length}></td></tr>
      </tbody>
      <tfoot>
        <tr
          class="total-row"
          tabindex="0"
          aria-describedby="harness-tooltip"
          onmouseenter={(event) => { totalHovered = true; positionTooltip(event.currentTarget); }}
          onmouseleave={() => (totalHovered = false)}
          onfocus={(event) => { totalFocused = true; positionTooltip(event.currentTarget); }}
          onblur={() => (totalFocused = false)}
        >
          <td colspan="4">Total ({sessions.length} sessions)</td>
          <td class="num" title={fmtInt(totals.input + totals.output + totals.cacheCreation + totals.cacheRead)}>
            {fmtCompact(totals.input + totals.output + totals.cacheCreation + totals.cacheRead)}
          </td>
          <td class="num">
            {fmtUsd(totals.cost)}
            {#if totals.unpriced > 0 || totals.partial > 0}
              <span
                class="badge warn"
                title="Fully unpriced sessions ({totals.unpriced}) are excluded from the total. Partially priced sessions ({totals.partial}) contribute only their priced turns."
                >+{[
                  totals.unpriced > 0 ? `${totals.unpriced} unpriced` : '',
                  totals.partial > 0 ? `${totals.partial} partial` : ''
                ]
                  .filter(Boolean)
                  .join(', ')}</span
              >
            {/if}
          </td>
        </tr>
      </tfoot>
    </table>
  </div>
  <div data-testid="harness-tooltip" class="harness-tooltip" class:visible={totalHovered || totalFocused} id="harness-tooltip" role="tooltip" style:left="{tooltipLeft}px" style:bottom="{tooltipBottom}px">
    <strong>By harness</strong>
    <div class="harness-rows">
      {#each harnesses as h (h.source)}
        <div data-testid="harness-{h.source}" class="harness-line"><span class="share">{h.share.toFixed(1)}%</span><span class="dot" style:background="var(--{h.source})"></span><span class="harness-name">{SOURCE_LABEL[h.source]}</span><span class="amount">{fmtCompact(h.tokens)}</span><span class="amount">{fmtUsd(h.priced ? h.cost : null)}</span></div>
      {:else}
        <div>No matching sessions</div>
      {/each}
    </div>
  </div>
  <nav class="pagination" aria-label="Session pages">
    <label>Rows per page <select bind:value={pageSize} onchange={() => (page = 1)} aria-label="Rows per page">
      {#each [10, 20, 25, 50, 100] as size}<option value={size}>{size}</option>{/each}
    </select></label>
    <button class="icon" title="Previous page" aria-label="Previous page" disabled={currentPage === 1} onclick={() => page--}>‹</button>
    <span>Page {currentPage} of {pageCount}</span>
    <button class="icon" title="Next page" aria-label="Next page" disabled={currentPage === pageCount} onclick={() => page++}>›</button>
  </nav>
{/if}

<style>
  .table-wrap { flex: 1; min-height: 0; }
  .table-wrap table { height: 100%; }
  .table-wrap tfoot td { box-shadow: 0 2px 0 var(--surface-2); }
  .table-spacer { height: 100%; }
  .table-spacer td { border: 0; padding: 0; }
  .pagination {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 0.75rem;
    padding-top: 0.75rem;
  }
  .pagination select, .pagination > button { height: 32px; }
  .total-row { cursor: help; }
  .harness-tooltip { display: none; position: fixed; z-index: 10; width: 22rem; max-width: calc(100vw - 16px); max-height: calc(100vh - 16px); overflow: auto; box-sizing: border-box; padding: 0.65rem; background: var(--surface); border: 1px solid var(--border); border-radius: 0.4rem; box-shadow: 0 3px 12px #0003; font-size: 0.8rem; }
  .harness-tooltip.visible { display: block; }
  .harness-rows { display: grid; grid-template-columns: max-content 0.6rem minmax(0, 1fr) max-content max-content; align-items: center; column-gap: 0.4rem; row-gap: 0.3rem; margin-top: 0.3rem; }
  .harness-line { display: contents; }
  .share { text-align: left; font-variant-numeric: tabular-nums; }
  .harness-name { text-align: left; }
  .amount { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .dot { width: 0.6rem; height: 0.6rem; border-radius: 50%; flex: none; }
  @media (max-width: 480px) { .pagination { flex-wrap: wrap; } }
</style>
