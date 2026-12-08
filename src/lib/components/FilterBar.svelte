<script lang="ts">
  import { SOURCE_LABEL } from "../sourceLabels";
  import type { SessionFilter } from "../types";
  import type { DateRange } from "../dateRange";
  import DateRangePicker from "./DateRange.svelte";

  interface Props {
    filter: SessionFilter;
    matched: number;
    total: number;
    loading: boolean;
    onreload: () => void;
    onexport: () => void;
    range: DateRange;
    onrangechange: (range: DateRange) => void;
  }
  let { filter = $bindable(), matched, total, loading, onreload, onexport, range, onrangechange }: Props = $props();
</script>

<div class="toolbar dashboard-toolbar">
  <select data-testid="source-filter" bind:value={filter.source} aria-label="Source filter">
    <option value="all">All sources</option>
    <option value="claude">{SOURCE_LABEL.claude}</option>
    <option value="codex">{SOURCE_LABEL.codex}</option>
    <option value="gemini">{SOURCE_LABEL.gemini}</option>
    <option value="antigravity">{SOURCE_LABEL.antigravity}</option>
  </select>
  <input
    class="grow"
    data-testid="search-filter"
    type="search"
    placeholder="Search project, session id, model, worker…"
    aria-label="Search sessions"
    bind:value={filter.search}
  />
  <DateRangePicker {range} onchange={onrangechange} />
  <span class="count" data-testid="session-count">{matched} of {total} sessions</span>
  <button
    class="dashboard-icon-button"
    onclick={onreload}
    disabled={loading}
    aria-label="Reload"
    title={loading ? "Loading…" : "Reload"}
  >
    <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" width="16" height="16">
      <g>
        <path d="M18.5 12a6.5 6.5 0 0 0-11-4.6L6 9" />
        <path d="M6 6v3h3" />
      </g>
      <g transform="rotate(180 12 12)">
        <path d="M18.5 12a6.5 6.5 0 0 0-11-4.6L6 9" />
        <path d="M6 6v3h3" />
      </g>
    </svg>
  </button>
  <button
    class="dashboard-icon-button"
    data-testid="open-export"
    onclick={onexport}
    disabled={total === 0}
    aria-label="Export CSV"
    title="Export CSV"
  >
    <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" width="16" height="16">
      <path d="M12 3v12m-4-4 4 4 4-4" />
      <path d="M5 16v3a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-3" />
    </svg>
  </button>
</div>

