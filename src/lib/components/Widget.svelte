<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { getQuotaWindows, getSettings } from "../api";
  import type { QuotaWindow, Settings, Source } from "../types";

  const harnesses: { id: Source; name: string }[] = [
    { id: "claude", name: "Claude Code" },
    { id: "codex", name: "Codex CLI" },
    { id: "gemini", name: "Gemini CLI" },
    { id: "antigravity", name: "Antigravity" },
  ];
  let windows = $state<QuotaWindow[]>([]);
  let settings = $state<Settings | null>(null);
  let loading = $state(true);
  let error = $state(false);
  let refreshing = false;

  function amount(used: number): number {
    const value = Math.max(0, Math.min(100, used));
    return settings?.widgetShowRemaining ? 100 - value : value;
  }

  function resetTime(value: string | null): string | null {
    if (!value) return null;
    const date = new Date(value);
    return Number.isNaN(date.getTime()) ? null : date.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
  }

  async function refresh() {
    if (refreshing) return;
    refreshing = true;
    try {
      windows = await getQuotaWindows();
      error = false;
    } catch {
      error = true;
    } finally {
      loading = false;
      refreshing = false;
    }
  }

  onMount(() => {
    let active = true;
    let settingsChanged = false;
    const inTauri = "__TAURI_INTERNALS__" in window;
    const listeners: (() => void)[] = [];
    const refreshIfVisible = async () => {
      try {
        const visible = inTauri ? await getCurrentWindow().isVisible() : !document.hidden;
        if (active && visible) await refresh();
      } catch {
        // A closed window cannot be refreshed.
      }
    };
    getSettings().then((view) => { if (active && !settingsChanged) settings = view.settings; }).catch(() => {});
    if (inTauri) {
      const keepListener = (stop: () => void) => { if (active) listeners.push(stop); else stop(); };
      listen<Settings>("settings-changed", (event) => { settingsChanged = true; settings = event.payload; })
        .then(keepListener)
        .catch(() => {});
      listen("widget-shown", refreshIfVisible)
        .then((stop) => { keepListener(stop); refreshIfVisible(); })
        .catch(() => {});
    } else {
      refreshIfVisible();
    }
    const timer = setInterval(refreshIfVisible, 60_000);
    const onVisibility = () => { if (!document.hidden) refreshIfVisible(); };
    document.addEventListener("visibilitychange", onVisibility);
    return () => { active = false; clearInterval(timer); document.removeEventListener("visibilitychange", onVisibility); listeners.forEach((stop) => stop()); };
  });
</script>

<div class="widget">
  <header data-tauri-drag-region>
    <strong data-tauri-drag-region>Consumption windows</strong>
    <span data-tauri-drag-region>{settings?.widgetShowRemaining ? "Remaining" : "Used"}</span>
  </header>
  {#if error}<p class="error" role="alert">Could not refresh quota usage.</p>{/if}
  <div class="harnesses">
    {#each harnesses as harness (harness.id)}
      {@const quota = windows.filter((entry) => entry.harness === harness.id)}
      <section class={harness.id}>
        <h2>{harness.name}</h2>
        {#if loading}
          <p>Loading…</p>
        {:else if quota.length === 0}
          <p>Quota unavailable</p>
        {:else}
          {#each quota as entry, index (`${entry.label}-${index}`)}
            {@const value = amount(entry.usedPercent)}
            <div class="window">
              {#if settings?.widgetChartStyle === "donut"}
                <div class="donut" role="progressbar" aria-label={`${harness.name} ${entry.label} ${settings?.widgetShowRemaining ? "remaining" : "used"}`} aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(value)} style={`--value: ${value}%;`}><span>{Math.round(value)}%</span></div>
              {/if}
              <div class="window-details">
                <div class="window-heading"><span>{entry.label}</span>{#if settings?.widgetChartStyle !== "donut"}<strong>{Math.round(value)}%</strong>{/if}</div>
                {#if settings?.widgetChartStyle !== "donut"}
                  <div class="track" role="progressbar" aria-label={`${harness.name} ${entry.label} ${settings?.widgetShowRemaining ? "remaining" : "used"}`} aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(value)}><div class="fill" style={`width: ${value}%`}></div></div>
                {/if}
                {#if resetTime(entry.resetsAt)}<p>Resets {resetTime(entry.resetsAt)}</p>{/if}
              </div>
            </div>
          {/each}
        {/if}
      </section>
    {/each}
  </div>
</div>

<style>
  .widget { height: 100vh; display: flex; flex-direction: column; background: var(--surface); }
  header { display: flex; justify-content: space-between; align-items: center; padding: 12px 14px; border-bottom: 1px solid var(--border); user-select: none; cursor: grab; }
  header span { color: var(--muted); font-size: 11px; }
  .harnesses { overflow: auto; padding: 0 14px 8px; }
  section { padding: 10px 0; border-bottom: 1px solid var(--border); }
  section:last-child { border-bottom: 0; }
  section.claude { --harness: var(--claude); }
  section.codex { --harness: var(--codex); }
  section.gemini { --harness: var(--gemini); }
  section.antigravity { --harness: var(--antigravity); }
  h2 { font-size: 12px; margin: 0 0 6px; color: var(--harness); }
  p { color: var(--muted); font-size: 11px; margin: 3px 0 0; }
  .error { color: var(--danger); padding: 4px 14px; }
  .window { display: flex; align-items: center; gap: 10px; margin: 8px 0; }
  .window-details { flex: 1; min-width: 0; }
  .window-heading { display: flex; justify-content: space-between; gap: 8px; font-size: 12px; }
  .window-heading strong { font-variant-numeric: tabular-nums; }
  .track { height: 6px; background: var(--surface-2); border-radius: 6px; overflow: hidden; margin-top: 5px; }
  .fill { height: 100%; background: var(--harness); border-radius: inherit; }
  .donut { width: 44px; height: 44px; flex: 0 0 44px; border-radius: 50%; display: grid; place-items: center; background: conic-gradient(var(--harness) var(--value), var(--surface-2) 0); }
  .donut span { display: grid; place-items: center; width: 34px; height: 34px; background: var(--surface); border-radius: 50%; font-size: 10px; font-weight: 600; font-variant-numeric: tabular-nums; }
</style>
