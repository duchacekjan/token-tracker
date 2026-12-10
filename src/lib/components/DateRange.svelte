<script lang="ts">
  import { tick } from "svelte";
  import { resolveDateRange, type DateRange, type DatePreset } from "../dateRange";
  import DateInput from "./DateInput.svelte";
  import DateRangeMonth from "./DateRangeMonth.svelte";

  import type { BillingCycleStarts } from "../types";

  interface Props { range: DateRange; onchange: (range: DateRange) => void; cyclePresets?: boolean; cycles?: BillingCycleStarts }
  let { range, onchange, cyclePresets = false, cycles = {} }: Props = $props();
  const allPresets: { value: DatePreset; label: string }[] = [
    { value: "all", label: "All dates" },
    { value: "today", label: "Today" },
    { value: "yesterday", label: "Yesterday" },
    { value: "this-week", label: "This week" },
    { value: "last-week", label: "Last week" },
    { value: "this-month", label: "This month" },
    { value: "last-month", label: "Last month" },
    { value: "this-cycle", label: "This billing cycle" },
    { value: "last-cycle", label: "Last billing cycle" },
    { value: "custom", label: "Custom" },
  ];
  const presets = $derived(allPresets.filter((p) => cyclePresets || (p.value !== "this-cycle" && p.value !== "last-cycle")));
  let open = $state(false);
  let draftPreset = $state<DatePreset>("all");
  let from = $state<string | null>(null);
  let to = $state<string | null>(null);
  let selectingEnd = $state(false);
  let month = $state(new Date());
  let trigger: HTMLButtonElement;
  let popup = $state<HTMLDivElement>();
  let top = $state(0);
  let left = $state(0);

  const monthStart = (date: Date) => new Date(date.getFullYear(), date.getMonth(), 1);
  const monthOffset = (date: Date, offset: number) => new Date(date.getFullYear(), date.getMonth() + offset, 1);
  const monthLabel = (date: Date) => date.toLocaleDateString(undefined, { month: "long", year: "numeric" });
  const formatDate = (date: string) => new Date(`${date}T00:00:00`).toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" });
  function summary(start: string | null, end: string | null) {
    if (start && end) return `${formatDate(start)} – ${formatDate(end)}`;
    if (start) return `From ${formatDate(start)}`;
    if (end) return `Until ${formatDate(end)}`;
    return "Select dates";
  }
  function positionPopup() {
    if (!trigger || !popup) return;
    const rect = trigger.getBoundingClientRect();
    const width = popup.offsetWidth;
    const height = popup.offsetHeight;
    left = Math.max(8, Math.min(rect.left, window.innerWidth - width - 8));
    const below = rect.bottom + 6;
    top = below + height <= window.innerHeight - 8 ? below : Math.max(8, rect.top - height - 6);
  }
  async function showPopup() {
    draftPreset = range.preset;
    from = range.from;
    to = range.to;
    selectingEnd = false;
    month = monthStart(range.from ? new Date(`${range.from}T00:00:00`) : range.to ? new Date(`${range.to}T00:00:00`) : new Date());
    open = true;
    await tick();
    positionPopup();
  }
  function closePopup(restoreFocus = false) {
    open = false;
    if (restoreFocus) trigger?.focus();
  }
  function choosePreset(preset: DatePreset) {
    draftPreset = preset;
    if (preset === "custom") {
      selectingEnd = false;
      return;
    }
    onchange(resolveDateRange({ preset, from: null, to: null }, new Date(), cycles));
    closePopup(true);
  }
  function selectDate(date: string) {
    if (!selectingEnd) {
      from = date;
      to = null;
      selectingEnd = true;
    } else {
      if (from && date < from) {
        to = from;
        from = date;
      } else {
        to = date;
      }
      selectingEnd = false;
    }
  }
  function editBound(bound: "from" | "to", value: string) {
    if (bound === "from") from = value || null;
    else to = value || null;
    draftPreset = "custom";
    selectingEnd = false;
    if (value) month = monthStart(new Date(`${value}T00:00:00`));
  }
  function apply() {
    onchange({ preset: "custom", from, to });
    closePopup(true);
  }
  $effect(() => {
    if (!open) return;
    const handlePointer = (event: PointerEvent) => {
      if (!popup?.contains(event.target as Node) && !trigger?.contains(event.target as Node)) closePopup();
    };
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        closePopup(true);
      }
    };
    const reposition = () => positionPopup();
    window.addEventListener("pointerdown", handlePointer);
    window.addEventListener("keydown", handleKey);
    window.addEventListener("resize", reposition);
    window.addEventListener("scroll", reposition, true);
    return () => {
      window.removeEventListener("pointerdown", handlePointer);
      window.removeEventListener("keydown", handleKey);
      window.removeEventListener("resize", reposition);
      window.removeEventListener("scroll", reposition, true);
    };
  });
</script>

<button class="date-trigger" data-testid="date-preset" aria-label="Date range" aria-haspopup="dialog" aria-expanded={open} bind:this={trigger} onclick={() => open ? closePopup() : showPopup()}>
  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="5" width="18" height="16" rx="2"/><path d="M7 3v4M17 3v4M3 10h18"/></svg>
  <span>{range.preset === "custom" ? summary(range.from, range.to) : presets.find((preset) => preset.value === range.preset)?.label}</span>
  <svg class="chevron" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>
