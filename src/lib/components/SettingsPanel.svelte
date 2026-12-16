<script lang="ts">
  import RemoteSettings from "./RemoteSettings.svelte";
  import { hooksNeedReinstall } from "../hooksStatus.svelte";
  import { getClaudeInstall, getSettings, pickDirectory, refreshPricing, saveSettings } from "../api";
  import DateInput from "./DateInput.svelte";
  import HarnessIcon from "./HarnessIcon.svelte";
  import { SOURCE_LABEL } from "../sourceLabels";
  import type { Settings, SettingsView, Source } from "../types";
  import { fmtDateTime } from "../format";

  const hookReinstall = $derived(hooksNeedReinstall());
  interface Props {
    version: string;
    onpricing: () => void;
    oncheckupdates: () => void;
    checkingUpdate: boolean;
    onsettings?: (settings: Settings) => void;
  }
  let { version, onpricing, oncheckupdates, checkingUpdate, onsettings }: Props = $props();

  let theme = $state(localStorage.getItem("theme") ?? "system");
  function setTheme(value: string) {
    theme = value;
    localStorage.setItem("theme", value);
    window.dispatchEvent(new Event("theme-preference-change"));
  }

  let view = $state<SettingsView | null>(null);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let saving = $state(false);
  let refreshing = $state(false);
  let pickingDirectory = $state(false);
  let harnessExpanded = $state(true);
  let newClaude = $state("");
  let newCodex = $state("");
  let newGemini = $state("");
  let newAntigravity = $state("");
  let warning = $state("75");
  let critical = $state("90");
  let blocked = $state("100");
  let thresholdError = $state(false);

  async function load() {
    loading = true;
    error = null;
    try {
      view = await getSettings();
      const thresholds = view.settings.widgetThresholds ?? { warning: 75, critical: 90, blocked: 100 };
      warning = String(thresholds.warning);
      critical = String(thresholds.critical);
      blocked = String(thresholds.blocked);
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }
  load();

  let claudeDesktopOnly = $state(false);
  getClaudeInstall()
    .then((install) => { claudeDesktopOnly = !!install?.desktopOnly; })
    .catch(() => {});

  async function save(next: Settings) {
    saving = true;
    error = null;
    try {
      view = await saveSettings(next);
      onsettings?.($state.snapshot(view.settings));
      onpricing(); // dirs changed -> sessions may change
    } catch (e) {
      error = String(e);
    } finally {
      saving = false;
    }
  }

  const harnesses: { id: Source; name: string }[] = [
    { id: "claude", name: SOURCE_LABEL.claude },
    { id: "codex", name: SOURCE_LABEL.codex },
    { id: "gemini", name: SOURCE_LABEL.gemini },
    { id: "antigravity", name: SOURCE_LABEL.antigravity },
  ];

  function updateHarness(id: Source, enabled: boolean) {
    if (!view) return;
    const selected = view.settings.widgetHarnesses;
    updatePreferences({ widgetHarnesses: enabled ? [...selected, id] : selected.filter((item) => item !== id) });
  }

  function updatePreferences(changes: Partial<Settings>) {
    if (!view) return;
    save({ ...$state.snapshot(view.settings), ...changes });
  }

  function setCycleStart(id: Source, value: string) {
    if (!view) return;
    if (value && !/^\d{4}-\d{2}-\d{2}$/.test(value)) return;
    const next = { ...$state.snapshot(view.settings.billingCycleStarts ?? {}) };
    if (value) next[id] = value;
    else delete next[id];
    updatePreferences({ billingCycleStarts: next });
  }

  function applyThresholds() {
    const values = [warning, critical, blocked];
    const [warningValue, criticalValue, blockedValue] = values.map(Number);
    if (values.some((value) => !/^\d+$/.test(value)) || warningValue < 0 || warningValue >= criticalValue || criticalValue >= blockedValue || blockedValue > 100) {
      thresholdError = true;
      return;
    }
    thresholdError = false;
    updatePreferences({ widgetThresholds: { warning: warningValue, critical: criticalValue, blocked: blockedValue } });
  }

  async function browse(kind: Source) {
    if (pickingDirectory) return;
    pickingDirectory = true;
    error = null;
    try {
      const directory = await pickDirectory();
      if (directory !== null) {
        if (kind === "claude") newClaude = directory;
        else if (kind === "codex") newCodex = directory;
        else if (kind === "gemini") newGemini = directory;
        else if (kind === "antigravity") newAntigravity = directory;
      }
    } catch (e) {
      error = String(e);
    } finally {
      pickingDirectory = false;
    }
  }

  function add(kind: "claude" | "codex" | "gemini" | "antigravity") {
    if (!view) return;
    const s = structuredClone($state.snapshot(view.settings));
    const list = kind === "claude" ? s.extraClaudeDirs : kind === "codex" ? s.extraCodexDirs : kind === "gemini" ? s.extraGeminiDirs : s.extraAntigravityDirs;
    const v = (kind === "claude" ? newClaude : kind === "codex" ? newCodex : kind === "gemini" ? newGemini : newAntigravity).trim();
    if (!v || list.includes(v)) return;
    list.push(v);
    if (kind === "claude") newClaude = "";
    else if (kind === "codex") newCodex = "";
    else if (kind === "gemini") newGemini = "";
    else newAntigravity = "";
    save(s);
  }

  function remove(kind: "claude" | "codex" | "gemini" | "antigravity", i: number) {
    if (!view) return;
    const s = structuredClone($state.snapshot(view.settings));
    (kind === "claude" ? s.extraClaudeDirs : kind === "codex" ? s.extraCodexDirs : kind === "gemini" ? s.extraGeminiDirs : s.extraAntigravityDirs).splice(i, 1);
    save(s);
  }

  async function refresh() {
    refreshing = true;
    error = null;
    try {
      const p = await refreshPricing();
      if (view) view.pricing = p;
      onpricing();
    } catch (e) {
      error = String(e);
    } finally {
      refreshing = false;
    }
  }
</script>

{#if error}
  <div class="banner error">{error}</div>
{/if}

{#if loading}
  <div class="state">Loading settings…</div>
{:else if view}
  <div class="settings-layout">
    <nav class="settings-nav" aria-label="Settings sections">
      <a href="#settings-general">
        <svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">
          <g>
            <path d="M18.5 12a6.5 6.5 0 0 0-11-4.6L6 9" />
            <path d="M6 6v3h3" />
          </g>
          <g transform="rotate(180 12 12)">
            <path d="M18.5 12a6.5 6.5 0 0 0-11-4.6L6 9" />
            <path d="M6 6v3h3" />
          </g>
        </svg>
        General
      </a>
      <a href="#settings-widget">
        <svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">
          <path d="M4 19V5" />
          <path d="M4 19h17" />
          <path d="m7 15 4-4 3 2 5-6" />
        </svg>
        Widget
      </a>
      <div class="harness-group">
        <button class="harness-group-label" id="harness-label" type="button" aria-expanded={harnessExpanded} aria-controls="harness-links" onclick={() => (harnessExpanded = !harnessExpanded)}>
          <svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">
            <path d="M3 7.5h7l2 2H21v8.8a1.7 1.7 0 0 1-1.7 1.7H4.7A1.7 1.7 0 0 1 3 18.3z" />
            <path d="M3 10h18" />
          </svg>
          <span>Harness</span>
          <span class="disclosure" aria-hidden="true">{harnessExpanded ? "▾" : "▸"}</span>
        </button>
        <ul class="harness-links" id="harness-links" aria-labelledby="harness-label" hidden={!harnessExpanded}>
          {#each harnesses as harness (harness.id)}
            <li>
              <a href="#settings-{harness.id}">
                <span class="nav-icon harness-icon"><HarnessIcon source={harness.id} /></span>
                {harness.name}
              </a>
            </li>
          {/each}
        </ul>
      </div>
      <a href="#settings-display">
        <svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">
          <rect x="3" y="4" width="18" height="13" rx="2" />
          <path d="M12 17v4M8 21h8" />
        </svg>
        Remote Display
      </a>
      <a href="#settings-activity">
        <svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><circle cx="12" cy="12" r="9" /><path d="M8 12h3l2-4 2 8 1-4h2" /></svg>
        Active session tracking
        {#if hookReinstall}<span class="attention-dot" aria-hidden="true"></span><span class="sr-only">Hooks need reinstalling</span>{/if}
      </a>
      <a href="#settings-pricing">
        <svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">
          <path d="M20.5 13.5 13 21l-9-9V4h8z" />
          <circle cx="8" cy="8" r="1" />
        </svg>
        Pricing
      </a>
    </nav>
    <div class="settings-content">
      <h2 id="settings-general">General</h2>
      <div class="section preferences">
        <label class="preference"><span>Theme</span><select value={theme} onchange={(e) => setTheme(e.currentTarget.value)}><option value="system">System</option><option value="light">Light</option><option value="dark">Dark</option></select></label>
        <label class="preference">
          <span class="update-label">
            <span id="update-check-label">Check for updates</span>
            <span class="version" aria-hidden="true">v{version}</span>
          </span>
          <select aria-labelledby="update-check-label" disabled={saving} value={view.settings.updateCheckInterval} onchange={(e) => updatePreferences({ updateCheckInterval: e.currentTarget.value as Settings["updateCheckInterval"] })}>
            <option value="hourly">Every hour</option>
            <option value="every_six_hours">Every 6 hours</option>
            <option value="daily">Daily</option>
            <option value="off">Off</option>
          </select>
        </label>
        <div class="preference end">
          <button type="button" disabled={checkingUpdate} onclick={oncheckupdates}>{checkingUpdate ? "Checking?" : "Check for updates"}</button>
        </div>
      </div>
      <h2 id="settings-widget">Widget</h2>
      <div class="section preferences">
        <label class="preference">
          <span>Keep running app in background</span>
          <input class="switch" type="checkbox" role="switch" disabled={saving} checked={view.settings.backgroundMode} onchange={(e) => updatePreferences({ backgroundMode: e.currentTarget.checked })} />
        </label>
        <div class="preference visualization-preference">
          <span id="visualization-label">Visualization</span>
          <div class="visualization-options" role="radiogroup" aria-labelledby="visualization-label">
            <label>
              <input type="radio" name="widget-chart-style" value="progress_bar" disabled={saving} checked={view.settings.widgetChartStyle === "progress_bar"} onchange={() => updatePreferences({ widgetChartStyle: "progress_bar" })} />
              <span class="visualization-segment">
                <span class="progress-preview" aria-hidden="true"><span></span></span>
                <span>Bar</span>
              </span>
            </label>
            <label>
              <input type="radio" name="widget-chart-style" value="donut" disabled={saving} checked={view.settings.widgetChartStyle === "donut"} onchange={() => updatePreferences({ widgetChartStyle: "donut" })} />
              <span class="visualization-segment">
                <span class="donut-preview" aria-hidden="true"></span>
                <span>Donut</span>
              </span>
            </label>
          </div>
        </div>
        <div class="preference visualization-preference">
          <span id="collapsed-style-label">Collapsed style</span>
          <div class="visualization-options" role="radiogroup" aria-labelledby="collapsed-style-label">
            <label>
              <input type="radio" name="widget-collapsed-style" value="ring" disabled={saving} checked={view.settings.widgetCollapsedStyle === "ring"} onchange={() => updatePreferences({ widgetCollapsedStyle: "ring" })} />
              <span class="visualization-segment"><span>Ring</span></span>
            </label>
            <label>
              <input type="radio" name="widget-collapsed-style" value="bar" disabled={saving} checked={view.settings.widgetCollapsedStyle === "bar"} onchange={() => updatePreferences({ widgetCollapsedStyle: "bar" })} />
              <span class="visualization-segment"><span>Bar</span></span>
            </label>
            <label>
              <input type="radio" name="widget-collapsed-style" value="percentage" disabled={saving} checked={view.settings.widgetCollapsedStyle === "percentage"} onchange={() => updatePreferences({ widgetCollapsedStyle: "percentage" })} />
              <span class="visualization-segment"><span>Percentage</span></span>
            </label>
          </div>
        </div>
        {#if view.settings.widgetCollapsedStyle === "percentage"}
          <div class="preference visualization-preference">
            <span id="collapsed-orientation-label">Orientation</span>
            <div class="visualization-options" role="radiogroup" aria-labelledby="collapsed-orientation-label">
              <label>
                <input type="radio" name="widget-collapsed-orientation" value="top_to_bottom" disabled={saving} checked={view.settings.widgetCollapsedOrientation === "top_to_bottom"} onchange={() => updatePreferences({ widgetCollapsedOrientation: "top_to_bottom" })} />
                <span class="visualization-segment"><span>Top to bottom</span></span>
              </label>
              <label>
                <input type="radio" name="widget-collapsed-orientation" value="bottom_to_top" disabled={saving} checked={view.settings.widgetCollapsedOrientation === "bottom_to_top"} onchange={() => updatePreferences({ widgetCollapsedOrientation: "bottom_to_top" })} />
                <span class="visualization-segment"><span>Bottom to top</span></span>
              </label>
              <label>
                <input type="radio" name="widget-collapsed-orientation" value="upright" disabled={saving} checked={view.settings.widgetCollapsedOrientation === "upright"} onchange={() => updatePreferences({ widgetCollapsedOrientation: "upright" })} />
                <span class="visualization-segment"><span>Upright</span></span>
              </label>
            </div>
          </div>
        {/if}
        <div class="preference visualization-preference">
          <span id="collapsed-value-label">Collapsed value</span>
          <div class="visualization-options" role="radiogroup" aria-labelledby="collapsed-value-label">
            <label>
              <input type="radio" name="widget-collapsed-value" value="session" disabled={saving} checked={view.settings.widgetCollapsedValue === "session"} onchange={() => updatePreferences({ widgetCollapsedValue: "session" })} />
              <span class="visualization-segment"><span>Session</span></span>
            </label>
            <label>
              <input type="radio" name="widget-collapsed-value" value="weekly" disabled={saving} checked={view.settings.widgetCollapsedValue === "weekly"} onchange={() => updatePreferences({ widgetCollapsedValue: "weekly" })} />
              <span class="visualization-segment"><span>Weekly</span></span>
            </label>
          </div>
        </div>
        <label class="preference">
          <span>Follow active screen</span>
          <input class="switch" type="checkbox" role="switch" disabled={saving} checked={view.settings.widgetFollowActiveScreen} onchange={(e) => updatePreferences({ widgetFollowActiveScreen: e.currentTarget.checked })} />
        </label>
        <label class="preference">
          <span>Show remaining instead of used</span>
          <input class="switch" type="checkbox" role="switch" disabled={saving} checked={view.settings.widgetShowRemaining} onchange={(e) => updatePreferences({ widgetShowRemaining: e.currentTarget.checked })} />
        </label>
        <fieldset class="harness-picker" disabled={saving}>
          <legend>Visible harnesses</legend>
          {#each harnesses as harness (harness.id)}
            <label><input class="switch" type="checkbox" role="switch" checked={view.settings.widgetHarnesses.includes(harness.id)} onchange={(e) => updateHarness(harness.id, e.currentTarget.checked)} /> {harness.name}</label>
          {/each}
        </fieldset>
        <fieldset class="thresholds" disabled={saving}>
          <legend>Usage color thresholds (%)</legend>
          <div class="threshold-inputs">
            <label>Warning <input type="text" inputmode="numeric" bind:value={warning} aria-invalid={thresholdError} /></label>
            <label>Critical <input type="text" inputmode="numeric" bind:value={critical} aria-invalid={thresholdError} /></label>
            <label>Blocked <input type="text" inputmode="numeric" bind:value={blocked} aria-invalid={thresholdError} /></label>
            <button type="button" onclick={applyThresholds}>Apply</button>
          </div>
          {#if thresholdError}<p class="threshold-error" role="alert">Enter whole numbers from 0 to 100 in increasing order.</p>{/if}
        </fieldset>
      </div>
      {#each [{ kind: "claude" as const, title: harnesses[0].name, dirs: view.claudeDirs, extra: view.settings.extraClaudeDirs }, { kind: "codex" as const, title: harnesses[1].name, dirs: view.codexDirs, extra: view.settings.extraCodexDirs }, { kind: "gemini" as const, title: harnesses[2].name, dirs: view.geminiDirs, extra: view.settings.extraGeminiDirs }, { kind: "antigravity" as const, title: harnesses[3].name, dirs: view.antigravityDirs, extra: view.settings.extraAntigravityDirs }] as g (g.kind)}
        <h2 id="settings-{g.kind}">{g.title}</h2>
        <div class="section harness-panel">
          <h3>Billing cycle</h3>
          <div class="cycle-row">
            <span class="cycle-controls">
              <DateInput min="1970-01-01" max="9999-12-31" label="{g.title} billing cycle start" placeholder="Not set" disabled={saving} value={view.settings.billingCycleStarts?.[g.kind] ?? ""} onchange={(value) => setCycleStart(g.kind, value)} />
              <button type="button" disabled={saving || !view.settings.billingCycleStarts?.[g.kind]} onclick={() => setCycleStart(g.kind, "")}>Clear</button>
            </span>
          </div>
          <p class="muted">Cycle repeats monthly from this date. A cycle is named after the month it starts in. Unset = calendar month.</p>
          <div class="panel-divider" role="presentation"></div>
          <h3>Directories</h3>
          {#if g.kind === "claude" && claudeDesktopOnly}<p class="muted">Claude Desktop only — Claude Code CLI not found. Quotas use the Claude Desktop sign-in; usage logs need Claude Code.</p>{/if}
          <p class="muted">Effective directories (read-only)</p>
          <ul class="dirlist">
            {#each g.dirs as d (d)}
              <li><span class="path mono">{d}</span></li>
            {:else}
              <li class="muted">None found</li>
            {/each}
          </ul>
          <p class="muted">Extra directories</p>
          <p class="muted">Folder containing .jsonl session files (scanned recursively).</p>
          <ul class="dirlist">
            {#each g.extra as d, i (d)}
              <li>
                <span class="path mono">{d}</span>
                <button disabled={saving} onclick={() => remove(g.kind, i)}>Remove</button>
              </li>
            {:else}
              <li class="muted">No extra directories</li>
            {/each}
          </ul>
          <form
            class="addrow"
            onsubmit={(e) => {
              e.preventDefault();
              add(g.kind);
            }}
          >
            {#if g.kind === "claude"}
              <input type="text" placeholder="/path/to/.claude/projects" bind:value={newClaude} />
            {:else if g.kind === "codex"}
              <input type="text" placeholder="/path/to/.codex/sessions" bind:value={newCodex} />
            {:else if g.kind === "gemini"}
              <input type="text" placeholder="/path/to/.gemini/tmp" bind:value={newGemini} />
            {:else}
              <input type="text" placeholder="/path/to/.gemini/antigravity" bind:value={newAntigravity} />
            {/if}
            <button type="button" disabled={saving || pickingDirectory} aria-label="Browse {g.title} directories" onclick={() => browse(g.kind)}>Browse</button>
            <button class="primary" disabled={saving || !(g.kind === "claude" ? newClaude : g.kind === "codex" ? newCodex : g.kind === "gemini" ? newGemini : newAntigravity).trim()}>Add</button>
          </form>
        </div>
      {/each}

      <RemoteSettings />
      <h2 id="settings-pricing">Pricing</h2>
      <div class="section">
        <dl class="kv">
          <dt>Source</dt>
          <dd><span class="badge {view.pricing.source === 'online' ? 'codex' : 'warn'}">{view.pricing.source}</span></dd>
          <dt>Updated</dt>
          <dd>{fmtDateTime(view.pricing.updatedAt)}</dd>
          <dt>Models</dt>
          <dd>{view.pricing.modelCount}</dd>
          {#if view.pricing.error}
            <dt>Error</dt>
            <dd style="color: var(--danger)">{view.pricing.error}</dd>
          {/if}
        </dl>
        <button class="primary" onclick={refresh} disabled={refreshing}>
          {refreshing ? "Refreshing…" : "Refresh prices"}
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .settings-layout { display: grid; grid-template-columns: 190px minmax(0, 1fr); gap: 24px; align-items: start; }
  .settings-nav { position: sticky; top: 0; display: flex; flex-direction: column; gap: 2px; padding-top: 12px; }
  .settings-nav a { display: inline-flex; align-items: center; gap: 8px; color: var(--muted); text-decoration: none; padding: 6px 8px; border-radius: 6px; }
  .settings-nav .attention-dot { position: static; flex: none; margin-left: auto; }
  .sr-only { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
  .nav-icon { flex: none; width: 16px; height: 16px; }
  .harness-group-label { display: flex; align-items: center; gap: 8px; width: 100%; padding: 6px 8px; border: 0; background: transparent; color: var(--muted); text-align: left; }
  .harness-group-label:hover, .harness-group-label:focus-visible { color: var(--text); background: var(--surface-2); }
  .disclosure { margin-left: auto; }
  .harness-links { list-style: none; margin: 0; padding: 0 0 0 12px; }
  .harness-links a { width: 100%; }
  .harness-icon { display: flex; align-items: center; justify-content: center; }
  .harness-icon :global(img) { width: 100%; height: 100%; margin: 0; }
  .settings-nav a:hover, .settings-nav a:focus-visible { color: var(--text); background: var(--surface-2); }
  .settings-nav a:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
  .settings-content { min-width: 0; width: 100%; max-width: var(--settings-content-max-width, 720px); }
  .addrow { flex-wrap: wrap; }
  .addrow input { min-width: 0; }
  .settings-content h2 { scroll-margin-top: 14px; }
  @media (max-width: 700px) {
    .settings-layout { display: block; }
    .settings-nav { position: static; flex-direction: row; flex-wrap: wrap; padding-top: 0; }
  }
  .settings-content :global(.preferences) { padding: 4px 14px; }
  .settings-content :global(.preference) { display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 10px 0; }
  .preference.end { justify-content: flex-end; }
  .update-label { display: flex; flex-direction: column; line-height: 1.1; }
  .version { color: var(--muted); font-size: 0.85em; }
  .settings-content :global(.preference + .preference) { border-top: 1px solid var(--border); }
  .visualization-preference { flex-wrap: wrap; }
  .visualization-options { display: inline-flex; border: 1px solid var(--border); border-radius: 6px; }
  .visualization-options label { position: relative; display: flex; cursor: pointer; }
  .visualization-options label + label { border-left: 1px solid var(--border); }
  .visualization-options input { position: absolute; width: 1px; height: 1px; margin: -1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
  .visualization-segment { display: inline-flex; align-items: center; gap: 6px; padding: 5px 8px; white-space: nowrap; }
  .visualization-options label:first-child .visualization-segment { border-radius: 5px 0 0 5px; }
  .visualization-options label:last-child .visualization-segment { border-radius: 0 5px 5px 0; }
  .visualization-options input:checked + .visualization-segment { background: var(--surface-2); box-shadow: inset 0 0 0 1px var(--accent); }
  .visualization-options input:focus-visible + .visualization-segment { outline: 2px solid var(--accent); outline-offset: 1px; position: relative; z-index: 1; }
  .visualization-options input:disabled + .visualization-segment { opacity: 0.55; cursor: default; }
  @media (forced-colors: active) {
    .visualization-options input:checked + .visualization-segment { outline: 2px solid Highlight; outline-offset: -2px; }
  }
  .progress-preview { display: block; width: 40px; height: 6px; border-radius: 6px; background: var(--surface-2); overflow: hidden; }
  .progress-preview span { display: block; width: 65%; height: 100%; border-radius: inherit; background: var(--accent); }
  .donut-preview { width: 22px; height: 22px; border: 3px solid var(--surface-2); border-top-color: var(--accent); border-right-color: var(--accent); border-bottom-color: var(--accent); border-radius: 50%; }
  .harness-panel h3 { margin: 0 0 8px; font-size: 1em; }
  .panel-divider { border-top: 1px solid var(--border); margin: 14px 0; }
  .cycle-controls { display: inline-flex; align-items: center; gap: 8px; }
  .harness-picker { display: flex; flex-wrap: wrap; gap: 8px 16px; border: 0; border-top: 1px solid var(--border); padding: 10px 0; margin: 0; }
  .harness-picker legend { padding: 0 6px 0 0; }
  .harness-picker label { display: inline-flex; align-items: center; gap: 6px; white-space: nowrap; }
  .settings-content :global(.switch) {
    appearance: none;
    flex: none;
    width: 36px;
    height: 20px;
    margin: 0;
    border: 1px solid var(--muted);
    border-radius: 999px;
    background: var(--muted);
    cursor: pointer;
    transition: background-color 0.15s, border-color 0.15s;
  }
  .settings-content :global(.switch)::before {
    content: "";
    display: block;
    width: 14px;
    height: 14px;
    margin: 2px;
    border-radius: 50%;
    background: var(--surface);
    transition: transform 0.15s;
  }
  .settings-content :global(.switch):checked { background: var(--accent); border-color: var(--accent); }
  .settings-content :global(.switch):checked::before { transform: translateX(16px); }
  .settings-content :global(.switch):disabled { opacity: 0.55; cursor: default; }
  @media (forced-colors: active) {
    .settings-content :global(.switch) { appearance: auto; }
    .settings-content :global(.switch)::before { display: none; }
  }
  .thresholds { border: 0; border-top: 1px solid var(--border); padding: 10px 0; margin: 0; }
  .thresholds legend { padding: 0 6px 0 0; }
  .threshold-inputs { display: flex; flex-wrap: wrap; align-items: end; gap: 8px; }
  .threshold-inputs label { display: grid; gap: 4px; }
  .threshold-inputs input { width: 64px; }
  .threshold-error { color: var(--danger); margin: 8px 0 0; }
</style>
