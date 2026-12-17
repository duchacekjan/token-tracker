<script lang="ts">
  import CopyButton from "./CopyButton.svelte";
  import { onMount, tick } from "svelte";
  import { invoke, isTauri } from "@tauri-apps/api/core";
  import { checkHooks, hookState, manageHook, type HookSource } from "../hooksStatus.svelte";

  type Status = {
    interfaces?: { interface: string; ip: string; gateway: string; id: string }[];
    enabled: boolean;
    trusted: string[];
    networkError?: string;
    url?: string;
    https: boolean;
    cert?: string;
    fingerprint?: string;
    devices: Record<string, string>;
    deviceNames?: Record<string, string>;
    invite?: { code: string; qr: string; left: number };
    pending?: { ip: string; id: string };
  };
  let status = $state<Status>();
  let network = $state("");
  const selected = $derived(status?.interfaces?.find(lan => lan.id === network));
  let error = $state("");
  let active = $state("");
  const busy = $derived(!!active && active !== "status");
  let request = 0;
  let dialog: HTMLDialogElement;
  let manual = $state(false);
  let pairing = $state(false);
  let editingDevice = $state("");
  let deviceName = $state("");
  let nameInput = $state<HTMLInputElement>();
  let ignored = $state(0);
  let ignoredBusy = $state(false);
  async function ignoredSessions(restore: boolean) {
    if (ignoredBusy) return;
    ignoredBusy = true;
    try {
      ignored = Number(await invoke<number>("ignored_activities", { restore })) || 0;
    } catch (e) {
      error = String(e);
    } finally {
      ignoredBusy = false;
    }
  }

  async function run(action: string, value = "", name?: string) {
    if (busy || (active && action === "status")) return false;
    const current = ++request;
    active = action;
    if (action !== "status") error = "";
    try {
      const result = await invoke<Status>("remote_display", { action, value, name });
      if (current !== request || !result) return false;
      status = result;
      if (!result.url || action === "cancel" || action === "approve" || action === "decline") {
        pairing = false;
        dialog.close();
      } else if ((result.invite || result.pending) && !pairing) {
        manual = false;
        pairing = true;
        dialog.showModal();
      }
      if (status.interfaces && !status.interfaces.some(lan => lan.id === network))
        network = status.interfaces[0]?.id ?? "";
      return true;
    } catch (e) {
      if (current === request) error = String(e);
      return false;
    } finally {
      if (current === request) active = "";
    }
  }
  async function editDevice(id: string) {
    editingDevice = id;
    deviceName = status?.deviceNames?.[id] ?? "";
    await tick();
    nameInput?.focus();
  }
  async function saveDevice(id: string) {
    if (await run("rename", id, deviceName)) editingDevice = "";
  }
  onMount(() => {
    if (!isTauri()) return;
    run("status");
    checkHooks();
    ignoredSessions(false);
    const timer = setInterval(() => { run("status"); ignoredSessions(false); }, 1000);
    return () => clearInterval(timer);
  });
</script>

