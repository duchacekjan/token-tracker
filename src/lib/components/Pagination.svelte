<script lang="ts">
  interface Props {
    page: number;
    pageCount: number;
    pageSize: number;
    total: number;
    onpagechange: (page: number) => void;
    onpagesizechange: (size: number) => void;
  }

  let { page, pageCount, pageSize, total, onpagechange, onpagesizechange }: Props = $props();
  const firstItem = $derived(total === 0 ? 0 : (page - 1) * pageSize + 1);
  const lastItem = $derived(Math.min(page * pageSize, total));
  const pages = $derived.by(() => {
    const candidates = new Set([1, pageCount, page - 1, page, page + 1]);
    const numbers = [...candidates].filter((number) => number >= 1 && number <= pageCount).sort((a, b) => a - b);
    const result: (number | string)[] = [];
    for (const number of numbers) {
      const previous = result.at(-1);
      if (typeof previous === "number" && number - previous === 2) result.push(previous + 1);
      else if (typeof previous === "number" && number - previous > 2) result.push(`gap-${number}`);
      result.push(number);
    }
    return result;
  });
</script>

<div class="pagination-container">
  <nav class="pagination" aria-label="Session pages">
    <label class="page-size">
      <span class="wide-label">Rows per page</span><span class="short-label" aria-hidden="true">Rows</span>
      <select aria-label="Rows per page" value={pageSize} onchange={(event) => onpagesizechange(Number(event.currentTarget.value))}>
        {#each [10, 20, 25, 50, 100] as size}<option value={size}>{size}</option>{/each}
      </select>
    </label>
    <div class="page-controls">
      <button class="control" aria-label="First page" title="First page" disabled={page <= 1} onclick={() => onpagechange(1)}><span aria-hidden="true">«</span></button>
      <button class="control" aria-label="Previous page" title="Previous page" disabled={page <= 1} onclick={() => onpagechange(page - 1)}><span aria-hidden="true">‹</span></button>
      {#each pages as item (item)}
        {#if typeof item === "number"}
          <button class="page-number" class:remote={Math.abs(item - page) > 1} class:current={item === page} aria-label="Page {item}" aria-current={item === page ? "page" : undefined} onclick={() => onpagechange(item)}>{item}</button>
        {:else}
          <span class="gap" aria-hidden="true">…</span>
        {/if}
      {/each}
      <button class="control" aria-label="Next page" title="Next page" disabled={page >= pageCount} onclick={() => onpagechange(page + 1)}><span aria-hidden="true">›</span></button>
      <button class="control" aria-label="Last page" title="Last page" disabled={page >= pageCount} onclick={() => onpagechange(pageCount)}><span aria-hidden="true">»</span></button>
    </div>
    <span class="range" aria-label="Showing {firstItem} to {lastItem} of {total} sessions">{firstItem.toLocaleString()}–{lastItem.toLocaleString()} of {total.toLocaleString()}</span>
  </nav>
</div>

<style>
  .pagination-container { flex-shrink: 0; container-type: inline-size; }
  .pagination { display: grid; grid-template-columns: 1fr auto 1fr; align-items: center; gap: 8px; padding: 12px 10px 0; color: var(--muted); }
  .page-size { display: flex; align-items: center; gap: 8px; white-space: nowrap; }
  .page-size select { height: 32px; }
  .short-label { display: none; }
  .page-controls { display: flex; align-items: center; justify-content: center; }
  .page-controls button, .gap { display: grid; place-items: center; width: 32px; height: 32px; padding: 0; border: 0; border-radius: 50%; background: transparent; color: var(--text); font-variant-numeric: tabular-nums; }
  .page-controls .control { color: var(--muted); font-size: 22px; line-height: 1; }
  .page-controls button.current { background: var(--accent); color: var(--accent-text); }
  .page-controls button.current:hover { background: var(--accent); }
  .range { justify-self: end; white-space: nowrap; font-variant-numeric: tabular-nums; }
  @container (max-width: 650px) {
    .pagination { padding-inline: 0; gap: 2px; font-size: 12px; }
    .wide-label { display: none; }
    .short-label { display: inline; }
    .page-size { gap: 3px; }
    .page-size select { padding-inline: 3px; }
    .page-controls button, .gap { width: 24px; height: 32px; }
    .page-controls .remote, .gap { display: none; }
  }
  @container (max-width: 340px) {
    .page-controls .page-number:not(.current) { display: none; }
    .pagination { font-size: 11px; }
  }
</style>
