<script lang="ts">
  import { onMount } from "svelte";
  import HarnessIcon from "../lib/components/HarnessIcon.svelte";
  import { SOURCE_LABEL } from "../lib/sourceLabels";
  import { fmtCompact, fmtUsd } from "../lib/format";
  import { version } from "../../package.json";
  import { amount, quotaColor, quotaTextColor, type WidgetThresholds } from "../lib/widgetQuota";
  import type { Source, QuotaWindow } from "../lib/types";

  type WindowData = Pick<QuotaWindow, "label" | "usedPercent" | "resetsAt">;
  type Row = {
    id: Source;
    windows: WindowData[];
    last: string | null;
    status: string;
    usage: Record<string, { tokens: number | null; cost: number | null; coverage: string }>;
  };
  type Activity = { id?: string; source: Source; project: string; title: string; branch?: string; state: "input" | "running" | "background" | "out_of_usage"; since: string };
  type Snapshot = {
    activities?: Activity[];
    version: number;
    rows: Row[];
    updated: string;
    remaining: boolean;
    thresholds: WidgetThresholds;
  };
  let { challenge }: { challenge: string } = $props();
  const standalone = (navigator as Navigator & { standalone?: boolean }).standalone === true;
  let data = $state<Snapshot>();
  let status = $state("Loading");
  let pairing = $state(false);
  let pending = $state(false);
  let characters = $state<string[]>(Array(8).fill(""));
  const fields: HTMLInputElement[] = [];
  const code = $derived(characters.every(Boolean)
    ? characters.slice(0, 4).join("") + "-" + characters.slice(4).join("")
    : "");

  function focusField(index: number) {
    const field = fields[Math.max(0, Math.min(7, index))];
    field.focus();
    field.select();
  }

  function replaceCode(text: string) {
    const raw = text.replace(/[^a-zA-Z0-9]/g, "").toUpperCase().slice(0, 8);
    characters = Array.from({ length: 8 }, (_, i) => raw[i] ?? "");
    focusField(raw.length);
  }

  function removeCharacter(index: number, backward: boolean) {
    const target = backward && !characters[index] ? Math.max(0, index - 1) : index;
    characters[target] = "";
    focusField(index - 1);
  }

  function enterCharacter(index: number, field: HTMLInputElement, event: Event) {
    const input = event as InputEvent;
    if (input.inputType?.startsWith("delete") || !field.value) {
      removeCharacter(index, input.inputType !== "deleteContentForward");
      return;
    }
    const value = input.data ?? field.value;
    if (value.length > 1) {
      replaceCode(value);
      field.value = characters[index];
      return;
    }
    if (/^[a-zA-Z0-9]$/.test(value)) {
      characters[index] = value.toUpperCase();
      focusField(index + 1);
    }
    field.value = characters[index];
  }
  let now = $state(Date.now());
  let disconnectedAt = $state<number | null>(null);
  let browserOnline = $state(navigator.onLine);
  let networkLost = $state(!navigator.onLine);
  let dialog: HTMLDialogElement;
  let backdropPress = false;
  function outsideDialog(event: MouseEvent | PointerEvent, target: HTMLDialogElement = dialog) {
    const bounds = target.getBoundingClientRect();
    return event.clientX < bounds.left || event.clientX > bounds.right ||
      event.clientY < bounds.top || event.clientY > bounds.bottom;
  }
  let stream: EventSource | undefined;
  let retry: number;
  let watchdog: number;
  let generation = 0;
  const shownVersion = document.querySelector<HTMLMetaElement>('meta[name="display-version"]')?.content || version;
  const loadedBuild = document.querySelector<HTMLMetaElement>('meta[name="display-build"]')?.content;
  const media = matchMedia("(prefers-color-scheme: dark)");
  let dark = $state(media.matches);
  let theme = $state(localStorage.theme || "System");
  let layout = $state(localStorage.layout === "Rings" ? "Rings" : "Card");
  let showActivities = $state(localStorage.showActivities !== "false");
  let period = $state(localStorage.period || "Today");
  let interval = $state([5, 10, 15, 20, 25, 30].includes(Number(localStorage.carouselInterval)) ? Number(localStorage.carouselInterval) : 10);
  let page = $state(0);
  let lastInteraction = Date.now();
  let touchStart = 0;
  let touchStartX = 0;
  let interacting = false;
  let ignoreDialog: HTMLDialogElement;
  let ignoreBackdropPress = false;
  let ignoreTarget = $state<{ id: string; project: string; shortId: string } | null>(null);
  let ignoreOpen = $state(false);
  let ignoreRow: HTMLElement | null = null;
  let ignoreOpenedAt = 0;
  let ignoredIds = $state<string[]>([]);
  const HOLD_MS = 500;
  const HOLD_SLOP = 10;
  let hold: { pointerId: number; x: number; y: number; timer: ReturnType<typeof setTimeout> } | null = null;
  let suppressClick = false;
  function cancelHold() {
    if (hold) clearTimeout(hold.timer);
    hold = null;
  }
  function askIgnore(row: HTMLElement, activity: { id?: string; project: string }, held = false) {
    if (!activity.id) return;
    ignoreRow = row;
    ignoreTarget = { id: activity.id, project: activity.project, shortId: activity.id.slice(0, 6) };
    ignoreOpen = true;
    ignoreOpenedAt = held ? Date.now() : 0;
    ignoreDialog.showModal();
    interact();
  }
  function rowKey(event: KeyboardEvent, activity: { id?: string; project: string }) {
    if (event.target !== event.currentTarget) return;
    if (event.key === "Enter" || event.key === " " || event.key === "ContextMenu") {
      event.preventDefault();
      askIgnore(event.currentTarget as HTMLElement, activity);
    }
  }
  function rowDown(event: PointerEvent, activity: { id?: string; project: string }) {
    suppressClick = false;
    if (!activity.id || (event.pointerType === "mouse" && event.button !== 0)) return;
    const row = event.currentTarget as HTMLElement;
    cancelHold();
    hold = {
      pointerId: event.pointerId, x: event.clientX, y: event.clientY,
      timer: setTimeout(() => {
        hold = null;
        suppressClick = true;
        askIgnore(row, activity, true);
      }, HOLD_MS),
    };
  }
  function rowMove(event: PointerEvent) {
    if (hold && event.pointerId === hold.pointerId && Math.hypot(event.clientX - hold.x, event.clientY - hold.y) > HOLD_SLOP) cancelHold();
  }
  function rowClick() {
    suppressClick = false;
  }
  async function ignoreActivity(id: string) {
    if (!ignoredIds.includes(id)) ignoredIds = [...ignoredIds, id];
    try {
      const response = await post("/activities/ignore", { id });
      if (!response.ok) throw Error();
    } catch {
      ignoredIds = ignoredIds.filter(value => value !== id);
    }
  }
  let wheelAt = 0;
  let settingsOpen = $state(false);
  function navigate(delta: number) {
    page = (Math.min(page, rows.length - 2) + delta + rows.length - 1) % (rows.length - 1);
    lastInteraction = Date.now();
  }
  function interact() { lastInteraction = Date.now(); }
  function isScrollableContent(target: EventTarget | null) {
    const element = target instanceof Element ? target : null;
    if (element?.closest(".activities")) return true;
    const quota = element?.closest(".quota-content");
    return !!quota && quota.scrollHeight > quota.clientHeight;
  }

  let order = $state<Source[]>(JSON.parse(localStorage.order || "[]"));
  let rows = $derived([...(data?.rows ?? [])].sort((a, b) => order.indexOf(a.id) - order.indexOf(b.id)));
  let visibleRows = $derived(rows.length > 2 ? rows.slice(Math.min(page, rows.length - 2), Math.min(page, rows.length - 2) + 2) : rows);
  $effect(() => { if (page > Math.max(0, rows.length - 2)) page = Math.max(0, rows.length - 2); });
  let awake = $state(localStorage.awake === "true");
  const wakeSupported = !!navigator.wakeLock;
  let wake: WakeLockSentinel | undefined;
  let wakeError = $state(false);
  let stale = $derived(data && (status !== "Connected" || now - Date.parse(data.updated) > 125000));
  const connectionLabel = $derived(status + (stale ? " · Stale" : ""));
  const disconnectedFor = $derived(disconnectedAt === null ? 0 : now - disconnectedAt);
  const offlineDisplay = $derived(networkLost || !browserOnline || disconnectedFor >= 60 * 60_000);
  const disabledDisplay = $derived(offlineDisplay || disconnectedFor >= 5 * 60_000);
  const zeroQuotas = $derived(offlineDisplay || disconnectedFor >= 15 * 60_000);

  $effect(() => {
    document.documentElement.dataset.theme = (
      theme === "System" ? (dark ? "dark" : "light") : theme
    ).toLowerCase();
    Object.assign(localStorage, {
      theme,
      layout,
      carouselInterval: String(interval),
      showActivities: String(showActivities),
      period,
      order: JSON.stringify(order),
      awake: String(awake),
    });
  });
  async function lock() {
    await wake?.release();
    wakeError = false;
    if (awake && !document.hidden && navigator.wakeLock) {
      try {
        wake = await navigator.wakeLock.request("screen");
      } catch {
        wakeError = true;
      }
    }
  }
  function stop() {
    generation++;
    clearTimeout(retry);
    clearTimeout(watchdog);
    stream?.close();
  }
  function receive(value: Snapshot | null) {
    if (!browserOnline || !navigator.onLine) {
      networkLost = true;
      offline();
      return;
    }
    clearTimeout(watchdog);
    watchdog = window.setTimeout(offline, 130000);
    if (!value) {
      status = "Loading";
      return;
    }
    if (value.version !== 1) {
      stop();
      data = undefined;
      status = "Incompatible version · Reload display";
      return;
    }
    disconnectedAt = null;
    networkLost = false;
    status = "Connected";
    data = value;
    const present = new Set((value.activities ?? []).map((activity) => activity.id));
    if (ignoredIds.some((id) => !present.has(id))) ignoredIds = ignoredIds.filter((id) => present.has(id));
    order = [...new Set([...order, ...value.rows.map((r) => r.id)])];
  }
  function offline() {
    stop();
    if (disconnectedAt === null) disconnectedAt = Date.now();
    now = Date.now();
    status = "Offline";
    retry = window.setTimeout(connect, document.hidden ? 30000 : 2000);
  }
  async function connect() {
    if (!browserOnline || !navigator.onLine) {
      networkLost = true;
      offline();
      return;
    }
    stop();
    const id = generation;
    try {
      const response = await fetch("/snapshot" + (showActivities ? "?activities=1" : ""), { cache: "no-store", signal: AbortSignal.timeout(5000) });
      if (id !== generation) return;
      if (response.status === 401) {
        data = undefined;
        dialog.close();
        pairing = true;
        status = localStorage.paired ? "Access revoked · Pair again" : "";
        return;
      }
      if (!response.ok) throw Error();
      const serverBuild = response.headers.get("x-display-build");
      if (loadedBuild && serverBuild && loadedBuild !== serverBuild) {
        // Guard against a stale document being returned repeatedly on reload.
        if (sessionStorage.displayReload !== serverBuild) {
          sessionStorage.displayReload = serverBuild;
          location.reload();
          return;
        }
      } else if (loadedBuild && loadedBuild === serverBuild) {
        sessionStorage.removeItem("displayReload");
      }
      const value = await response.json();
      if (id !== generation) return;
      receive(value);
      if (id !== generation) return;
      stream = new EventSource("/events" + (showActivities ? "?activities=1" : ""));
      stream.onmessage = (e) => {
        if (id === generation) receive(JSON.parse(e.data));
      };
      stream.onerror = () => {
        if (id === generation) offline();
      };
    } catch {
      if (id === generation) offline();
    }
  }
  const post = (path: string, value: unknown = "") =>
    fetch(path, {
      method: "POST",
      headers: { "Content-Type": "application/json", "X-Display": "1" },
      body: JSON.stringify(value),
    });
  async function pair(value: string) {
    stop();
    pairing = pending = true;
    status = "Waiting for desktop approval…";
    try {
      if (!(await post("/pair", value)).ok) throw Error();
      localStorage.paired = "1";
      pairing = false;
      status = "Loading";
      connect();
    } catch {
      status = "Invalid, expired or declined. Request a new code and try again.";
    } finally {
      pending = false;
      characters = Array(8).fill("");
    }
  }
  let reloading = $state(false);
  let reloadFailed = $state(false);

  async function reloadFromDesktop() {
    reloading = true;
    reloadFailed = false;
    try {
      // Keep the current page usable if the desktop is unreachable.
      const response = await fetch(location.pathname, {
        cache: "no-store",
        signal: AbortSignal.timeout(5000),
      });
      if (!response.ok) throw Error();
      location.reload();
    } catch {
      reloadFailed = true;
      reloading = false;
    }
  }

  async function disconnect() {
    try {
      const r = await post("/disconnect");
      if (!r.ok && r.status !== 401) throw Error();
      stop();
      delete localStorage.paired;
      data = undefined;
      pairing = true;
      status = "";
      dialog.close();
    } catch {
      status = "Unable to disconnect";
      dialog.close();
    }
  }
  onMount(() => {
    const change = () => (dark = media.matches);
    const resume = () => {
      if (!document.hidden) {
        lock();
        if (!pairing) connect();
      }
    };
    const networkOnline = () => {
      browserOnline = true;
      resume();
    };
    const networkOffline = () => {
      browserOnline = false;
      networkLost = true;
      if (!pairing) offline();
    };
    const restorePage = (event: PageTransitionEvent) => {
      if (event.persisted) resume();
    };
    const releaseInteraction = () => { interacting = false; interact(); };
    window.addEventListener("pointerup", releaseInteraction);
    window.addEventListener("pointercancel", releaseInteraction);
    media.addEventListener("change", change);
    document.addEventListener("visibilitychange", resume);
    window.addEventListener("online", networkOnline);
    window.addEventListener("offline", networkOffline);
    window.addEventListener("pageshow", restorePage);
    const timer = setInterval(() => {
      now = Date.now();
      if (rows.length > 2 && !document.hidden && !settingsOpen && !ignoreOpen && !interacting && now - lastInteraction >= interval * 1000) navigate(1);
    }, 1000);
    lock();
    if (challenge) pair(challenge);
    else connect();
    return () => {
      stop();
      clearInterval(timer);
      wake?.release();
      window.removeEventListener("pointerup", releaseInteraction);
      window.removeEventListener("pointercancel", releaseInteraction);
      media.removeEventListener("change", change);
      document.removeEventListener("visibilitychange", resume);
      window.removeEventListener("online", networkOnline);
      window.removeEventListener("offline", networkOffline);
      window.removeEventListener("pageshow", restorePage);
    };
  });

  function move(from: number, to: number) {
    const visible = rows.map((r) => r.id);
    visible.splice(to, 0, ...visible.splice(from, 1));
    const active = new Set(visible);
    order = order.map((id) => (active.has(id) ? visible.shift()! : id));
  }
  let drag = -1;
  function elapsed(since: string, time: number) {
    const minutes = Math.max(0, Math.floor((time - Date.parse(since)) / 60000)) || 0;
    const days = Math.floor(minutes / 1440);
    const hours = Math.floor((minutes % 1440) / 60);
    const remainder = minutes % 60;
    return [days && `${days}d`, hours && `${hours}h`, (remainder || (!days && !hours)) && `${remainder}m`].filter(Boolean).join(" ");
  }
  function reset(value: string | null, time: number) {
    if (!value) return "";
    const m = Math.ceil((Date.parse(value) - time) / 60000);
    if (!(m > 0)) return "";
    const h = Math.floor(m / 60);
    return (
      "Resets in " +
      (h >= 24 ? Math.floor(h / 24) + "d " + (h % 24) + "h" : h ? h + "h " + (m % 60) + "m" : m + "m")
    );
  }
  const clock = (iso: string) => new Date(iso).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  function displayedWindows(row: Row): WindowData[] {
    if (!zeroQuotas) return row.windows;
    const windows = [...row.windows];
    for (const label of ["Session", "Weekly"]) {
      if (!windows.some((window) => window.label === label)) {
        windows.push({ label, usedPercent: 0, resetsAt: null });
      }
    }
    return windows;
  }
  function quotaAmount(window: WindowData) {
    return zeroQuotas && ["Session", "Weekly"].includes(window.label)
      ? 0 : amount(window.usedPercent, !!data?.remaining);
  }
  function activityState(activity: Activity, row: Row): Activity["state"] {
    if (activity.state !== "running" || row.status !== "live" || stale) return activity.state;
    const exhausted = row.windows.some((window) =>
      ["Session", "Weekly"].includes(window.label) && window.usedPercent >= 100 &&
      (!window.resetsAt || Date.parse(window.resetsAt) > now),
    );
    return exhausted ? "out_of_usage" : activity.state;
  }
  function tokens(n: number | null) {
    return n == null ? "—" : fmtCompact(n).replace(/([KMB])?$/, " $1Tok");
  }
