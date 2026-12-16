<script lang="ts">
  import "./app.css";
  import { version } from "../package.json";
  import { getDbWarning, getSettings, listSessions, relaunchAfterUpdate, resolveVersionLabel } from "./lib/api";
  import type { BillingCycleStarts, SessionFilter, SessionSummary, Settings } from "./lib/types";
  import { applyDashboardRange, applyFilter, defaultFilter } from "./lib/filters";
  import { defaultDateRange, parseDateRange, resolveDateRange, type DateRange } from "./lib/dateRange";
  import { onMount } from "svelte";
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { check, type Update } from "@tauri-apps/plugin-updater";
  import FilterBar from "./lib/components/FilterBar.svelte";
  import DateRangePicker from "./lib/components/DateRange.svelte";
  import ExportModal from "./lib/components/ExportModal.svelte";
  import SessionList from "./lib/components/SessionList.svelte";
  import SessionDetail from "./lib/components/SessionDetail.svelte";
  import { checkHooks, hooksNeedReinstall } from "./lib/hooksStatus.svelte";
  import SettingsPanel from "./lib/components/SettingsPanel.svelte";
  import Widget from "./lib/components/Widget.svelte";

  const isWidget = new URLSearchParams(window.location.search).get("view") === "widget";

  let sessions = $state<SessionSummary[]>([]);
  let versionLabel = $state(version);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let view = $state<"dashboard" | "data" | "detail" | "settings">("dashboard");
  let selected = $state<SessionSummary | null>(null);
  let update = $state.raw<Update | null>(null);
  let updateToast = $state<string | null>(null);
  let updateToastTimer: ReturnType<typeof setTimeout> | undefined;
  let updateToastError = $state(false);
  let checkingUpdate = $state(false);
  let showCheckResult = false;
  let installingUpdate = $state(false);
  let downloadingUpdate = $state(false);
  let downloadedUpdate = $state(false);
  let installedUpdate = $state(false);
  let restartDialog = $state<HTMLDialogElement>(null!);
  let checkResultDialog = $state<HTMLDialogElement>(null!);
  let checkResultMessage = $state("");
  let checkResultError = $state(false);
  let downloadedBytes = $state(0);
  let downloadSize = $state<number | null>(null);
  const downloadPercent = $derived(downloadSize ? Math.min(100, (downloadedBytes / downloadSize) * 100) : null);

  function showUpdateToast(message: string, isError = false) {
    clearTimeout(updateToastTimer);
    updateToastError = isError;
    updateToast = message;
    updateToastTimer = setTimeout(() => (updateToast = null), 4_000);
  }

  function openCheckResultDialog(message: string, isError = false) {
    checkResultError = isError;
    checkResultMessage = message;
    if (!checkResultDialog.open) checkResultDialog.showModal();
  }

  async function checkForUpdates(manual = false) {
    if (installingUpdate || downloadingUpdate) return;
    if (downloadedUpdate) {
      if (manual && update) {
        openCheckResultDialog(installedUpdate ? `Version ${update.version} is installed. Restart the application to finish.` : `Version ${update.version} is ready to install.`);
      }
      return;
    }
    if (manual) {
      clearTimeout(updateToastTimer);
      updateToast = null;
      showCheckResult = true;
    }
    if (checkingUpdate) return;
    checkingUpdate = true;
    try {
      const next = await check({ timeout: 15_000 }).catch((error: unknown) => {
        // The updater serializes missing-target errors as strings across the Tauri boundary.
        if (typeof error === "string" && (
          /^the platform `[^`]+` was not found in the response `platforms` object$/.test(error) ||
          /^None of the fallback platforms `\[.*\]` were found in the response `platforms` object$/.test(error)
        )) return null;
        throw error;
      });
      const previous = update;
      update = next;
      if (previous) void previous.close().catch(() => {});
      if (showCheckResult) {
        if (!next) openCheckResultDialog("Token Tracker is up to date.");
      }
    } catch (e) {
      if (showCheckResult) {
        openCheckResultDialog(`Could not check for updates: ${String(e)}`, true);
      }
    } finally {
      checkingUpdate = false;
      showCheckResult = false;
    }
  }

  async function installUpdate() {
    if (!update || installingUpdate || downloadingUpdate || checkingUpdate) return;
    const selectedUpdate = update;
    clearTimeout(updateToastTimer);
    updateToast = null;

    if (!downloadedUpdate) {
      downloadingUpdate = true;
      downloadedBytes = 0;
      downloadSize = null;
      try {
        await selectedUpdate.download((event) => {
          if (event.event === "Started") downloadSize = event.data.contentLength ?? null;
          else if (event.event === "Progress") downloadedBytes += event.data.chunkLength;
        });
        downloadedUpdate = true;
      } catch (e) {
        showUpdateToast(`Could not download update: ${String(e)}`, true);
        return;
      } finally {
        downloadingUpdate = false;
      }
    }

    if (!installedUpdate) {
      restartDialog.showModal();
      return;
    }
    await finishUpdate(selectedUpdate);
  }

  async function finishUpdate(selectedUpdate: Update | null = update) {
    if (!selectedUpdate) return;
    restartDialog.close();
    if (update !== selectedUpdate || installingUpdate || downloadingUpdate || checkingUpdate) return;
    installingUpdate = true;
    try {
      if (!installedUpdate) {
        await selectedUpdate.install();
        installedUpdate = true;
      }
      await relaunchAfterUpdate();
    } catch (e) {
      showUpdateToast(installedUpdate ? `Could not restart after the update: ${String(e)}` : `Could not install update: ${String(e)}`, true);
      installingUpdate = false;
    }
  }

  const hookReinstall = $derived(hooksNeedReinstall());
  onMount(() => {
    if (!isWidget && isTauri()) {
      checkHooks();
      const hookTimer = setInterval(checkHooks, 30_000);
      return () => clearInterval(hookTimer);
    }
  });
  onMount(() => {
    if (!isWidget) void resolveVersionLabel().then((value) => (versionLabel = value));
    if (isWidget || !isTauri()) return;
    let disposed = false;
    let unlistenPeriodic: UnlistenFn | undefined;
    let unlistenNavigation: UnlistenFn | undefined;
    let unlistenManual: UnlistenFn | undefined;
    let navigationQueue = Promise.resolve();
    const openRequestedView = () => {
      navigationQueue = navigationQueue.then(async () => {
        const requested = await invoke<"dashboard" | "settings" | null>("take_navigation_request");
        if (requested === "dashboard") view = "dashboard";
        else if (requested === "settings") view = "settings";
      }).catch(() => {});
    };
    listen("navigation-requested", openRequestedView).then((stop) => {
      if (disposed) stop();
      else {
        unlistenNavigation = stop;
        openRequestedView();
      }
    }).catch(() => {});
    listen("periodic-update-available", () => void checkForUpdates()).then((stop) => {
      if (disposed) stop();
      else unlistenPeriodic = stop;
    }).catch(() => {});
    listen("check-for-updates", () => void checkForUpdates(true)).then((stop) => {
      if (disposed) stop();
      else unlistenManual = stop;
    }).catch(() => {});
    void checkForUpdates();
    return () => {
      disposed = true;
      unlistenPeriodic?.();
      unlistenManual?.();
      unlistenNavigation?.();
      clearTimeout(updateToastTimer);
      if (update && !installingUpdate && !downloadingUpdate) void update.close();
    };
  });
  const dateStorageKey = "token-tracker.date-range";
  function loadDateRange(): DateRange {
    try { return parseDateRange(localStorage.getItem(dateStorageKey)); }
    catch { return defaultDateRange(); }
  }
  const initialRange = loadDateRange();
  let range = $state<DateRange>(initialRange);
  let filter = $state<SessionFilter>({ ...defaultFilter(), from: initialRange.from, to: initialRange.to });
  const dashboardDateStorageKey = "token-tracker.dashboard-date-range";
  let cycles = $state<BillingCycleStarts>({});
  let dashboardRange = $state<DateRange>(parseDateRange(null, new Date(), { allowCycle: true, fallback: "this-cycle" }));
  try {
    const stored = localStorage.getItem(dashboardDateStorageKey);
    if (stored) dashboardRange = parseDateRange(stored, new Date(), { allowCycle: true, fallback: "this-cycle" });
  } catch { /* Storage may be unavailable. */ }
  function setCycles(next: BillingCycleStarts | undefined) {
    cycles = { ...(next ?? {}) };
    dashboardRange = resolveDateRange(dashboardRange, new Date(), cycles);
  }
  onMount(() => {
    let disposed = false;
    let unlisten: UnlistenFn | undefined;
    getSettings().then((s) => { if (!disposed) setCycles(s.settings.billingCycleStarts); }).catch(() => {});
    if (isTauri()) {
      listen<Settings>("settings-changed", (event) => setCycles(event.payload.billingCycleStarts))
        .then((stop) => { if (disposed) stop(); else unlisten = stop; })
        .catch(() => {});
    }
    return () => { disposed = true; unlisten?.(); };
  });
  function setDashboardRange(next: DateRange) {
    dashboardRange = next;
    try { localStorage.setItem(dashboardDateStorageKey, JSON.stringify(next)); } catch { /* Storage may be unavailable. */ }
  }
  function setRange(next: DateRange) {
    range = next;
    filter.from = next.from;
    filter.to = next.to;
    try { localStorage.setItem(dateStorageKey, JSON.stringify(next)); } catch { /* Storage may be unavailable. */ }
  }
  onMount(() => {
    const refresh = () => {
      setRange(resolveDateRange(range));
      setDashboardRange(resolveDateRange(dashboardRange, new Date(), cycles));
    };
    const timer = setInterval(refresh, 60_000);
    const onVisibility = () => { if (!document.hidden) refresh(); };
    document.addEventListener("visibilitychange", onVisibility);
    return () => { clearInterval(timer); document.removeEventListener("visibilitychange", onVisibility); };
  });
  let exportOpen = $state(false);
  const filtered = $derived(applyFilter(sessions, filter));
  const dashboardSessions = $derived(applyDashboardRange(sessions, dashboardRange, cycles));

  async function load() {
    loading = true;
    error = null;
    try {
      sessions = await listSessions();
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }
  if (!isWidget) load();

  let dbWarning = $state<string | null>(null);
  if (!isWidget) {
    getDbWarning()
      .then((w) => (dbWarning = w))
      .catch(() => {});
  }

  function open(s: SessionSummary) {
    selected = s;
    view = "detail";
  }
</script>

<svelte:head><title>{isWidget ? "Token Tracker" : `Token Tracker v${versionLabel}`}</title></svelte:head>

{#if isWidget}
  <Widget />
{:else}
<div class="app">
  <nav class="sidebar" aria-label="Main navigation">
    <button
      class="nav-button"
      class:active={view === "dashboard"}
      title="Dashboard"
      aria-label="Dashboard"
      aria-current={view === "dashboard" ? "page" : undefined}
      onclick={() => (view = "dashboard")}
    >
      <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect width="7" height="9" x="3" y="3" rx="1"/><rect width="7" height="5" x="14" y="3" rx="1"/><rect width="7" height="9" x="14" y="12" rx="1"/><rect width="7" height="5" x="3" y="16" rx="1"/></svg>
    </button>
    <button
      class="nav-button"
      class:active={view === "data" || view === "detail"}
      title="Data"
      aria-label="Data"
      aria-current={view === "data" || view === "detail" ? "page" : undefined}
      onclick={() => (view = "data")}
    >
      <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 9h18M3 14h18M9 9v11"/></svg>
    </button>
    <div class="sidebar-bottom">
      {#if update}
        <div class="update-control">
        <button
          class="nav-button update-button"
          class:update-ready={downloadedUpdate}
          title={downloadingUpdate ? `Downloading update ${update.version}` : installedUpdate ? "Restart application" : downloadedUpdate ? `Restart and install update ${update.version}` : `Download update ${update.version}`}
          aria-label={downloadingUpdate ? `Downloading update ${update.version}` : installedUpdate ? "Restart application" : downloadedUpdate ? `Restart and install update ${update.version}` : `Download update ${update.version}`}
          disabled={installingUpdate || downloadingUpdate || checkingUpdate}
          onclick={installUpdate}
        >
          <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3v12m-4-4 4 4 4-4"/><path d="M5 16v3a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-3"/></svg>
        </button>
          {#if downloadingUpdate}
            <svg class="download-progress" class:indeterminate={downloadPercent === null} viewBox="0 0 36 36" role="progressbar" aria-label="Update download progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow={downloadPercent === null ? undefined : Math.round(downloadPercent)}>
              <circle class="progress-track" cx="18" cy="18" r="16" />
              <circle class="progress-value" cx="18" cy="18" r="16" pathLength="100" stroke-dasharray={downloadPercent === null ? "25 75" : `${downloadPercent} 100`} />
            </svg>
          {/if}
        </div>
      {/if}
      <button
        class="nav-button"
        class:active={view === "settings"}
        title={hookReinstall ? "Settings: activity hooks need reinstalling" : "Settings"}
        aria-label={hookReinstall ? "Settings, activity hooks need reinstalling" : "Settings"}
        aria-current={view === "settings" ? "page" : undefined}
        onclick={() => (view = "settings")}
      >
        <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.73l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.38a2 2 0 0 0-.73-2.73l-.15-.09a2 2 0 0 1-1-1.73v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/></svg>
        {#if hookReinstall}<span class="attention-dot" aria-hidden="true"></span>{/if}
      </button>
    </div>
  </nav>
  <div class="app-body">
  {#if dbWarning}
    <div class="db-warning" role="alert">
      <span>{dbWarning}</span>
      <button class="icon" title="Dismiss" aria-label="Dismiss" onclick={() => (dbWarning = null)}
        >✕</button
      >
    </div>
  {/if}
  <main class="content" class:table-view={view === "data"}>
    {#if view === "settings"}
      <SettingsPanel {version} onpricing={load} oncheckupdates={() => void checkForUpdates(true)} {checkingUpdate} onsettings={(s) => setCycles(s.billingCycleStarts)} />
    {:else if view === "detail" && selected}
      <SessionDetail session={selected} onback={() => (view = "data")} />
    {:else if view === "data"}
      <FilterBar
        bind:filter
        {range}
        onrangechange={setRange}
        matched={filtered.length}
        total={sessions.length}
        {loading}
        onreload={load}
        onexport={() => (exportOpen = true)}
      />
      <div class="table-panel">
        <SessionList
          sessions={filtered}
          totalCount={sessions.length}
          {loading}
          {error}
          onopen={open}
        />
      </div>
    {:else}
      <div class="toolbar dashboard-toolbar">
        <DateRangePicker range={dashboardRange} onchange={setDashboardRange} cyclePresets {cycles} />
      </div>
      {#if loading}
        <div class="state">Loading sessions…</div>
      {:else if error}
        <div class="state error">Failed to load sessions: {error}</div>
      {:else}
        {#await import("./lib/components/ChartsView.svelte") then m}
          <m.default sessions={dashboardSessions} history={sessions} dateRange={dashboardRange} {cycles} />
        {:catch e}
          <div class="state error">Failed to load charts: {String(e)}</div>
        {/await}
      {/if}
    {/if}
  </main>
  </div>
  {#if exportOpen}
    <ExportModal {sessions} initial={filter} onclose={() => (exportOpen = false)} />
  {/if}
  {#if updateToast}
    <div class="update-toast" class:update-error={updateToastError} role={updateToastError ? "alert" : "status"}>{updateToast}</div>
  {/if}
  <dialog class="app-dialog restart-dialog" bind:this={restartDialog} aria-labelledby="restart-dialog-title" aria-describedby="restart-dialog-description">
    <h2 id="restart-dialog-title">Update ready</h2>
    <p id="restart-dialog-description">Version {update?.version} is ready. Restart and install the update now?</p>
    <div class="restart-actions">
      <button onclick={() => restartDialog.close()}>Later</button>
      <button class="primary" onclick={() => void finishUpdate()}>Restart and install</button>
    </div>
  </dialog>
  <dialog class="check-result-dialog" bind:this={checkResultDialog} aria-labelledby="check-result-title" aria-describedby="check-result-description" onclick={(e) => { if (e.target === checkResultDialog) checkResultDialog.close(); }}>
    <div class="check-result-body">
      <h2 id="check-result-title">{checkResultError ? "Update check failed" : "Updates"}</h2>
      <p id="check-result-description" class:update-error={checkResultError}>{checkResultMessage}</p>
      <div class="restart-actions"><button class="primary" onclick={() => checkResultDialog.close()}>OK</button></div>
    </div>
  </dialog>
</div>
{/if}

<style>
  .table-view { display: flex; flex-direction: column; overflow: hidden; padding-bottom: 16px; }
  .table-panel { display: flex; flex-direction: column; flex: 1; min-height: 0; }
  .db-warning {
    display: flex;
    align-items: flex-start;
    gap: 0.75rem;
    padding: 0.5rem 1rem;
    background: var(--warn-bg);
    color: var(--warn);
    border-bottom: 1px solid var(--border);
    font-size: 0.9em;
  }
  .db-warning span {
    flex: 1;
    overflow-wrap: anywhere;
  }
  .update-toast { position: fixed; right: 20px; bottom: 20px; z-index: 10; padding: 10px 14px; border: 1px solid var(--border); border-radius: 8px; background: var(--surface-2); color: var(--text); box-shadow: 0 8px 24px #0005; }
  .update-toast.update-error { color: var(--danger); background: var(--danger-bg); }
  .update-control { position: relative; width: 36px; height: 36px; }
  button.update-button { color: var(--accent); }
  button.update-button.update-ready { padding: 7px; background: transparent; border: 1px solid var(--accent); color: var(--accent); }
  button.update-button.update-ready:hover:not(:disabled) { background: var(--surface-2); }
  button.update-button:disabled { opacity: 1; }
  .update-control .download-progress { pointer-events: none; position: absolute; inset: 0; width: 36px; height: 36px; fill: none; stroke-width: 2; transform: rotate(-90deg); }
  .progress-track { stroke: var(--border); }
  .progress-value { stroke: var(--accent); stroke-linecap: round; }
  .download-progress.indeterminate { animation: progress-spin 1s linear infinite; }
  .restart-dialog p { margin: 0; color: var(--muted); line-height: 1.5; }
  .check-result-dialog { width: min(400px, calc(100vw - 32px)); padding: 0; color: var(--text); background: var(--surface); border: 1px solid var(--border); border-radius: 12px; box-shadow: 0 16px 48px #0005; }
  .check-result-dialog::backdrop { background: #0009; }
  .check-result-body { padding: 22px; }
  .check-result-dialog h2 { margin: 0 0 8px; font-size: 16px; }
  .check-result-dialog p { margin: 0; color: var(--muted); line-height: 1.5; }
  .check-result-dialog p.update-error { color: var(--danger); }
  .restart-actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 20px; }
  @keyframes progress-spin { to { transform: rotate(270deg); } }
  @media (prefers-reduced-motion: reduce) { .download-progress.indeterminate { animation: none; } }
</style>
