<script lang="ts">
  import { onMount, tick } from "svelte";
  import { version } from "../../../package.json";
  import HarnessIcon from "./HarnessIcon.svelte";
  const trayIcon = new URL("../assets/tray-template.png", import.meta.url).href;
  import CollapsedTab from "./CollapsedTab.svelte";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { openDashboard, getQuotaWindows, getSettings, getVersionLabel, getWidgetMode, refreshQuotaAuth, widgetDockDrag, widgetDockEnd, widgetLayout } from "../api";
  import { SOURCE_LABEL } from "../sourceLabels";
  import { amount as amountFor, quotaColor as quotaColorFor, quotaTextColor as quotaTextColorFor, selectCollapsedWindow, showClaudeDesktopHint } from "../widgetQuota";
  import type { QuotaWindow, Settings, Source, WidgetMode } from "../types";

  const harnesses: { id: Source; name: string }[] = [
    { id: "claude", name: SOURCE_LABEL.claude },
    { id: "codex", name: SOURCE_LABEL.codex },
    { id: "gemini", name: SOURCE_LABEL.gemini },
    { id: "antigravity", name: SOURCE_LABEL.antigravity },
  ];
  let versionLabel = $state(version);
  let windows = $state<QuotaWindow[]>([]);
  let authRequired = $state<Source[]>([]);
  let refreshableAuth = $state<Source[]>([]);
  let credentialsFound = $state<Source[]>([]);
  let claudeDesktopOnly = $state(false);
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
  let content = $state<HTMLElement | undefined>();
  let host = $state<HTMLElement | undefined>();
  let tabBox = $state<HTMLElement | undefined>();
  let mode = $state<WidgetMode>("expanded");
  const drag = $derived(mode === "peek" ? undefined : true);
  let refreshing: Promise<void> | null = null;
  let mounted = false;
  // Skip layout until the backend mode is known, so the default "expanded" never resizes a collapsed window.
  let modeKnown = false;
  const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
  const EXPANDED_WIDTH = 204;
  // Peek keeps the same transparent left strip as expanded, for the expand pill.
  const PEEK_WIDTH = 204;
  let observer: ResizeObserver | undefined;
  let observedMode: WidgetMode = "expanded";
  let observedEl: Element | null = null;

  function sendLayout(layoutMode: WidgetMode, el: Element | null) {
    if (!inTauri || !mounted || !modeKnown || !el || !el.isConnected || layoutMode !== mode) return;
    const rect = el.getBoundingClientRect();
    if (rect.width === 0 || rect.height === 0) return;
    // Expanded/peek widths are fixed constants: the viewport may still be tab-sized when switching.
    const width = layoutMode === "collapsed" ? Math.ceil(rect.width) : layoutMode === "peek" ? PEEK_WIDTH : EXPANDED_WIDTH;
    widgetLayout(layoutMode, width, Math.max(48, Math.ceil(rect.height))).catch(() => {});
  }

  async function relayout() {
    await tick();
    if (!mounted) return;
    const current = mode;
    const el = (current === "collapsed" ? tabBox?.firstElementChild : current === "peek" ? content : host) ?? null;
    observer ??= new ResizeObserver(() => sendLayout(observedMode, observedEl));
    observer.disconnect();
    observedMode = current;
    observedEl = el;
    if (el) {
      observer.observe(el);
      sendLayout(current, el);
    }
  }

  $effect(() => {
    void mode;
    void relayout();
  });

  function enabledIds(): Source[] {
    return settings?.widgetHarnesses ?? harnesses.map((item) => item.id);
  }

  function hasContent(id: Source): boolean {
    const quota = windows.filter((entry) => entry.harness === id);
    const canReconnect = id === "claude" && !quota.length && authRequired.includes(id) && refreshableAuth.includes(id);
    const canRefreshAntigravity = id === "antigravity" && !antigravityCliAvailable;
    const canDesktopHint = showClaudeDesktopHint(id, quota.length, authRequired, claudeDesktopOnly);
    const canRetry = !quota.length && !canReconnect && !canDesktopHint && credentialsFound.includes(id);
    return !!(quota.length || canReconnect || canDesktopHint || canRefreshAntigravity || canRetry) && enabledIds().includes(id);
  }

  const collapsedSegments = $derived(
    harnesses
      .filter((harness) => (loading || !settingsReady ? enabledIds().includes(harness.id) : hasContent(harness.id)))
      .map((harness) => ({
        harness: harness.id,
        name: harness.name,
        window: selectCollapsedWindow(windows.filter((entry) => entry.harness === harness.id), settings?.widgetCollapsedValue ?? "session"),
      })),
  );

  // Hover / peek / drag state machine.
  let enterTimer: ReturnType<typeof setTimeout> | undefined;
  let leaveTimer: ReturnType<typeof setTimeout> | undefined;
  let dragging = false;
  let suppressClick = false;
  let dragFrame = 0;
  let activePointerId: number | null = null;
  let dockCommands = Promise.resolve();
  // Pointer left the window while a drag suppressed hover events.
  let leftDuringDrag = false;

  function clearHoverTimers() {
    clearTimeout(enterTimer);
    clearTimeout(leaveTimer);
    enterTimer = leaveTimer = undefined;
  }

  function hoverEnter() {
    if (dragging) { leftDuringDrag = false; return; }
    clearTimeout(leaveTimer);
    leaveTimer = undefined;
    if (mode === "collapsed" && enterTimer === undefined) {
      enterTimer = setTimeout(() => { enterTimer = undefined; if (!dragging && mode === "collapsed") mode = "peek"; }, 150);
    }
  }

  function hoverLeave() {
    if (dragging) { leftDuringDrag = true; return; }
    clearTimeout(enterTimer);
    enterTimer = undefined;
    if (mode === "peek" && leaveTimer === undefined) {
      leaveTimer = setTimeout(() => { leaveTimer = undefined; if (!dragging && mode === "peek") mode = "collapsed"; }, 400);
    }
  }

  async function expand() {
    const fromTab = !!tabBox?.contains(document.activeElement);
    clearHoverTimers();
    mode = "expanded";
    if (fromTab) {
      await tick();
      host?.querySelector<HTMLElement>(".collapse-pill")?.focus();
    }
  }

  async function collapse() {
    clearHoverTimers();
    mode = "collapsed";
    await tick();
    tabBox?.querySelector<HTMLElement>("button")?.focus();
  }

  function onTabActivate() {
    if (suppressClick) {
      suppressClick = false;
      return;
    }
    void expand();
  }

  function onTabDragStart(event: PointerEvent) {
    startDockDrag(event, true);
  }

  // The peek handle moves the docked widget along the screen edge.
  function onPeekDragStart(event: PointerEvent) {
    if (mode !== "peek") return;
    startDockDrag(event, false);
  }

  function onPillClick() {
    if (mode === "peek") void expand();
    else void collapse();
  }

  // Shared by the collapsed tab and the peeked card: drag along the screen edge.
  function startDockDrag(event: PointerEvent, suppressesClick: boolean) {
    if (event.button !== 0 || activePointerId !== null) return;
    suppressClick = false;
    leftDuringDrag = false;
    const target = event.currentTarget as HTMLElement;
    const pointerId = event.pointerId;
    const startY = event.screenY;
    let sent = 0;
    let latest = 0;
    activePointerId = pointerId;
    dragging = false;
    try { target.setPointerCapture(pointerId); } catch { /* capture is best effort */ }
    const flush = () => {
      dragFrame = 0;
      const delta = latest - sent;
      if (delta !== 0) {
        sent = latest;
        dockCommands = dockCommands.then(() => widgetDockDrag(delta)).catch(() => {});
      }
    };
    const move = (e: PointerEvent) => {
      if (e.pointerId !== pointerId) return;
      latest = e.screenY - startY;
      if (!dragging && Math.abs(latest) >= 3) {
        dragging = true;
        clearHoverTimers();
      }
      if (dragging && !dragFrame) dragFrame = requestAnimationFrame(flush);
    };
    const end = (e: PointerEvent) => {
      if (e.pointerId !== pointerId) return;
      target.removeEventListener("pointermove", move);
      target.removeEventListener("pointerup", end);
      target.removeEventListener("pointercancel", end);
      target.removeEventListener("lostpointercapture", end);
      try { target.releasePointerCapture(pointerId); } catch { /* already released */ }
      if (dragFrame) { cancelAnimationFrame(dragFrame); dragFrame = 0; }
      if (dragging) {
        flush();
        dockCommands = dockCommands.then(() => widgetDockEnd()).catch(() => {});
        suppressClick = suppressesClick;
        dragging = false;
      }
      // No pending peek survives a drag; backend widget-hover transitions drive the next one.
      clearHoverTimers();
      activePointerId = null;
      // The pointer left while hover was suspended: resume the usual leave timer.
      if (leftDuringDrag && mode === "peek") hoverLeave();
      leftDuringDrag = false;
    };
    target.addEventListener("pointermove", move);
    target.addEventListener("pointerup", end);
    target.addEventListener("pointercancel", end);
    target.addEventListener("lostpointercapture", end);
  }

  function amount(used: number): number {
    return amountFor(used, settings?.widgetShowRemaining ?? false);
  }

  function quotaTextColor(used: number): string {
    return quotaTextColorFor(used, settings?.widgetThresholds);
  }
  function quotaColor(used: number): string {
    return quotaColorFor(used, settings?.widgetThresholds);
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
        claudeDesktopOnly = result.claudeDesktopOnly ?? false;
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
    const listeners: (() => void)[] = [];
    document.documentElement.classList.add("widget-host");
    const syncMode = () => getWidgetMode().then((value) => { if (active) { clearHoverTimers(); mode = value; } }).catch(() => {});
    mounted = true;
    getVersionLabel().then((value) => { if (active && value) versionLabel = value; }).catch(() => {});
    syncMode().finally(() => { if (active) { modeKnown = true; void relayout(); } });
    const root = document.documentElement;
    root.addEventListener("pointerenter", hoverEnter);
    root.addEventListener("pointerleave", hoverLeave);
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
      listen<{ inside: boolean }>("widget-hover", (event) => { if (event.payload.inside) hoverEnter(); else hoverLeave(); })
        .then(keepListener)
        .catch(() => {});
      listen<WidgetMode>("widget-mode", (event) => { clearHoverTimers(); mode = event.payload; })
        .then(keepListener)
        .catch(() => {});
      listen("widget-shown", () => { void syncMode(); void refreshIfVisible(); })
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
      mounted = false;
      observer?.disconnect();
      clearHoverTimers();
      if (dragFrame) cancelAnimationFrame(dragFrame);
      root.removeEventListener("pointerenter", hoverEnter);
      root.removeEventListener("pointerleave", hoverLeave);
      document.documentElement.classList.remove("widget-host");
      clearInterval(timer);
      document.removeEventListener("visibilitychange", onVisibility);
      listeners.forEach((stop) => stop());
    };
  });
