<script lang="ts">
  import { resolveDateRange, type DateRange, type DatePreset } from "../dateRange";
  interface Props { range: DateRange; onchange: (range: DateRange) => void }
  let { range, onchange }: Props = $props();
  function selectPreset(preset: DatePreset) {
    onchange(resolveDateRange({ preset, from: preset === "custom" ? range.from : null, to: preset === "custom" ? range.to : null }));
  }
</script>

<div class="date-range" role="group" aria-label="Date range filters">
  <select data-testid="date-preset" aria-label="Date range" value={range.preset} onchange={(e) => selectPreset(e.currentTarget.value as DatePreset)}>
    <option value="all">All dates</option>
    <option value="today">Today</option>
    <option value="yesterday">Yesterday</option>
    <option value="this-week">This week</option>
    <option value="last-week">Last week</option>
    <option value="this-month">This month</option>
    <option value="last-month">Last month</option>
    <option value="custom">Custom</option>
  </select>
  {#if range.preset === "custom"}
    <label class="date">From <input data-testid="date-from" type="date" value={range.from ?? ""} max={range.to ?? undefined} oninput={(e) => onchange({ ...range, from: e.currentTarget.value || null })} /></label>
    <label class="date">To <input data-testid="date-to" type="date" value={range.to ?? ""} min={range.from ?? undefined} oninput={(e) => onchange({ ...range, to: e.currentTarget.value || null })} /></label>
  {/if}
  <button data-testid="clear-dates" onclick={() => selectPreset("all")} disabled={range.preset === "all"}>Clear dates</button>
</div>

<style>
  .date-range { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .date { display: inline-flex; align-items: center; gap: 4px; color: var(--muted); }
</style>
