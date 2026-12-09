<script lang="ts">
  import HarnessIcon from "./HarnessIcon.svelte";
  import { amount as amountFor, quotaColor } from "../widgetQuota";
  import type { QuotaWindow, Settings, Source } from "../types";

  interface Segment {
    harness: Source;
    name: string;
    window: QuotaWindow | null;
  }
  interface Props {
    segments: Segment[];
    style: Settings["widgetCollapsedStyle"];
    orientation: Settings["widgetCollapsedOrientation"];
    showRemaining: boolean;
    thresholds?: Settings["widgetThresholds"];
    loading: boolean;
    onactivate: () => void;
    // Fires on pointerdown. The caller decides drag vs click by its own movement
    // threshold and must suppress the following click (onactivate) after a drag.
    ondragstart?: (e: PointerEvent) => void;
  }
  let { segments, style, orientation, showRemaining, thresholds, loading, onactivate, ondragstart }: Props = $props();

  const iconSize = $derived(style === "ring" ? 12 : style === "bar" ? 11 : orientation === "upright" ? 11 : 10);
  const flipped = $derived(style === "percentage" && orientation === "bottom_to_top");

  function view(window: QuotaWindow | null) {
    if (loading || !window) return null;
    const value = amountFor(window.usedPercent, showRemaining);
    return { value, rounded: Math.round(value), color: quotaColor(window.usedPercent, thresholds) };
  }
</script>

<button
  type="button"
  class="collapsed-tab style-{style} orient-{orientation}"
  data-testid="collapsed-tab"
  data-style={style}
  data-orientation={orientation}
  aria-label="Expand widget"
  onclick={onactivate}
  onpointerdown={(e) => ondragstart?.(e)}
>
  <div class="inner" class:flipped>
    {#each segments as segment (segment.harness)}
      {@const v = view(segment.window)}
      <div class="segment {segment.harness}" class:muted={!v} data-testid="collapsed-segment" data-harness={segment.harness}>
        <span class="sr-only">{segment.name} {v ? `${v.rounded}% ${showRemaining ? "remaining" : "used"}` : "no data"}</span>
        <div class="visual" aria-hidden="true">
          {#if style === "ring"}
            <svg class="ring-svg" viewBox="0 0 24 24">
              <circle class="ring-track" cx="12" cy="12" r="9" />
              {#if v && v.value > 0}
                <circle class="ring-fill" style:stroke={v.color} cx="12" cy="12" r="9" pathLength="100" transform="rotate(-90 12 12)" stroke-dasharray={`${v.value} 100`} />
              {/if}
            </svg>
            <span class="icon ring-icon" style:width="{iconSize}px" style:height="{iconSize}px"><HarnessIcon source={segment.harness} /></span>
          {:else}
            <span class="icon" style:width="{iconSize}px" style:height="{iconSize}px"><HarnessIcon source={segment.harness} /></span>
            {#if style === "bar"}
              <div class="bar-track"><div class="bar-fill" style:height={v ? `${v.value}%` : "0"} style:background={v?.color}></div></div>
            {:else}
              <span class="num" class:vertical={orientation !== "upright"} class:upright={orientation === "upright"} style:color={v ? ((segment.window?.usedPercent ?? 0) >= (thresholds?.warning ?? 75) ? v.color : "var(--text)") : "var(--muted)"}>{v ? `${v.rounded}${orientation === "upright" ? "" : "%"}` : "–"}</span>
            {/if}
          {/if}
        </div>
      </div>
    {/each}
  </div>
</button>

<style>
  .collapsed-tab {
    display: flex; flex-direction: column; align-items: center; justify-content: center;
    box-sizing: border-box; margin: 0; min-width: 0; min-height: 0; height: auto; flex: none; overflow: hidden;
    appearance: none; font: inherit; line-height: 1; color: var(--text);
    background: color-mix(in srgb, var(--surface) 94%, transparent);
    border: 1px solid var(--border); border-right: 0;
    border-radius: 8px 0 0 8px; cursor: pointer; user-select: none;
  }
  .collapsed-tab:hover:not(:disabled) { background: color-mix(in srgb, var(--surface) 94%, transparent); }
  .collapsed-tab.style-ring { width: 30px; padding: 4px 0; border-radius: 15px 0 0 15px; }
  .collapsed-tab.style-bar { width: 18px; padding: 5px 0; }
  .collapsed-tab.style-percentage { width: 16px; padding: 5px 0; }
  .collapsed-tab.style-percentage.orient-upright { width: 22px; }
  .inner { display: flex; flex-direction: column; align-items: center; width: 100%; }
  .inner.flipped { transform: rotate(180deg); }
  .segment { display: flex; flex-direction: column; align-items: center; width: 100%; --harness: var(--muted); position: relative; }
  .segment.claude { --harness: var(--claude); }
  .segment.codex { --harness: var(--codex); }
  .segment.gemini { --harness: var(--gemini); }
  .segment.antigravity { --harness: var(--antigravity); }
  .segment + .segment::before {
    content: ""; display: block; width: 60%; height: 0;
    border-top: 1px solid color-mix(in srgb, var(--border) 60%, transparent);
    margin: 3px 0;
  }
  .collapsed-tab.style-ring .segment + .segment::before { margin: 2px 0; }
  .visual { display: flex; flex-direction: column; align-items: center; gap: 3px; }
  .collapsed-tab.style-percentage.orient-upright .visual { gap: 2px; }
  .collapsed-tab.style-ring .visual { position: relative; display: block; width: 24px; height: 24px; }
  .icon { display: block; flex: 0 0 auto; }
  .icon :global(img) { width: 100%; height: 100%; margin: 0; display: block; }
  .ring-icon { position: absolute; top: 50%; left: 50%; transform: translate(-50%, -50%); }
  .muted .icon { opacity: 0.45; }
  .ring-svg { width: 24px; height: 24px; fill: none; stroke-width: 3.5; stroke-linecap: round; display: block; }
  .ring-track { stroke: var(--surface-2); }
  .bar-track { width: 4px; height: 20px; border-radius: 2px; background: var(--surface-2); display: flex; align-items: flex-end; overflow: hidden; }
  .bar-fill { width: 100%; border-radius: 2px; }
  .num { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-weight: 700; line-height: 1; font-variant-numeric: tabular-nums; }
  .num.vertical { font-size: 9px; writing-mode: vertical-rl; }
  .num.upright { font-size: 10px; }
  .sr-only { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
</style>
