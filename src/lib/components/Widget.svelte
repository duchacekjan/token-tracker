<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
  import { getQuotaWindows, getSettings, refreshQuotaAuth } from "../api";
  import { SOURCE_LABEL } from "../sourceLabels";
  import type { QuotaWindow, Settings, Source } from "../types";

  const harnesses: { id: Source; name: string }[] = [
    { id: "claude", name: SOURCE_LABEL.claude },
    { id: "codex", name: SOURCE_LABEL.codex },
    { id: "gemini", name: SOURCE_LABEL.gemini },
    { id: "antigravity", name: SOURCE_LABEL.antigravity },
  ];
  let windows = $state<QuotaWindow[]>([]);
  let authRequired = $state<Source[]>([]);
  let refreshableAuth = $state<Source[]>([]);
  let credentialsFound = $state<Source[]>([]);
  let quotaRefreshing = $state(false);
  let authRefreshing = $state<Source[]>([]);
  let authFailed = $state<Source[]>([]);
  let authLaunched = $state<Source[]>([]);
  let antigravityCliAvailable = $state(false);
  let antigravityRefreshing = $state(false);
  let antigravityError = $state(false);
  let settings = $state<Settings | null>(null);
  let loading = $state(true);
  let updating = $state(false);
  let settingsReady = $state(false);
  let error = $state(false);
  let content: HTMLElement;
  let refreshing: Promise<void> | null = null;

  function amount(used: number): number {
    const value = Math.max(0, Math.min(100, used));
    return settings?.widgetShowRemaining ? 100 - value : value;
  }

  function quotaColor(used: number): string {
    const thresholds = settings?.widgetThresholds ?? { warning: 75, critical: 90, blocked: 100 };
    if (used >= thresholds.blocked) return "#e74c3c";
    if (used >= thresholds.critical) return "#e67e22";
    if (used >= thresholds.warning) return "#f1c40f";
    return "var(--harness)";
  }

  function resetTime(value: string | null): string {
    if (!value) return "";
    const remaining = new Date(value).getTime() - Date.now();
    if (!Number.isFinite(remaining) || remaining <= 0) return "";
    const minutes = Math.ceil(remaining / 60_000);
    if (minutes < 60) return `${minutes}m`;
    const hours = Math.floor(minutes / 60);
    if (hours < 24) return `${hours}h ${minutes % 60}m`;
    return `${Math.floor(hours / 24)}d ${hours % 24}h`;
  }

  function refresh(): Promise<void> {
    if (refreshing) return refreshing;
    updating = true;
    refreshing = (async () => {
      try {
        const result = await getQuotaWindows();
        windows = result.windows;
        authRequired = result.authRequired;
        refreshableAuth = result.refreshableAuth ?? [];
        credentialsFound = result.credentialsFound ?? [];
        antigravityCliAvailable = result.antigravityCliAvailable ?? false;
        error = false;
      } catch {
        error = true;
      } finally {
        loading = false;
        updating = false;
        refreshing = null;
      }
    })();
    return refreshing;
  }

  async function retryQuota() {
    if (quotaRefreshing) return;
    quotaRefreshing = true;
    try {
      await refresh();
    } finally {
      quotaRefreshing = false;
    }
  }

  async function refreshAntigravity() {
    if (antigravityRefreshing) return;
    antigravityRefreshing = true;
    antigravityError = false;
    try {
      await refresh();
      antigravityError = error;
    } finally {
      antigravityRefreshing = false;
    }
  }

  async function reconnect(harness: Source) {
    if (authRefreshing.includes(harness)) return;
    authRefreshing = [...authRefreshing, harness];
    authFailed = authFailed.filter((item) => item !== harness);
    authLaunched = authLaunched.filter((item) => item !== harness);
    try {
      await refreshQuotaAuth(harness);
      authLaunched = [...authLaunched, harness];
      void (async () => {
        if (refreshing) await refreshing;
        await refresh();
      })();
    } catch {
      authFailed = [...authFailed, harness];
    } finally {
      authRefreshing = authRefreshing.filter((item) => item !== harness);
    }
  }

  onMount(() => {
    let active = true;
    let settingsChanged = false;
    const inTauri = "__TAURI_INTERNALS__" in window;
    const listeners: (() => void)[] = [];
    document.documentElement.classList.add("widget-host");
    const observer = new ResizeObserver(() => {
      if (inTauri && active) {
        const height = Math.max(48, Math.ceil(content.getBoundingClientRect().height));
        getCurrentWindow().setSize(new LogicalSize(194, height)).catch(() => {});
      }
    });
    observer.observe(content);
    const refreshIfVisible = async () => {
      try {
        const visible = inTauri ? await getCurrentWindow().isVisible() : !document.hidden;
        if (active && visible) await refresh();
      } catch {
        // A closed window cannot be refreshed.
      }
    };
    getSettings()
      .then((view) => { if (active && !settingsChanged) settings = view.settings; })
      .catch(() => {})
      .finally(() => { if (active) settingsReady = true; });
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
    return () => {
      active = false;
      observer.disconnect();
      document.documentElement.classList.remove("widget-host");
      clearInterval(timer);
      document.removeEventListener("visibilitychange", onVisibility);
      listeners.forEach((stop) => stop());
    };
  });
