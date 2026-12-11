<script lang="ts">
  import { tick } from "svelte";
  import DateRangeMonth from "./DateRangeMonth.svelte";

  interface Props {
    value: string;
    onchange: (value: string) => void;
    min?: string;
    max?: string;
    label: string;
    placeholder?: string;
    disabled?: boolean;
  }
  let { value, onchange, min, max, label, placeholder = "Select date", disabled = false }: Props = $props();

  let open = $state(false);
  let month = $state(new Date());
  let trigger: HTMLButtonElement;
  let popup = $state<HTMLDivElement>();
  let top = $state(0);
  let left = $state(0);

  const parse = (date: string) => new Date(`${date}T00:00:00`);
  const monthStart = (date: Date) => new Date(date.getFullYear(), date.getMonth(), 1);
  const monthOffset = (date: Date, offset: number) => new Date(date.getFullYear(), date.getMonth() + offset, 1);
  const monthLabel = (date: Date) => date.toLocaleDateString(undefined, { month: "long", year: "numeric" });
  const formatDate = (date: string) => parse(date).toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" });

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
    month = monthStart(value ? parse(value) : new Date());
    open = true;
    await tick();
    positionPopup();
    popup?.focus();
  }
  function closePopup(restoreFocus = false) {
    open = false;
    if (restoreFocus) trigger?.focus();
  }
  function select(date: string) {
    onchange(date);
    closePopup(true);
  }
  function handleKey(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    closePopup(true);
  }
  $effect(() => {
    if (!open) return;
    const handlePointer = (event: PointerEvent) => {
      if (!popup?.contains(event.target as Node) && !trigger?.contains(event.target as Node)) closePopup();
    };
    const reposition = () => positionPopup();
    window.addEventListener("pointerdown", handlePointer);
    window.addEventListener("resize", reposition);
    window.addEventListener("scroll", reposition, true);
    return () => {
      window.removeEventListener("pointerdown", handlePointer);
      window.removeEventListener("resize", reposition);
      window.removeEventListener("scroll", reposition, true);
    };
  });
</script>

<button type="button" class="date-field" aria-label={label} aria-haspopup="dialog" aria-expanded={open} {disabled} bind:this={trigger} onclick={() => open ? closePopup() : showPopup()}>
  <span class:placeholder={!value}>{value ? formatDate(value) : placeholder}</span>
  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="5" width="18" height="16" rx="2"/><path d="M7 3v4M17 3v4M3 10h18"/></svg>
</button>

{#if open}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div class="date-popover" role="dialog" aria-label="Choose {label}" tabindex="-1" bind:this={popup} style:top="{top}px" style:left="{left}px" onkeydown={handleKey}>
    <div class="month-heading">
      <button type="button" class="month-nav" aria-label="Previous month" onclick={() => month = monthOffset(month, -1)}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m15 5-7 7 7 7"/></svg></button>
      <strong>{monthLabel(month)}</strong>
      <button type="button" class="month-nav" aria-label="Next month" onclick={() => month = monthOffset(month, 1)}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m9 5 7 7-7 7"/></svg></button>
    </div>
    <DateRangeMonth {month} from={value || null} to={null} disabled={false} {min} {max} onselect={select}/>
  </div>
{/if}

<style>
  .date-field { display: inline-flex; align-items: center; justify-content: space-between; gap: 8px; min-width: 154px; text-align: left; white-space: nowrap; }
  .date-field svg { width: 16px; height: 16px; flex: none; }
  .placeholder { color: var(--muted); }
  .date-popover { position: fixed; z-index: 200; width: 260px; padding: 12px; background: var(--surface); color: var(--text); border: 1px solid var(--border); border-radius: 9px; box-shadow: 0 12px 30px #0004; }
  .date-popover:focus { outline: none; }
  .month-heading { display: flex; align-items: center; justify-content: space-between; gap: 4px; height: 32px; margin-bottom: 8px; text-align: center; }
  .month-heading strong { white-space: nowrap; }
  .date-popover .month-nav { flex: 0 0 28px; width: 28px; height: 28px; display: grid; place-items: center; padding: 4px; border: 0; background: transparent; }
  .month-nav svg { width: 16px; height: 16px; }
</style>