</script>

{#snippet usage(row: Row)}
  {@const u = row.usage[period]}
  <div class="usage"><span>Usage</span><strong>{offlineDisplay ? "Offline" : `${tokens(u.tokens)} · ${fmtUsd(u.cost)}`}</strong></div>
  {#if !offlineDisplay && u.coverage === "partial"}<small>Partial pricing</small>{/if}
{/snippet}
{#snippet name(row: Row)}
  <h2><HarnessIcon source={row.id} />{SOURCE_LABEL[row.id]}</h2>
  {#if row.status !== "live"}
    <small class="warning">
      {row.status === "auth"
        ? "Sign in on desktop"
        : row.status === "empty"
          ? "No quota data"
          : "Refresh failed"}
      {row.last ? "· Stale · " + clock(row.last) : ""}
    </small>
  {/if}
{/snippet}
{#snippet meter(w: WindowData)}
  {@const pct = quotaAmount(w)}
  <div class="meter">
    <div>
      {#if layout !== "Table"}{w.label}{/if} <b
        style:color={disabledDisplay ? "var(--muted)" : quotaTextColor(w.usedPercent, data?.thresholds)}>{Math.round(pct)}%</b
      >
    </div>
    {#if layout !== "Rings"}<div class="track">
        <div style:width={pct + "%"} style:background={disabledDisplay ? "var(--muted)" : quotaColor(w.usedPercent, data?.thresholds)}></div>
      </div>{/if}
    {#if !offlineDisplay}<small>{reset(w.resetsAt, now)}</small>{/if}
  </div>
{/snippet}

<div class="display" class:standalone>
  <header>
    <h1>Token Tracker</h1>
    {#if !pairing}
      <div class="connection">
        {#if status === "Offline"}
          <button class="dashboard-icon-button reconnect" aria-label="Reconnect" title="Reconnect" onclick={connect}>
            <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" width="20" height="20">
              <g>
                <path d="M18.5 12a6.5 6.5 0 0 0-11-4.6L6 9" />
                <path d="M6 6v3h3" />
              </g>
              <g transform="rotate(180 12 12)">
                <path d="M18.5 12a6.5 6.5 0 0 0-11-4.6L6 9" />
                <path d="M6 6v3h3" />
              </g>
            </svg>
          </button>
        {/if}
        <span role="status" class:warning={stale} class:offline={status === "Offline"} class:compact={!!data} title={connectionLabel}>
          <span class="label">{connectionLabel}</span>
        </span>
      </div>
    {/if}
    {#if data}
      <button class="dashboard-icon-button" aria-label="Settings" title="Settings" onclick={() => { settingsOpen = true; dialog.showModal(); }}>
        <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.73l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.38a2 2 0 0 0-.73-2.73l-.15-.09a2 2 0 0 1-1-1.73v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/></svg>
      </button>
    {/if}
  </header>
  {#if pairing}
    <form
      onsubmit={(e) => {
        e.preventDefault();
        if (!pending && code.length === 9) pair(code);
      }}
    >
      <h2>Pair display</h2>
      {#if !pending}
        <p>
          Open Settings → Remote Display on your computer. For Home Screen use, install first and enter a fresh
          code in the app.
        </p>
        <div role="group" aria-labelledby="pairing-label">
          <div id="pairing-label">Pairing code</div>
          <div class="pairing-code">
            {#each characters as char, i}
              {#if i === 4}<span aria-hidden="true">-</span>{/if}
              <input
                bind:this={fields[i]}
                aria-label={`Character ${i + 1} of 8`}
                type="text"
                autocapitalize="characters"
                spellcheck="false"
                autocomplete={i === 0 ? "one-time-code" : "off"}
                value={char}
                onfocus={(e) => e.currentTarget.select()}
                onkeydown={(e) => {
                  if (e.key === "Backspace" || e.key === "Delete") {
                    e.preventDefault();
                    removeCharacter(i, e.key === "Backspace");
                  }
                }}
                onbeforeinput={(e) => {
                  if (e.cancelable && e.inputType.startsWith("delete")) {
                    e.preventDefault();
                    removeCharacter(i, e.inputType !== "deleteContentForward");
                  }
                }}
                oninput={(e) => enterCharacter(i, e.currentTarget, e)}
                onpaste={(e) => {
                  if (!e.clipboardData) return;
                  e.preventDefault();
                  replaceCode(e.clipboardData.getData("text/plain"));
                }}
              />
            {/each}
          </div>
        </div>
        <button class="primary" disabled={code.length !== 9}>Pair display</button>
        <small>Or scan the desktop QR code with your camera.</small>
      {/if}
      <p role="status">{status}</p>
    </form>
  {:else if data}
    {#if !rows.length}<p>No visible harnesses</p>
    {:else}
      <div class="carousel" class:multiple={rows.length > 2}>
      <div role="region" aria-label="Harness cards" class="cards" class:single={rows.length === 1} class:vertical={rows.length > 2}
        onpointerdown={() => { interacting = true; interact(); }} onscroll={() => { cancelHold(); interact(); }} onwheel={(event) => {
          interact();
          if (rows.length <= 2) return;
          const horizontal = matchMedia("(orientation: landscape)").matches;
          const delta = horizontal && Math.abs(event.deltaX) > Math.abs(event.deltaY) ? event.deltaX : event.deltaY;
          if (isScrollableContent(event.target) && !(horizontal && Math.abs(event.deltaX) > Math.abs(event.deltaY))) return;
          if (Math.abs(delta) > 5) { event.preventDefault(); const time = Date.now(); if (time - wheelAt > 600) navigate(delta > 0 ? 1 : -1); wheelAt = time; }
        }}
        ontouchstart={(event) => { interact(); touchStart = event.touches[0].clientY; touchStartX = event.touches[0].clientX; }}
        ontouchend={(event) => {
          if (rows.length <= 2) return;
          const horizontal = matchMedia("(orientation: landscape)").matches;
          const dx = touchStartX - event.changedTouches[0].clientX;
          const dy = touchStart - event.changedTouches[0].clientY;
          if (horizontal ? Math.abs(dx) <= Math.abs(dy) : isScrollableContent(event.target)) return;
          const distance = horizontal ? dx : dy;
          if (Math.abs(distance) > 40) navigate(distance > 0 ? 1 : -1);
        }}>
        {#each visibleRows as row (row.id)}
          {@const windows = displayedWindows(row)}
          {@const activities = showActivities && !stale ? (data.activities ?? []).filter(a => a.source === row.id && !(a.id && ignoredIds.includes(a.id))).sort((a, b) => Number(b.state === "input") - Number(a.state === "input")) : []}
          <article class:disabled={disabledDisplay} style:--harness={"var(--" + row.id + ")"}>
            <div class="quota-content">
            {@render name(row)}
            {#if layout === "Rings"}
              {#each Array.from({ length: Math.ceil(windows.length / 2) }, (_, i) => windows.slice(i * 2, i * 2 + 2)) as pair}
                <div class="ring-row">
                  <svg viewBox="0 0 44 44" aria-hidden="true">
                    {#if pair.length === 1}
                      <circle class="ring-track" cx="22" cy="22" r="17" />
                      {#if quotaAmount(pair[0]) > 0}<circle class="ring-fill" stroke={disabledDisplay ? "var(--muted)" : quotaColor(pair[0].usedPercent, data.thresholds)} cx="22" cy="22" r="17" pathLength="100" transform="rotate(-90 22 22)" stroke-dasharray={quotaAmount(pair[0]) + " 100"} />{/if}
                    {:else}
                      {#each pair as w, i}
                        {@const path = i === 0 ? "M 6.1 16 A 17 17 0 0 1 37.9 16" : "M 37.9 28 A 17 17 0 0 1 6.1 28"}
                        <path class="ring-track" d={path} pathLength="100" />
                        {#if quotaAmount(w) > 0}<path class="ring-fill" d={path} pathLength="100" stroke={disabledDisplay ? "var(--muted)" : quotaColor(w.usedPercent, data.thresholds)} stroke-dasharray={quotaAmount(w) + " 100"} />{/if}
                      {/each}
                    {/if}
                  </svg>
                  <div class="ring-details">{#each pair as w}{@render meter(w)}{/each}</div>
                </div>
              {/each}
            {:else}
              {#each windows as w}{@render meter(w)}{/each}
            {/if}
            {@render usage(row)}
            </div>
            {#if showActivities}
              <section class="activities" aria-label="Active sessions" onscroll={cancelHold}>
                <div class="activity-heading"><strong>Active sessions</strong><span>{activities.length || "None"}</span></div>
                {#each activities as activity}
                  {@const state = activityState(activity, row)}
                  {@const shortId = activity.id?.slice(0, 6)}
                  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
                  <!-- Long press (touch, pen, mouse) or Enter, Space or ContextMenu on the focused row opens the ignore dialog. -->
                  <div class="activity-row" role="group" tabindex={activity.id ? 0 : undefined} aria-label={activity.project + " " + (shortId ?? "") + ", press and hold or Enter to ignore"}
                    onkeydown={(event) => rowKey(event, activity)}
                    onpointerdown={(event) => rowDown(event, activity)}
                    onpointermove={rowMove}
                    onpointerup={cancelHold}
                    onpointercancel={cancelHold}
                    onpointerleave={cancelHold}
                    onclick={rowClick}
                    oncontextmenu={(event) => event.preventDefault()}
                    ontouchend={(event) => event.stopPropagation()}>
                    <div class="activity">
                      <svg class="activity-icon" class:running={state === "running"} class:background={state === "background"} class:warning={state === "input" || state === "out_of_usage"} viewBox="0 0 24 24" fill="none" stroke="currentColor" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d={state === "input" || state === "out_of_usage" ? "M12 7v6m0 3v1" : state === "running" ? "M10 8l6 4-6 4z" : "M12 7v5l3 2"} /></svg>
                      <div class="activity-copy"><strong class="activity-project">{activity.project}</strong><span class="activity-sub">{#if activity.branch}<small class="activity-branch" title={activity.branch}><bdi>{activity.branch}</bdi></small>{:else}<small class="activity-label">{activity.title === "Session " + shortId ? "Session" : activity.title}</small>{#if shortId}<small class="activity-id">{shortId}</small>{/if}{/if}</span><small class="activity-state" class:background={state === "background"} class:warning={state === "input" || state === "out_of_usage"}>{state === "input" ? "Needs input" : state === "out_of_usage" ? "Out of usage" : state === "background" ? "Background task" : "Running"}</small></div>
                      <small class="activity-elapsed">{elapsed(activity.since, now)}</small>
                    </div>
                  </div>
                {/each}
              </section>
            {/if}
          </article>
        {/each}
      </div>
      {#if rows.length > 2}
        <nav class="carousel-dots" aria-label="Harness pages">
          {#each Array.from({ length: rows.length - 1 }) as _, i}
            <button type="button" aria-label={`Show harnesses ${i + 1} and ${i + 2}`} aria-current={page === i ? "true" : undefined} onclick={() => { page = i; interact(); }}><span></span></button>
          {/each}
        </nav>
      {/if}
      </div>
    {/if}
    <footer>
      <span class="version">v{shownVersion}</span>
      <span>Updated {clock(data.updated)}</span>
    </footer>
  {/if}
</div>

<dialog bind:this={dialog} aria-label="Settings" onclose={() => { settingsOpen = false; interact(); }}
  onpointerdown={(event) => { backdropPress = outsideDialog(event); }}
  onpointercancel={() => { backdropPress = false; }}
  onclick={(event) => {
    if (backdropPress && outsideDialog(event)) dialog.close();
    backdropPress = false;
  }}>
  <header>
    <h2>Settings</h2>
    <button aria-label="Close" onclick={() => dialog.close()}>×</button>
  </header>
  <div class="segments">
    {#each ["Card", "Rings"] as option}
      <button aria-pressed={layout === option} onclick={() => (layout = option)}>{option === "Card" ? "Progress bar" : "Ring"}</button>
    {/each}
  </div>
  <label class="awake">Show active sessions <input class="switch" type="checkbox" role="switch" checked={showActivities} onchange={(event) => { showActivities = event.currentTarget.checked; if (!pairing) connect(); }} /></label>
  <label class="awake">Autoscroll interval <select aria-label="Autoscroll interval" bind:value={interval} onchange={interact}>{#each [5, 10, 15, 20, 25, 30] as seconds}<option value={seconds}>{seconds}s</option>{/each}</select></label>
  <label class="awake" for="usage-period">Usage period
    <select id="usage-period" bind:value={period}>
      {#each ["Today", "Week", "Month", "Billing"] as option}<option value={option}>{option}</option>{/each}
    </select>
  </label>
  <div class="prefs">
    <div>
      <h3>Harness order</h3>
      {#each rows as row, i}
        <div
          class="order"
          role="group"
          aria-label={SOURCE_LABEL[row.id]}
          ondragover={(e) => e.preventDefault()}
          ondrop={() => {
            if (drag >= 0) move(drag, i);
            drag = -1;
          }}
        >
          <span
            draggable="true"
            role="button"
            tabindex="-1"
            aria-label="Drag to reorder"
            ondragstart={(e) => {
              drag = i;
              e.dataTransfer?.setData("text/plain", row.id);
            }}
            ondragend={() => (drag = -1)}
          >
            ⠿
          </span>
          {SOURCE_LABEL[row.id]}
          <button disabled={!i} aria-label={"Move " + row.id + " up"} onclick={() => move(i, i - 1)}>
            ↑
          </button>
          <button
            disabled={i === rows.length - 1}
            aria-label={"Move " + row.id + " down"}
            onclick={() => move(i, i + 1)}
          >
            ↓
          </button>
        </div>
      {/each}
    </div>
  </div>
  <h3>Theme</h3>
  <div class="segments">
    {#each ["System", "Light", "Dark"] as option}
      <button aria-pressed={theme === option} onclick={() => (theme = option)}>{option}</button>
    {/each}
  </div>
  <label class="awake">
    Keep awake <input class="switch" type="checkbox" role="switch" bind:checked={awake} disabled={!wakeSupported} onchange={() => setTimeout(lock)} />
  </label>
  {#if !wakeSupported}
    <small>{!window.isSecureContext ? "Keep awake requires HTTPS or localhost." : "Keep awake is not supported by this browser."}</small>
  {:else if wakeError}
    <p class="warning" role="alert">Wake lock unavailable</p>
  {/if}
  <div class="actions">
    <button onclick={reloadFromDesktop} disabled={reloading}>
      <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 7v5h-5M4 17v-5h5"/><path d="M5.5 9A7 7 0 0 1 18 7l2 5M4 12l2 5a7 7 0 0 0 12.5-2"/></svg>
      {reloading ? "Refreshing…" : "Refresh"}
    </button>
    <button onclick={disconnect} disabled={reloading}><svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M10 17l5-5-5-5M15 12H3"/><path d="M12 3h7a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-7"/></svg>Disconnect</button>
  </div>
  {#if reloadFailed}
    <p class="warning" role="alert">Cannot reach the desktop. Check sharing and try again.</p>
  {/if}
</dialog>

<dialog bind:this={ignoreDialog} class="confirm" aria-labelledby="ignore-title" aria-describedby="ignore-body"
  onclose={() => { ignoreOpen = false; interact(); if (ignoreRow?.isConnected) ignoreRow.focus(); ignoreRow = null; }}
  onpointerdown={(event) => { ignoreBackdropPress = outsideDialog(event, ignoreDialog); }}
  onpointercancel={() => { ignoreBackdropPress = false; }}
  onclickcapture={(event) => {
    // The click synthesized when the opening long press is released lands on the new dialog; drop it.
    if (ignoreOpenedAt && Date.now() - ignoreOpenedAt < 400) { event.stopPropagation(); event.preventDefault(); ignoreBackdropPress = false; }
  }}
  onclick={(event) => {
    if (ignoreBackdropPress && outsideDialog(event, ignoreDialog)) ignoreDialog.close();
    ignoreBackdropPress = false;
  }}>
  <h2 id="ignore-title">Ignore this session?</h2>
  {#if ignoreTarget}
    <p id="ignore-body"><strong>{ignoreTarget.project} · {ignoreTarget.shortId}</strong><br />It is hidden on all paired displays until restored in desktop Settings.</p>
  {/if}
  <div class="actions confirm-actions">
    <button type="button" onclick={() => ignoreDialog.close()}>Cancel</button>
    <button type="button" class="primary" onclick={() => { const target = ignoreTarget; ignoreDialog.close(); if (target) ignoreActivity(target.id); }}>Ignore</button>
  </div>
</dialog>

<style>
  :global(body) { user-select: none; -webkit-user-select: none; -webkit-touch-callout: none; }
  :global(input, textarea) { user-select: text; -webkit-user-select: text; }
  dialog select { height: var(--control-height); width: calc(3 * var(--nav-button-size)); }
  .actions button { height: var(--control-height); display: inline-flex; align-items: center; gap: var(--space-2); }
  .actions svg { width: var(--space-4); height: var(--space-4); flex: none; }
  dialog .switch { appearance: none; flex: none; width: var(--nav-button-size); height: calc(var(--space-4) + var(--space-1)); margin: 0; border: 1px solid var(--muted); border-radius: var(--nav-button-size); background: var(--muted); cursor: pointer; }
  dialog .switch::before { content: ""; display: block; width: calc(var(--space-4) - var(--space-1) / 2); height: calc(var(--space-4) - var(--space-1) / 2); margin: calc(var(--space-1) / 2); border-radius: 50%; background: var(--surface); }
  dialog .switch:checked { background: var(--accent); border-color: var(--accent); }
  dialog .switch:checked::before { transform: translateX(var(--space-4)); }
  @media (forced-colors: active) { dialog .switch { appearance: auto; } dialog .switch::before { display: none; } }
  .ring-row { display: flex; align-items: center; gap: var(--space-3); }
  .ring-row svg { width: calc(2 * var(--nav-button-size)); flex: none; fill: none; stroke-width: 4; stroke-linecap: round; }
  .ring-track { stroke: var(--border); }
  .ring-details { flex: 1; min-width: 0; }
  .quota-content { display: flex; flex-direction: column; gap: var(--space-2); min-width: 0; }
  .activities { min-height: var(--space-4); overflow-y: auto; overscroll-behavior: contain; border-top: 1px solid var(--border); padding-top: var(--space-2); }
  .activity-heading { display: flex; justify-content: space-between; gap: var(--space-2); }
  .activity { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; column-gap: var(--space-2); align-items: start; }
  .activity-heading { padding-bottom: var(--space-2); }
  .activity-heading strong { margin-left: 0; text-align: left; }
  .activity-row { border-top: 1px solid var(--border); touch-action: pan-y; -webkit-touch-callout: none; }
  .activity-row:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  .confirm p { margin-top: var(--space-2); line-height: 1.5; }
  .confirm-actions { justify-content: flex-end; margin-top: var(--space-4); }
  .confirm-actions button { height: var(--control-height); }
  .activity-sub { display: contents; }
  .activity-id { color: var(--muted); font-variant-numeric: tabular-nums; }
  .activity { padding: var(--space-2) 0; }
  .activity-icon { grid-row: 1 / 4; grid-column: 1; width: var(--space-4); height: var(--space-4); color: var(--muted); }
  .activity-icon.running { color: var(--success); }
  .activity-icon.background, .activity-state.background { color: var(--info); }
  .activity-icon.warning { color: var(--warn); }
  .activity-copy { display: contents; }
  .activity-project { grid-column: 2; grid-row: 1; margin-left: 0; justify-self: start; max-width: 100%; }
  .activity-label { grid-column: 2; grid-row: 2; }
  .activity-branch { grid-column: 2 / 4; grid-row: 2; direction: rtl; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; overflow-wrap: normal; min-width: 0; }
  .activity-state { grid-column: 2; grid-row: 3; }
  .activity-elapsed { grid-column: 3; grid-row: 1; }
  .activity-id { grid-column: 3; grid-row: 2; }
  .activity-elapsed, .activity-id { justify-self: end; white-space: nowrap; }
  .activity strong, .activity small { display: block; text-align: left; overflow-wrap: anywhere; }
  .display,
  dialog {
    font: clamp(16px, 1.85vw, 30px)/1.35 system-ui;
    font-variant-numeric: tabular-nums;
  }
  .display {
    --installed-inset: calc(max(env(safe-area-inset-top), var(--control-height)) + var(--space-3));
    padding: max(2vw, var(--header-inset, env(safe-area-inset-top))) max(2vw, env(safe-area-inset-left))
      max(2vw, env(safe-area-inset-bottom)) max(2vw, env(safe-area-inset-right));
    display: flex;
    flex-direction: column;
    height: 100dvh;
    gap: 1em;
  }
  .display.standalone {
    --header-inset: var(--installed-inset);
  }
  @media (display-mode: standalone), (display-mode: fullscreen) {
    .display {
      --header-inset: var(--installed-inset);
    }
  }
  header,
  footer,
  .usage,
  .meter > div:first-child,
  .order {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.45em;
  }
  h1,
  h2,
  h3,
  p {
    margin: 0;
  }
  h1 {
    font-size: 1.55em;
    margin-right: auto;
  }
  h2 {
    font-size: 1.26em;
    overflow-wrap: anywhere;
  }
  h3 {
    font-size: 1em;
    margin: 0.6em 0;
  }
  .connection,
  footer,
  small,
  .usage {
    color: var(--muted);
    font-size: 0.87em;
  }
  footer .version {
    margin-right: auto;
  }
  .awake {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-top: 0.6em;
  }
  .warning {
    color: var(--warn);
  }
  .disabled,
  .disabled .warning,
  .disabled strong {
    color: var(--muted);
  }
  button.reconnect {
    color: var(--warn);
  }
  button.reconnect svg {
    width: 20px;
    height: 20px;
  }
  article,
  dialog,
  form {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 0.7em;
  }
  .carousel { display: flex; flex: 1; gap: var(--space-2); min-height: 0; }
  .carousel.multiple { flex: 1; }
  .carousel-dots { display: flex; flex-direction: column; justify-content: center; gap: var(--space-1); }
  .carousel-dots button { padding: var(--space-1); min-width: 0; min-height: 0; border: 0; background: transparent; }
  .carousel-dots span { display: block; width: var(--space-2); height: var(--space-2); border-radius: var(--radius-md); background: var(--muted); }
  .carousel-dots button[aria-current="true"] span { background: var(--accent); }
  .cards.vertical { display: flex; flex-direction: column; flex: 1; min-height: 0; }
  .cards.vertical article { width: 100%; max-height: calc((100% - var(--space-2)) / 2); min-height: 0; overflow: auto; }
  .cards {
    flex: 1; min-height: 0; height: 100%;
    display: grid;
    align-items: start;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--space-2);
  }
  .cards.single {
    grid-template-columns: 1fr;
  }
  .cards article { max-height: calc((100% - var(--space-2)) / 2); min-height: 0; overflow: auto; }
  article {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-3);
  }
  b {
    font-size: 1.25em;
  }
  .track {
    height: 0.55em;
    background: var(--border);
    border-radius: 1em;
    margin: 0.25em 0;
  }
  .track div {
    height: 100%;
    border-radius: inherit;
  }
  .usage {
    border-top: 1px solid var(--border);
    padding-top: 0.7em;
  }
  strong {
    color: var(--text);
    font-weight: 550;
    text-align: right;
  }
  .connection {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  form,
  dialog {
    padding: 1.4em;
    font-size: 18px;
    color: var(--text);
  }
  form {
    width: min(100%, 29em);
    grid-template-columns: minmax(0, 1fr);
    margin: auto;
    display: grid;
    gap: 1em;
  }
  .pairing-code {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-1);
    margin-top: var(--space-2);
  }
  .pairing-code input {
    width: var(--nav-button-size);
    min-width: 0;
    height: var(--nav-button-size);
    padding: 0;
    text-align: center;
    font-size: var(--stat-value-size);
    font-weight: bold;
    border-radius: var(--radius-md);
    background: var(--surface-2);
  }
  dialog {
    width: min(94vw, 36em);
  }
  dialog::backdrop {
    background: #0009;
  }
  .segments {
    display: flex;
    margin: 1em 0;
  }
  .segments button {
    flex: 1;
    border-radius: 0;
  }
  .segments button:first-child {
    border-radius: 6px 0 0 6px;
  }
  .segments button:last-child {
    border-radius: 0 6px 6px 0;
  }
  button[aria-pressed="true"] {
    background: var(--accent);
    color: var(--accent-text);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: var(--space-2);
  }
  .prefs {
    display: flex;
    flex-wrap: wrap;
    gap: 1em;
    justify-content: space-between;
  }
  .order {
    margin-bottom: 0.25em;
  }
  .order span {
    cursor: grab;
  }
  .order button:first-of-type {
    margin-left: auto;
  }
  input {
    accent-color: var(--accent);
  }
  @media (pointer: coarse) {
    button {
      min-height: calc(var(--nav-button-size) + var(--space-2));
    }
    button {
      min-width: calc(var(--nav-button-size) + var(--space-2));
    }
  }
  @media (max-width: 600px), (max-height: 480px) {
    .display {
      padding: max(var(--space-3), var(--header-inset, env(safe-area-inset-top)))
        max(var(--space-3), env(safe-area-inset-right))
        max(var(--space-3), env(safe-area-inset-bottom))
        max(var(--space-3), env(safe-area-inset-left));
    }
    .connection .compact {
      width: var(--space-2);
      height: var(--space-2);
      border-radius: var(--radius-md);
      background: var(--codex);
    }
    .connection .compact.warning {
      background: var(--warn);
    }
    .connection .compact.offline {
      position: absolute;
      width: 0;
      height: 0;
      background: transparent;
    }
    .compact .label {
      position: absolute;
      clip-path: inset(100%);
      white-space: nowrap;
      width: var(--space-1);
      overflow: hidden;
    }
    form, dialog {
      font-size: var(--dialog-title-size);
      padding: var(--space-4);
    }
    .segments button {
      min-width: 0;
    }
    dialog {
      max-height: calc(100dvh - env(safe-area-inset-top) - env(safe-area-inset-bottom) - var(--space-4));
      overflow: auto;
    }
    .segments button, .order button {
      padding-inline: var(--space-2);
    }
    header {
      flex-wrap: wrap;
    }
    footer {
      flex-wrap: nowrap;
      white-space: nowrap;
    }
    .display {
      gap: var(--space-2);
    }
    .cards {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .cards article {
      width: 100%;
      padding: var(--space-2) var(--space-3);
      gap: var(--space-1);
    }
    .quota-content { gap: var(--space-1); }
    .cards h2, .cards .meter b {
      font-size: var(--stat-value-size);
    }
    .cards .meter {
      display: grid;
      grid-template-columns: auto minmax(0, 1fr) auto;
      align-items: baseline;
      column-gap: var(--space-2);
    }
    .cards .meter > div:first-child {
      display: contents;
    }
    .cards .meter b {
      grid-area: 1 / 3;
    }
    .cards .meter small {
      grid-area: 1 / 2;
      text-align: right;
    }
    .cards .track {
      grid-column: 1 / -1;
      margin: var(--space-1) 0 0;
    }
    .cards .usage {
      display: flex;
      padding-top: var(--space-1);
    }
    .usage {
      flex-wrap: wrap;
    }
    article strong {
      margin-left: auto;
    }

  }
  @media (max-height: 480px) and (min-width: 601px) {
    .cards { display: flex; flex-direction: column; }
    .cards article { width: 100%; flex-direction: row; align-items: stretch; }
    .quota-content { flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; gap: 0; }
    .activities { flex: 1; border-top: 0; border-left: 1px solid var(--border); padding-top: 0; padding-left: var(--space-2); }
    .activity { padding-block: 0; }
  }
  @media (max-width: 600px) {
    .cards { display: flex; flex-direction: column; }
    .cards article { width: 100%; }


    .prefs > div {
      width: 100%;
    }
  }
  @media (orientation: landscape) {
    .cards, .cards.vertical { display: flex; flex-direction: row; align-items: stretch; }
    .cards article, .cards.vertical article { flex: 1 1 0; width: auto; min-width: 0; height: 100%; max-height: 100%; flex-direction: column; }
    .quota-content { flex: none; overflow-y: visible; gap: var(--space-1); }
    .activities { flex: 1; border-left: 0; border-top: 1px solid var(--border); padding-left: 0; padding-top: var(--space-2); }
    .activity { padding-block: var(--space-2); }
  }
</style>
