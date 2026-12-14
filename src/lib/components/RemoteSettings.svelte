<script lang="ts">
  import CopyButton from "./CopyButton.svelte";
  import { onMount } from "svelte";
  import { invoke, isTauri } from "@tauri-apps/api/core";

  type Status = {
    interfaces?: { interface: string; ip: string; gateway: string; id: string }[];
    enabled: boolean;
    hostname: string;
    trusted: string[];
    networkError?: string;
    url?: string;
    ipUrl?: string;
    hostnameError?: string;
    https: boolean;
    cert?: string;
    fingerprint?: string;
    devices: Record<string, string>;
    invite?: { code: string; qr: string; ipQr?: string; left: number };
    pending?: { ip: string; id: string };
  };
  let status = $state<Status>();
  let hostname = $state("token-tracker.local");
  let network = $state("");
  const selected = $derived(status?.interfaces?.find(lan => lan.id === network));
  let error = $state("");
  let active = $state("");
  const busy = $derived(!!active && active !== "status");
  let request = 0;
  let dialog: HTMLDialogElement;
  let manual = $state(false);
  let useIp = $state(false);
  let pairing = $state(false);

  async function run(action: string, value = "") {
    if (busy || (active && action === "status")) return;
    const current = ++request;
    active = action;
    if (action !== "status") error = "";
    try {
      const result = await invoke<Status>("remote_display", { action, value, hostname: hostname.trim() });
      if (current !== request || !result) return;
      if (!status || action === "disable" || result.enabled) hostname = result.hostname;
      status = result;
      if (!result.url || action === "cancel" || action === "approve" || action === "decline") {
        pairing = false;
        dialog.close();
      } else if ((result.invite || result.pending) && !pairing) {
        manual = false;
        useIp = false;
        pairing = true;
        dialog.showModal();
      }
      if (status.interfaces && !status.interfaces.some(lan => lan.id === network))
        network = status.interfaces[0]?.id ?? "";
    } catch (e) {
      if (current === request) error = String(e);
    } finally {
      if (current === request) active = "";
    }
  }
  onMount(() => {
    if (!isTauri()) return;
    run("status");
    const timer = setInterval(() => run("status"), 1000);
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
    {#if status.hostnameError}
      <p role="status">{status.hostnameError} Sharing by IP address. Pair again if the IP address changes.</p>
    {/if}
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
    {#each Object.entries(status.devices) as [id, label]}
      <p>{label} <button onclick={() => run("revoke", id)}>Revoke</button></p>
    {/each}
  {:else}
    {#if !status?.enabled}
      <p>Sharing resumes on trusted networks while Token Tracker is running. It starts off each time you open the app.</p>
      <label class="preference">
        <span>Local hostname</span>
        <input type="text" disabled={busy} placeholder="token-tracker.local" bind:value={hostname} />
      </label>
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
      <p role="alert">{status.networkError} Turn sharing off to change the hostname or retry.</p>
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

<dialog class="app-dialog" bind:this={dialog} aria-labelledby="pair-title"
  oncancel={(event) => { event.preventDefault(); if (!status?.pending) run("cancel"); }}>
  <h2 id="pair-title">Pair a display</h2>
  {#if pairing && status?.url}
    {#if status.pending}
      {@const pending = status.pending}
      <p role="status">Allow the display at {pending.ip} to read quotas and usage? Approve only a request you just made.</p>
    {:else if status.invite && status.invite.left > 0}
      {@const invite = status.invite}
      {@const address = useIp && status.ipUrl ? status.ipUrl : status.url}
      {@const qr = useIp && invite.ipQr ? invite.ipQr : invite.qr}
      <div class="content">
        {#if !manual}
          <img alt="Display pairing QR code" src={"data:image/svg+xml;charset=utf-8," + encodeURIComponent(qr)} />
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
            <input type="text" aria-label="Display address" readonly value={address} />
            <CopyButton label="Copy display address" value={address} />
          </div>
        {/if}
        <span role="timer">Expires in {Math.floor(invite.left / 60)}:{String(invite.left % 60).padStart(2, "0")}</span>
        {#if status.ipUrl && invite.ipQr}
          <button onclick={() => useIp = !useIp}>{useIp ? "Use hostname" : "Use IP address"}</button>
          {#if useIp}<span>Pair again if the IP address changes.</span>{/if}
        {/if}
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
  select { max-width: 100%; }
  summary { cursor: pointer; color: var(--muted); }
  details { padding-block: var(--space-2); }
  code, strong { overflow-wrap: anywhere; }
  .warning { color: var(--warn); background: var(--warn-bg); padding: var(--space-2); border-radius: var(--radius-md); }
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