</button>

{#if open}
  <div class="date-popup" role="dialog" aria-label="Choose date range" bind:this={popup} style:top="{top}px" style:left="{left}px">
    <div class="preset-list" aria-label="Date range presets">
      {#each presets as preset}
        <button class:active={draftPreset === preset.value} aria-pressed={draftPreset === preset.value} onclick={() => choosePreset(preset.value)}>{preset.label}</button>
      {/each}
    </div>
    <div class="calendar-area">
      <div class="date-fields">
        <label><span>From</span><DateInput label="From date" value={from ?? ""} max={to ?? undefined} onchange={(v) => editBound("from", v)} /></label>
        <label><span>To</span><DateInput label="To date" value={to ?? ""} min={from ?? undefined} onchange={(v) => editBound("to", v)} /></label>
      </div>
      <div class="calendars">
        <section class="calendar" aria-label={monthLabel(month)}>
          <div class="month-heading">
            <button class="month-nav" aria-label="Previous month" disabled={draftPreset !== "custom"} onclick={() => month = monthOffset(month, -1)}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m15 5-7 7 7 7"/></svg></button>
            <strong>{monthLabel(month)}</strong><span class="nav-placeholder"></span>
          </div>
          <DateRangeMonth {month} {from} {to} disabled={draftPreset !== "custom"} onselect={selectDate}/>
        </section>
        <section class="calendar" aria-label={monthLabel(monthOffset(month, 1))}>
          <div class="month-heading">
            <span class="nav-placeholder"></span><strong>{monthLabel(monthOffset(month, 1))}</strong>
            <button class="month-nav" aria-label="Next month" disabled={draftPreset !== "custom"} onclick={() => month = monthOffset(month, 1)}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m9 5 7 7-7 7"/></svg></button>
          </div>
          <DateRangeMonth month={monthOffset(month, 1)} {from} {to} disabled={draftPreset !== "custom"} onselect={selectDate}/>
        </section>
      </div>
      <div class="popup-footer">
        <span>{summary(from, to)}</span>
        <div class="footer-actions"><button onclick={() => closePopup(true)}>Cancel</button><button class="primary" disabled={draftPreset !== "custom" || selectingEnd || (!from && !to)} onclick={apply}>Apply</button></div>
      </div>
    </div>
  </div>
{/if}

<style>
  .date-trigger { display: inline-flex; align-items: center; gap: 8px; min-width: 154px; text-align: left; white-space: nowrap; }
  .date-trigger svg { width: 16px; height: 16px; flex: none; }
  .date-trigger .chevron { margin-left: auto; }
  .date-popup { position: fixed; z-index: 100; display: flex; width: min(720px, calc(100vw - 16px)); max-height: calc(100vh - 16px); overflow: auto; padding: 12px; background: var(--surface); color: var(--text); border: 1px solid var(--border); border-radius: 9px; box-shadow: 0 12px 30px #0004; }
  .preset-list { width: 145px; flex: none; display: flex; flex-direction: column; gap: 2px; padding-right: 12px; border-right: 1px solid var(--border); }
  .date-popup .preset-list button { width: 100%; height: auto; min-height: 32px; border: 0; background: transparent; text-align: left; padding: 6px 10px; }
  .date-popup .preset-list button:hover { background: var(--surface-2); }
  .date-popup .preset-list button.active { background: var(--accent); color: var(--accent-text); }
  .calendar-area { min-width: 0; flex: 1; padding-left: 16px; }
  .date-fields { display: flex; flex-wrap: wrap; gap: 8px 16px; margin-bottom: 12px; }
  .date-fields label { display: flex; align-items: center; gap: 8px; color: var(--muted); }
  .calendars { display: flex; gap: 16px; }
  .calendar { min-width: 0; flex: 1; }
  .month-heading { display: flex; align-items: center; justify-content: space-between; gap: 4px; height: 32px; margin-bottom: 8px; text-align: center; }
  .month-heading strong { white-space: nowrap; }
  .date-popup .month-nav, .nav-placeholder { flex: 0 0 28px; width: 28px; height: 28px; }
  .date-popup .month-nav { display: grid; place-items: center; padding: 4px; border: 0; background: transparent; }
  .month-nav svg { width: 16px; height: 16px; }
  .popup-footer { display: flex; align-items: center; gap: 10px; justify-content: space-between; margin-top: 12px; padding-top: 12px; border-top: 1px solid var(--border); }
  .popup-footer > span { color: var(--muted); }
  .footer-actions { display: flex; gap: 8px; }
  .date-popup .footer-actions button { height: 32px; }
  @media (max-width: 650px) {
    .date-popup { flex-direction: column; }
    .preset-list { width: auto; flex-direction: row; flex-wrap: wrap; padding: 0 0 10px; margin-bottom: 10px; border-right: 0; border-bottom: 1px solid var(--border); }
    .date-popup .preset-list button { width: auto; }
    .calendar-area { padding-left: 0; }
  }
  @media (max-width: 460px) {
    .calendars { flex-direction: column; }
    .popup-footer { flex-wrap: wrap; }
  }
</style>
