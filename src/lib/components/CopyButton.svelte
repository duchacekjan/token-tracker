<script lang="ts">
  import { onDestroy } from "svelte";

  let { label, value }: { label: string; value: string } = $props();
  let feedback = $state("");
  let timer: ReturnType<typeof setTimeout>;
  onDestroy(() => clearTimeout(timer));

  async function copy() {
    try {
      await navigator.clipboard.writeText(value);
      feedback = "Copied";
    } catch {
      feedback = "Copy failed";
    }
    clearTimeout(timer);
    timer = setTimeout(() => feedback = "", 2000);
  }
</script>

<button type="button" aria-label={label} title={label} onclick={copy}>
  <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round">
    <rect x="8" y="8" width="13" height="13" rx="2" />
    <path d="M15 5V3H3v12h2" />
  </svg>
</button>
{#if feedback}<span role="status">{feedback}</span>{/if}

<style>
  button { display: grid; place-items: center; padding: 0; width: var(--control-height); height: var(--control-height); flex: none; }
  svg { width: var(--space-4); height: var(--space-4); }
</style>