</script>

<div class="widget" bind:this={content} data-tauri-drag-region>
  <div class="harnesses" data-tauri-drag-region>
    {#snippet refreshIcon()}
      <svg class="auth-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 7v5h-5" /><path d="M4 17v-5h5" /><path d="M5.5 9a7 7 0 0 1 11.6-2L20 12M4 12l2.9 5a7 7 0 0 0 11.6-2" /></svg>
    {/snippet}
    {#if loading || !settingsReady}
      <div class:loading-donut={settings?.widgetChartStyle === "donut"} class="loading" role="status" aria-label="Loading quota usage" data-tauri-drag-region>
        {#if settingsReady}
          {#if settings?.widgetChartStyle === "donut"}
            <svg class="ring loading-ring" viewBox="0 0 44 44" aria-hidden="true">
              <circle class="ring-track" cx="22" cy="22" r="17" />
              <circle class="loading-ring-fill" cx="22" cy="22" r="17" pathLength="100" stroke-dasharray="28 72" />
            </svg>
          {:else}
            <div class="loading-track" aria-hidden="true"><div class="loading-fill"></div></div>
          {/if}
        {/if}
        <p data-tauri-drag-region>Loading…</p>
      </div>
    {:else}
    {#each harnesses as harness (harness.id)}
      {@const quota = windows.filter((entry) => entry.harness === harness.id)}
      {@const canReconnect = harness.id === "claude" && !quota.length && authRequired.includes(harness.id) && refreshableAuth.includes(harness.id)}
      {@const canRefreshAntigravity = harness.id === "antigravity" && !antigravityCliAvailable}
      {@const canRetry = !quota.length && !canReconnect && credentialsFound.includes(harness.id)}
      {#if (quota.length || canReconnect || canRefreshAntigravity || canRetry) && (settings?.widgetHarnesses ?? harnesses.map((item) => item.id)).includes(harness.id)}
        <section class={harness.id} data-tauri-drag-region>
          <div class="harness-heading" data-tauri-drag-region>
            <h2 data-tauri-drag-region>{harness.name}</h2>
            {#if canRefreshAntigravity && quota.length}
              <button class="heading-refresh" type="button" disabled={antigravityRefreshing} onclick={refreshAntigravity} aria-label="Refresh Antigravity quota" title="Refresh Antigravity quota">{@render refreshIcon()}</button>
            {/if}
          </div>
          {#if settings?.widgetChartStyle === "donut"}
            {#each Array.from({ length: Math.ceil(quota.length / 2) }, (_, index) => quota.slice(index * 2, index * 2 + 2)) as pair, index (index)}
              <div class="ring-row">
                <svg class="ring" viewBox="0 0 44 44" aria-hidden="true">
                  {#if updating}
                    <circle class="ring-track" cx="22" cy="22" r="17" />
                    <circle class="loading-ring-fill" cx="22" cy="22" r="17" pathLength="100" stroke-dasharray="28 72" />
                  {:else if pair.length === 1}
                    <circle class="ring-track" cx="22" cy="22" r="17" />
                    {#if amount(pair[0].usedPercent) > 0}
                      <circle class="ring-fill" style:stroke={quotaColor(pair[0].usedPercent)} cx="22" cy="22" r="17" pathLength="100" transform="rotate(-90 22 22)" stroke-dasharray={`${amount(pair[0].usedPercent)} 100`} />
                    {/if}
                  {:else}
                    <path class="ring-track" d="M 6.1 16 A 17 17 0 0 1 37.9 16" pathLength="100" />
                    <path class="ring-fill" style:stroke={quotaColor(pair[0].usedPercent)} d="M 6.1 16 A 17 17 0 0 1 37.9 16" pathLength="100" stroke-dasharray={`${amount(pair[0].usedPercent)} 100`} />
                    <path class="ring-track" d="M 37.9 28 A 17 17 0 0 1 6.1 28" pathLength="100" />
                    <path class="ring-fill" style:stroke={quotaColor(pair[1].usedPercent)} d="M 37.9 28 A 17 17 0 0 1 6.1 28" pathLength="100" stroke-dasharray={`${amount(pair[1].usedPercent)} 100`} />
                  {/if}
                </svg>
                <div class="ring-details">
                  {#each pair as entry, entryIndex (`${entry.label}-${entryIndex}`)}
                    {@const value = amount(entry.usedPercent)}
                    <div class="window" role="progressbar" aria-label={`${harness.name} ${entry.label} ${settings?.widgetShowRemaining ? "remaining" : "used"}`} aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(value)} aria-busy={updating}>
                      <span class="window-label" title={entry.detail ?? entry.label}>{entry.label}</span>
                      {#if resetTime(entry.resetsAt)}<span class="reset" title={`Resets ${new Date(entry.resetsAt!).toLocaleString()}`}>{resetTime(entry.resetsAt)}</span>{/if}
                      <strong style:color={entry.usedPercent >= (settings?.widgetThresholds?.warning ?? 75) ? quotaColor(entry.usedPercent) : "var(--text)"}>{Math.round(value)}%</strong>
                    </div>
                  {/each}
                </div>
              </div>
            {/each}
          {:else}
            {#each quota as entry, index (`${entry.label}-${index}`)}
              {@const value = amount(entry.usedPercent)}
              <div class="window progress-window">
                <span class="window-label" title={entry.detail ?? entry.label}>{entry.label}</span>
                <div class="track" role="progressbar" aria-label={`${harness.name} ${entry.label} ${settings?.widgetShowRemaining ? "remaining" : "used"}`} aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(value)} aria-busy={updating}>
                  {#if updating}<div class="loading-fill"></div>{:else}<div class="fill" style:width={`${value}%`} style:background={quotaColor(entry.usedPercent)}></div>{/if}
                </div>
                {#if resetTime(entry.resetsAt)}<span class="reset" title={`Resets ${new Date(entry.resetsAt!).toLocaleString()}`}>{resetTime(entry.resetsAt)}</span>{/if}
                <strong style:color={entry.usedPercent >= (settings?.widgetThresholds?.warning ?? 75) ? quotaColor(entry.usedPercent) : "var(--text)"}>{Math.round(value)}%</strong>
              </div>
            {/each}
          {/if}
          {#if canReconnect}
            <div class="auth-row">
              <button type="button" disabled={authRefreshing.includes(harness.id)} onclick={() => reconnect(harness.id)} aria-label="Refresh Claude sign-in">
                {@render refreshIcon()}
                <span>{authRefreshing.includes(harness.id) ? "Opening…" : "Refresh"}</span>
              </button>
            </div>
            {#if authFailed.includes(harness.id)}<p class="error" role="alert">Could not open Terminal. Try again.</p>{:else if authLaunched.includes(harness.id)}<p role="status">Finish in Terminal.</p>{/if}
          {/if}
          {#if canRetry}
            <div class="auth-row">
              <button type="button" disabled={quotaRefreshing} onclick={retryQuota} aria-label={`Refresh ${harness.name} quota`}>
                {@render refreshIcon()}<span>{quotaRefreshing ? "Refreshing…" : "Refresh"}</span>
              </button>
            </div>
          {/if}
          {#if canRefreshAntigravity && !quota.length}
            <div class="auth-row">
              <button type="button" disabled={antigravityRefreshing} onclick={refreshAntigravity} aria-label="Refresh Antigravity quota">
                {@render refreshIcon()}<span>{antigravityRefreshing ? "Refreshing…" : "Refresh"}</span>
              </button>
            </div>
          {/if}
          {#if canRefreshAntigravity && antigravityError}<p class="error" role="alert">Could not refresh Antigravity quota.</p>{/if}
        </section>
      {/if}
    {/each}
    {#if error}<p class="error" role="alert">Could not refresh quota usage.</p>{:else if !windows.some((entry) => (settings?.widgetHarnesses ?? harnesses.map((item) => item.id)).includes(entry.harness)) && !(authRequired.includes("claude") && refreshableAuth.includes("claude") && (settings?.widgetHarnesses ?? harnesses.map((item) => item.id)).includes("claude")) && !(!antigravityCliAvailable && (settings?.widgetHarnesses ?? harnesses.map((item) => item.id)).includes("antigravity")) && !credentialsFound.some((id) => (settings?.widgetHarnesses ?? harnesses.map((item) => item.id)).includes(id))}<p data-tauri-drag-region>No visible quota windows.</p>{/if}
    {/if}
  </div>
</div>

<style>
  :global(html.widget-host), :global(html.widget-host body) { background: transparent; overflow: hidden; }
  .widget { width: min(194px, 100vw); padding: 10px 11px; background: color-mix(in srgb, var(--surface) 94%, transparent); border: 1px solid var(--border); border-radius: 12px; user-select: none; cursor: grab; }
  section + section { margin-top: 8px; }
  section.claude { --harness: var(--claude); }
  section.codex { --harness: var(--codex); }
  section.gemini { --harness: var(--gemini); }
  section.antigravity { --harness: var(--antigravity); }
  h2 { font-size: 12px; line-height: 1.25; margin: 0 0 3px; color: var(--harness); }
  .harness-heading { display: flex; align-items: center; justify-content: space-between; }
  .heading-refresh { display: flex; align-items: center; justify-content: center; width: 18px; height: 18px; padding: 1px; border: 0; background: transparent; }
  .heading-refresh .auth-icon { width: 16px; height: 16px; flex-basis: 16px; }
  p { color: var(--muted); font-size: 11px; margin: 0; }
  .error { color: var(--danger); }
  .loading { display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 5px 0; }
  .loading-donut { flex-direction: row; justify-content: center; }
  .loading-track { width: 100%; height: 6px; background: var(--surface-2); border-radius: 6px; overflow: hidden; }
  .loading-fill { width: 35%; height: 100%; background: var(--accent, #8b9bff); border-radius: inherit; animation: loading-bar 1.2s ease-in-out infinite alternate; }
  .loading-ring-fill { stroke: var(--accent, #8b9bff); animation: loading-spin 1.2s linear infinite; }
  @keyframes loading-bar { from { transform: translateX(0); } to { transform: translateX(185%); } }
  @keyframes loading-spin { to { stroke-dashoffset: -100; } }
  @media (prefers-reduced-motion: reduce) { .loading-fill, .loading-ring-fill { animation: none; } }
  .window { display: flex; align-items: center; gap: 4px; min-height: 16px; font-size: 11px; }
  .progress-window { display: grid; grid-template-columns: minmax(0, 1fr) 40px 40px 30px; }
  .progress-window .reset { grid-column: 3; overflow: hidden; text-overflow: ellipsis; }
  .progress-window strong { grid-column: 4; }
  .window-label { min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; flex: 1; font-size: 10px; }
  .window strong { width: 30px; text-align: right; font-variant-numeric: tabular-nums; }
  .reset { color: var(--muted); font-size: 10px; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .track { width: 40px; height: 6px; flex: 0 0 40px; background: var(--surface-2); border-radius: 6px; overflow: hidden; }
  .fill { height: 100%; background: var(--harness); border-radius: inherit; }
  .ring-row { display: flex; align-items: center; gap: 8px; }
  .ring { width: 22px; height: 22px; flex: 0 0 22px; fill: none; stroke-width: 5; stroke-linecap: round; }
  .ring-track { stroke: var(--surface-2); }
  .ring-fill { stroke: var(--harness); }
  .ring-details { flex: 1; min-width: 0; }
  .auth-row button { width: 100%; min-height: 36px; display: flex; align-items: center; gap: 8px; padding: 4px 0; font-size: 11px; background: transparent; border: 0; text-align: left; }
  .auth-icon { width: 22px; height: 22px; flex: 0 0 22px; color: var(--harness); }
</style>
