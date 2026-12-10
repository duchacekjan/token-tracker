<script lang="ts">
  interface Props {
    month: Date;
    from: string | null;
    to: string | null;
    disabled: boolean;
    min?: string;
    max?: string;
    onselect: (date: string) => void;
  }

  let { month, from, to, disabled, min, max, onselect }: Props = $props();
  const weekdays = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

  function localDateString(date: Date): string {
    return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
  }

  let days = $derived.by(() => {
    const year = month.getFullYear();
    const monthIndex = month.getMonth();
    const firstDay = new Date(year, monthIndex, 1).getDay();
    const daysInMonth = new Date(year, monthIndex + 1, 0).getDate();
    return Array.from({ length: 42 }, (_, index) => {
      const day = index - firstDay + 1;
      if (day < 1 || day > daysInMonth) return null;
      const date = new Date(year, monthIndex, day);
      return { day, value: localDateString(date), label: date.toLocaleDateString(undefined, { weekday: "long", year: "numeric", month: "long", day: "numeric" }) };
    });
  });
  let today = $derived(localDateString(new Date()));
</script>

<div class="month-grid" aria-label={month.toLocaleDateString(undefined, { month: "long", year: "numeric" })} role="group">
  {#each weekdays as weekday}
    <span class="weekday">{weekday}</span>
  {/each}
  {#each days as day}
    {#if day}
      {@const isStart = day.value === from}
      {@const isEnd = day.value === to}
      {@const inRange = from !== null && to !== null && day.value >= from && day.value <= to}
      <span class:in-range={inRange} class:range-start={inRange && isStart} class:range-end={inRange && isEnd} class="day-cell">
        <button
          type="button"
          class="day"
          class:selected={isStart || isEnd}
          class:today={day.value === today}
          aria-label={day.label}
          aria-pressed={isStart || isEnd}
          disabled={disabled || (min !== undefined && day.value < min) || (max !== undefined && day.value > max)}
          onclick={() => onselect(day.value)}
        >{day.day}</button>
      </span>
    {:else}
      <span class="day-cell" aria-hidden="true"></span>
    {/if}
  {/each}
</div>

<style>
  .month-grid {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    width: 100%;
    min-width: 210px;
    font-variant-numeric: tabular-nums;
  }
  .weekday {
    padding: 5px 0 7px;
    color: var(--muted);
    font-size: 11px;
    text-align: center;
  }
  .day-cell {
    display: flex;
    align-items: center;
    justify-content: center;
    min-width: 0;
    height: 32px;
  }
  .in-range { background: color-mix(in srgb, var(--accent) 23%, transparent); }
  .range-start { border-radius: 6px 0 0 6px; }
  .range-end { border-radius: 0 6px 6px 0; }
  .range-start.range-end { border-radius: 6px; }
  button.day {
    width: 30px;
    height: 30px;
    padding: 0;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--text);
  }
  button.day:hover:not(:disabled) { background: var(--surface-2); }
  button.day.today { border-color: var(--accent); }
  button.day.selected,
  button.day.selected:hover:not(:disabled) {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--accent-text);
    font-weight: 600;
  }
  button.day:disabled { opacity: 0.55; }
</style>
