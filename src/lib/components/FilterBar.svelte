<script lang="ts">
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

<div class="toolbar">
  <select data-testid="source-filter" bind:value={filter.source} aria-label="Source filter">
    <option value="all">All sources</option>
    <option value="claude">Claude</option>
    <option value="codex">Codex</option>
    <option value="gemini">Gemini</option>
    <option value="antigravity">Antigravity</option>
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
  <button onclick={onreload} disabled={loading}>{loading ? "Loading…" : "Reload"}</button>
  <button data-testid="open-export" onclick={onexport} disabled={total === 0}>Export CSV</button>
</div>