</script>

{#if mode === "collapsed"}
  <div class="tab-box" bind:this={tabBox}>
    <CollapsedTab
      segments={collapsedSegments}
      style={settings?.widgetCollapsedStyle ?? "ring"}
      orientation={settings?.widgetCollapsedOrientation ?? "top_to_bottom"}
      showRemaining={settings?.widgetShowRemaining ?? false}
      thresholds={settings?.widgetThresholds}
      loading={loading || !settingsReady}
      onactivate={onTabActivate}
      ondragstart={onTabDragStart}
    />
  </div>
{:else}
  <div class="host" bind:this={host}>
  <div class="widget" class:peek={mode === "peek"} bind:this={content} data-tauri-drag-region={drag}>
    <div class="widget-header" data-tauri-drag-region={drag}>
      <span class="version" data-tauri-drag-region={drag}>v{versionLabel}</span>
      {#if mode === "peek"}
        <button class="drag-handle" type="button" aria-label="Drag widget" title="Drag widget" onpointerdown={onPeekDragStart}>
          {#each Array(14) as _, index (index)}<span aria-hidden="true"></span>{/each}
        </button>
      {/if}
      <button class="dashboard-button" type="button" title="Open dashboard" aria-label="Open dashboard" onclick={() => void openDashboard()}><img src={trayIcon} alt="" /></button>
    </div>
    <div class="harnesses" data-tauri-drag-region={drag}>
      {#snippet refreshIcon()}
        <svg class="auth-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 7v5h-5" /><path d="M4 17v-5h5" /><path d="M5.5 9a7 7 0 0 1 11.6-2L20 12M4 12l2.9 5a7 7 0 0 0 11.6-2" /></svg>
      {/snippet}
      {#if loading || !settingsReady}
        <div class:loading-donut={settings?.widgetChartStyle === "donut"} class="loading" role="status" aria-label="Loading quota usage" data-tauri-drag-region={drag}>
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
          <p data-tauri-drag-region={drag}>Loading…</p>
        </div>
      {:else}
      {#each harnesses as harness (harness.id)}
        {@const quota = windows.filter((entry) => entry.harness === harness.id)}
        {@const canReconnect = harness.id === "claude" && !quota.length && authRequired.includes(harness.id) && refreshableAuth.includes(harness.id)}
        {@const canRefreshAntigravity = harness.id === "antigravity" && !antigravityCliAvailable}
        {@const canDesktopHint = showClaudeDesktopHint(harness.id, quota.length, authRequired, claudeDesktopOnly)}
        {@const canRetry = !quota.length && !canReconnect && !canDesktopHint && credentialsFound.includes(harness.id)}
        {#if hasContent(harness.id)}
          <section class={harness.id} data-tauri-drag-region={drag}>
            <div class="harness-heading" data-tauri-drag-region={drag}>
              <h2 data-tauri-drag-region={drag}><HarnessIcon source={harness.id} />{harness.name}</h2>
              {#if canRefreshAntigravity && quota.length}
                <button class="heading-refresh" type="button" disabled={antigravityRefreshing} onclick={refreshAntigravity} aria-label="Refresh Antigravity quota" title="Refresh Antigravity quota">{@render refreshIcon()}</button>
              {/if}
            </div>
            {#if settings?.widgetChartStyle === "donut"}
              {#each Array.from({ length: Math.ceil(quota.length / 2) }, (_, index) => quota.slice(index * 2, index * 2 + 2)) as pair, index (index)}
                <div class="ring-row">
                  <svg class="ring" viewBox="0 0 44 44" aria-hidden="true">
                    {#if pair.length === 1}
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
                        <strong style:color={quotaTextColor(entry.usedPercent)}>{Math.round(value)}%</strong>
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
                    <div class="fill" style:width={`${value}%`} style:background={quotaColor(entry.usedPercent)}></div>
                  </div>
                  {#if resetTime(entry.resetsAt)}<span class="reset" title={`Resets ${new Date(entry.resetsAt!).toLocaleString()}`}>{resetTime(entry.resetsAt)}</span>{/if}
                  <strong style:color={quotaTextColor(entry.usedPercent)}>{Math.round(value)}%</strong>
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
            {#if canDesktopHint}<p>Sign in to Claude Desktop</p>{/if}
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
      {#if error}<p class="error" role="alert">Could not refresh quota usage.</p>{:else if !windows.some((entry) => (settings?.widgetHarnesses ?? harnesses.map((item) => item.id)).includes(entry.harness)) && !(authRequired.includes("claude") && (refreshableAuth.includes("claude") || claudeDesktopOnly) && (settings?.widgetHarnesses ?? harnesses.map((item) => item.id)).includes("claude")) && !(!antigravityCliAvailable && (settings?.widgetHarnesses ?? harnesses.map((item) => item.id)).includes("antigravity")) && !credentialsFound.some((id) => (settings?.widgetHarnesses ?? harnesses.map((item) => item.id)).includes(id))}<p data-tauri-drag-region={drag}>No visible quota windows.</p>{/if}
      {/if}
    </div>
  </div>
    {#if !loading && settingsReady}
      <button class="collapse-pill" type="button" aria-label={mode === "peek" ? "Expand widget" : "Collapse widget"} title={mode === "peek" ? "Expand" : "Collapse to edge"} onclick={onPillClick}>
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={mode === "peek" ? "M15 5l-7 7 7 7" : "M9 5l7 7-7 7"} /></svg>
      </button>
    {/if}
  </div>
{/if}

<style>
  :global(html.widget-host), :global(html.widget-host body) { background: transparent; overflow: hidden; }
  .host { display: inline-block; position: relative; padding-left: 10px; }
  /* Tab hugs the right edge even if the window is wider than the tab. */
  .tab-box { display: flex; justify-content: flex-end; align-items: flex-start; width: 100vw; }
  .widget { position: relative; width: 194px; padding: 0 11px 10px; background: color-mix(in srgb, var(--surface) 94%, transparent); border: 1px solid var(--border); border-radius: 12px; user-select: none; cursor: grab; }
  /* Top band: the version sits centred between the top edge and the first harness heading. */
  .widget-header { display: flex; align-items: center; justify-content: space-between; height: 22px; }
  .version { color: var(--muted); font-size: 10px; line-height: 1; }
  .drag-handle { position: absolute; top: 1px; left: 50%; transform: translateX(-50%); display: grid; grid-template-columns: repeat(7, 2px); grid-template-rows: repeat(2, 2px); place-content: center; gap: 3px; width: 72px; height: 14px; padding: 0; border: 0; border-radius: 8px; background: var(--surface-2); cursor: grab; touch-action: none; }
  .drag-handle:active { cursor: grabbing; }
  .drag-handle span { width: 2px; height: 2px; border-radius: 50%; background: var(--muted); pointer-events: none; }
  .dashboard-button { padding: 3px; border: 0; background: transparent; color: var(--muted); }
  .dashboard-button img { display: block; width: 15px; height: 15px; }
  :global(:root[data-theme="dark"]) .dashboard-button img { filter: invert(1); }
  .harnesses { padding-top: 0; }
  .widget.peek { border-radius: 12px 0 0 12px; cursor: default; }
  .collapse-pill { position: absolute; z-index: 1; left: 2px; top: 50%; transform: translateY(-50%); display: flex; align-items: center; justify-content: center; width: 16px; height: 44px; padding: 0; border: 1px solid var(--border); border-radius: 8px; background: color-mix(in srgb, var(--surface), white 12%); color: var(--muted); cursor: pointer; transition: width 120ms ease, height 120ms ease, left 120ms ease, color 120ms ease; }
  .collapse-pill svg { width: 12px; height: 12px; }
  .collapse-pill:hover:not(:disabled), .collapse-pill:focus-visible { left: 1px; background: color-mix(in srgb, var(--surface), white 12%); width: 18px; height: 56px; color: var(--accent); }
  @media (prefers-reduced-motion: reduce) { .collapse-pill { transition: none; } }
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