<h2 id="settings-display">Remote Display</h2>
<div class="section preferences">
  <label class="preference">
    <span>Enable sharing</span>
    <input class="switch" type="checkbox" role="switch" checked={!!status?.enabled}
      disabled={busy || !status}
      onchange={(event) => {
        event.currentTarget.checked = !!status?.enabled;
        run(status?.enabled ? "disable" : "enable", network);
      }} />
  </label>
  {#if status && !status.https}
    <p class="warning">HTTP sharing is unencrypted. Use only on trusted private Wi-Fi. Network traffic can expose usage and session cookies.</p>
  {/if}
  {#if status?.url}
    <div class="preference">
      <span>Display address</span>
      <div class="inline">
        <strong>{status.url}</strong>
        <CopyButton label="Copy display address" value={status.url} />
      </div>
    </div>
    <p>If this IP address changes, pair again using the new address.</p>
    {#if status.https && status.cert && status.fingerprint}
      <details>
        <summary>Certificate setup</summary>
        <p>Transfer only the public certificate over a trusted channel. Compare the full SHA-256 fingerprint before enabling trust.</p>
        <div class="inline">TokenTracker.cer <CopyButton label="Copy certificate path" value={status.cert} /></div>
        <div class="inline">
          <code>{status.fingerprint}</code>
          <CopyButton label="Copy full SHA-256 fingerprint" value={status.fingerprint} />
        </div>
      </details>
    {/if}
    {#if !pairing}
      <div class="preference">
        <span>Pair with a QR code or manual code</span>
        <button class="primary" disabled={busy} onclick={() => run("invite")}>Pair a display</button>
      </div>
    {/if}
    {#each Object.entries(status.devices) as [id, label] (id)}
      <div class="device">
        {#if editingDevice === id}
          <form class="device-editor" onsubmit={(event) => { event.preventDefault(); saveDevice(id); }}>
            <input bind:this={nameInput} bind:value={deviceName} aria-label="Device name" type="text"
              onkeydown={(event) => { if (event.key === "Escape") { event.preventDefault(); editingDevice = ""; } }} />
            <button type="submit" disabled={busy}>Save</button>
            <button type="button" disabled={busy} onclick={() => editingDevice = ""}>Cancel</button>
          </form>
        {:else}
          <button class="edit-device" type="button" aria-label="Rename device" title="Rename device"
            disabled={busy} onclick={() => editDevice(id)}>
            <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
              <path d="M12 20h9M16.5 3.5a2.1 2.1 0 0 1 3 3L8 18l-4 1 1-4Z" />
            </svg>
          </button>
          <div class="device-label">
            <span>{status.deviceNames?.[id] || label}</span>
            {#if status.deviceNames?.[id]}<span class="device-original">{label}</span>{/if}
          </div>
        {/if}
        <button class="revoke" disabled={busy} onclick={() => run("revoke", id)}>Revoke</button>
      </div>
    {/each}
  {:else}
    {#if !status?.enabled}
      <p>When enabled, sharing resumes on trusted networks after a restart.</p>
    {/if}
    <label class="preference">
      <span>LAN address</span>
      <select disabled={busy} bind:value={network}>
        {#each status?.interfaces ?? [] as lan}
          <option value={lan.id}>{lan.interface} · {lan.ip}{status?.trusted.includes(lan.id) ? " · Trusted" : ""}</option>
        {:else}<option value="">No verified network available</option>{/each}
      </select>
    </label>
    {#if status?.networkError}
      <p role="alert">{status.networkError} Turn sharing off and on to retry.</p>
    {:else if status?.enabled}
      {#if selected}
        <div class="preference">
          {#if status.trusted.includes(network)}
            <span>Sharing paused. Resume on this trusted network?</span>
          {:else}
            <span>Sharing paused. Trust this network with router {selected.gateway}?</span>
          {/if}
          <button class="primary" disabled={busy} onclick={() => run("trust", network)}>
            {status.trusted.includes(network) ? "Resume sharing" : "Trust and share"}
          </button>
        </div>
      {:else}
        <p role="status">Sharing paused. Waiting for a private network with an identifiable router.</p>
      {/if}
    {/if}
    {#if active === "enable"}<p role="status">Starting sharing…</p>{/if}
  {/if}
  {#if status?.trusted?.length}
    <div class="preference">
      <span>Trusted networks ({status.trusted.length})</span>
      <button disabled={busy} onclick={() => run("forget")}>Forget all and stop sharing</button>
    </div>
  {/if}
  {#if error && !pairing}<p role="alert">{error}</p>{/if}
</div>

<h3 id="settings-activity">Active session tracking</h3>
<div class="section preferences">
  <p>Paired displays can see project names and session status when the Token Tracker plugin is installed.</p>
  <p>Reinstall replaces older Token Tracker hooks with the plugin.</p>
  <div class="preference">
    <span>Check plugin installation and helper</span>
    <button disabled={hookState.busy.codex || hookState.busy.claude} onclick={checkHooks}>Check plugins</button>
  </div>
  {#each ["codex", "claude"] as sourceValue}
    {@const source = sourceValue as HookSource}
    {@const label = source === "codex" ? "Codex" : "Claude Code"}
    {@const hook = hookState.hooks[source]}
    <div class="preference">
      <span>{label} · {hookState.busy[source] ? "Working…" : hook?.status === "installed" ? "Installed" : hook?.status === "outdated" ? "Reinstall needed" : hook?.status === "error" ? "Unavailable" : hook ? "Not installed" : "Loading…"}</span>
      <div class="inline hook-actions">
        {#if hook?.status === "missing"}
          <button disabled={hookState.busy[source]} onclick={() => manageHook(source, "install")}>Install</button>
        {:else if hook?.status === "installed" || hook?.status === "outdated"}
          <button disabled={hookState.busy[source]} onclick={() => manageHook(source, "install")}>Reinstall</button>
          <button class="hook-delete" disabled={hookState.busy[source]} aria-label={"Uninstall " + label + " plugin"} title="Uninstall" onclick={() => manageHook(source, "uninstall")}>
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><path d="M3 6h18M8 6V4h8v2m-9 0 1 14h8l1-14M10 10v6m4-6v6" /></svg>
          </button>
        {:else if hook?.status === "error"}
          <button disabled={hookState.busy[source]} onclick={() => manageHook(source, "status")}>Retry</button>
        {/if}
      </div>
    </div>
    <details class="trust-guide">
      <summary aria-label={'Set hooks as trusted for ' + label}>Set hooks as trusted</summary>
      {#if source === "codex"}
        <p><strong>Desktop</strong> Open Codex Settings → Hooks and find the Token Tracker plugin entries. For older direct hooks, open From Config → User config. Expand each hook and check its executable is <code>token-tracker-hook</code> (or <code>token-tracker-hook.exe</code>) with the argument <code>codex</code>. The executable path may be quoted. Trust and enable only matching entries. The hook number can vary.</p>
        <p><strong>CLI</strong> Open <code>/hooks</code>, then review, trust and enable the matching Token Tracker entries.</p>
      {:else}
        <p>Claude Code does not require separate approval for each hook.</p>
        <p><strong>Desktop</strong> Start a local session in the Code tab. Accept workspace trust only for folders you trust.</p>
        <p><strong>CLI</strong> Open <code>/hooks</code> and check for the executable <code>token-tracker-hook</code> (or <code>token-tracker-hook.exe</code>) with the argument <code>claude</code>. The executable path may be quoted.</p>
      {/if}
      <p>Start a new turn and check the paired display for activity.</p>
    </details>
    {#if hook?.message}<p role={hook.status === "error" ? "alert" : "status"}>{hook.message}</p>{/if}
  {/each}
  <div class="preference">
    <span>Ignored sessions ({ignored})</span>
    <button disabled={ignoredBusy || ignored === 0} onclick={() => ignoredSessions(true)}>Restore ignored sessions</button>
  </div>
  <p>Installed checks the plugin installation and helper. It does not check hook trust or live execution.</p>
</div>

<dialog class="app-dialog" bind:this={dialog} aria-labelledby="pair-title"
  oncancel={(event) => { event.preventDefault(); if (!status?.pending) run("cancel"); }}>
  <h2 id="pair-title">Pair a display</h2>
  {#if pairing && status?.url}
    {#if status.pending}
      {@const pending = status.pending}
      <p role="status">Allow the display at {pending.ip} to read quotas and usage? Approve only a request you just made.</p>
    {:else if status.invite && status.invite.left > 0}
      {@const invite = status.invite}
      <div class="content">
        {#if !manual}
          <img alt="Display pairing QR code" src={"data:image/svg+xml;charset=utf-8," + encodeURIComponent(invite.qr)} />
        {/if}
        <div class="code-row">
          <div class="code" role="group" aria-label={invite.code}>
            {#each invite.code.split("") as char}
              {#if char === "-"}-{:else}<strong>{char}</strong>{/if}
            {/each}
          </div>
          <CopyButton label="Copy pairing code" value={invite.code} />
        </div>
        {#if manual}
          <div class="inline address">
            <input type="text" aria-label="Display address" readonly value={status.url} />
            <CopyButton label="Copy display address" value={status.url} />
          </div>
        {/if}
        <span role="timer">Expires in {Math.floor(invite.left / 60)}:{String(invite.left % 60).padStart(2, "0")}</span>
      </div>
    {:else}
      <p role="alert">Pairing invitation expired.</p>
    {/if}
    {#if error}<p role="alert">{error}</p>{/if}
    <div class="inline actions">
      {#if status.pending}
        {@const pending = status.pending}
        <button disabled={busy} onclick={() => run("decline", pending.id)}>Decline</button>
        <button class="primary" disabled={busy} onclick={() => run("approve", pending.id)}>Approve</button>
      {:else}
        <button disabled={busy} onclick={() => run("cancel")}>Cancel</button>
        {#if status.invite && status.invite.left > 0}
          <button class="primary" onclick={() => manual = !manual}>{manual ? "Show QR code" : "Pair manually"}</button>
        {:else}
          <button class="primary" disabled={busy} onclick={() => run("invite")}>Regenerate</button>
        {/if}
      {/if}
    </div>
  {/if}
</dialog>

<style>
  .preference { flex-wrap: wrap; }
  .device { display: flex; align-items: center; gap: var(--space-2); margin-block: var(--space-3); }
  .device-label { min-width: 0; overflow-wrap: anywhere; }
  .device-original { display: block; color: var(--muted); }
  .edit-device { display: grid; place-items: center; padding: 0; width: var(--control-height); height: var(--control-height); flex: none; }
  .edit-device svg { width: var(--space-4); height: var(--space-4); }
  .device-editor { display: flex; align-items: center; gap: var(--space-2); flex-wrap: wrap; min-width: 0; }
  .device-editor input { min-width: 0; max-width: 100%; }
  .device .revoke { margin-inline-start: auto; flex: none; }
  select { max-width: 100%; }
  summary { cursor: pointer; color: var(--muted); }
  details { padding-block: var(--space-2); }
  .trust-guide { padding: var(--space-3); border: 1px solid var(--border); border-radius: var(--radius-md); background: var(--surface-2); }
  .trust-guide p { margin-block: var(--space-2) 0; }
  code, strong { overflow-wrap: anywhere; }
  .warning { color: var(--warn); background: var(--warn-bg); padding: var(--space-2); border-radius: var(--radius-md); }
  .hook-actions button { height: var(--control-height); }
  .hook-actions .hook-delete { display: inline-grid; place-items: center; width: var(--control-height); padding: 0; color: var(--danger); }
  .hook-delete svg { width: var(--space-4); height: var(--space-4); }
  .inline { display: flex; align-items: center; gap: var(--space-2); flex-wrap: wrap; }
  .content { display: grid; grid-template-columns: minmax(0, 1fr); justify-items: center; gap: var(--space-4); margin-block: var(--space-4); }
  img { max-width: 100%; max-height: 50vh; object-fit: contain; }
  .address { width: 100%; }
  .address input { flex: 1; min-width: 0; }
  .code-row { display: grid; width: 100%; grid-template-columns: minmax(0, 1fr) auto; align-items: center; gap: var(--space-2); }
  .code-row :global([role="status"]) { grid-column: 1 / -1; text-align: center; }
  .code { display: flex; gap: var(--space-1); align-items: center; width: 100%; justify-content: center; }
  .code strong {
    display: grid;
    place-items: center;
    width: var(--nav-button-size);
    height: var(--nav-button-size);
    font-size: var(--stat-value-size);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--surface-2);
  }
  .code, [role="timer"] { font-variant-numeric: tabular-nums; }
  .actions { justify-content: flex-end; margin-top: var(--space-4); }
  [role="alert"] { color: var(--danger); }
</style>
