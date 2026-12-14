<script lang="ts">
  import { onMount } from "svelte";
  import { invoke, isTauri } from "@tauri-apps/api/core";

  type Status = {
    interfaces?: [string, string, string][];
    url?: string;
    fallback?: boolean;
    cert: string;
    fingerprint: string;
    devices: Record<string, string>;
    invite?: { code: string; qr: string; left: number };
    pending?: { ip: string; id: string };
  };
  let status = $state<Status>();
  let hostname = $state("");
  let ip = $state("");
  let error = $state("");
  let active = $state("");
  const busy = $derived(!!active && active !== "status");
  let request = 0;

  async function run(action: string, value = "") {
    if (busy || (active && action === "status")) return;
    const current = ++request;
    active = action;
    if (action !== "status") error = "";
    try {
      const result = await invoke<Status>("remote_display", { action, value, hostname: hostname.trim() });
      if (current !== request || !result) return;
      status = result;
      if (status.interfaces && !status.interfaces.some((i) => i[1] === ip))
        ip = status.interfaces[0]?.[1] ?? "";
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
    <input class="switch" type="checkbox" role="switch" checked={!!status?.url}
      disabled={busy || (!status?.url && !ip)}
      onchange={(event) => {
        event.currentTarget.checked = !!status?.url;
        run(status?.url ? "disable" : "enable", ip);
      }} />
  </label>
  {#if status?.url}
    <div class="preference"><span>Display address</span><strong>{status.url}</strong></div>
    {#if status.fallback}
      <p role="status">Couldn’t resolve the local hostname. Sharing at {status.url}. This address uses a separate certificate and pairings.</p>
    {/if}
    <p>
      Transfer only this public certificate over a trusted channel. Verify its SHA-256 fingerprint before
      enabling full trust on iPad.
    </p>
    <code>{status.cert}</code><code>{status.fingerprint}</code>
    {#if status.pending}
      <p>
        Allow the display at {status.pending.ip} to read quotas and usage? Approve only a request you just made.
      </p>
      <button onclick={() => run("approve", status?.pending?.id)}>Approve</button>
      <button onclick={() => run("decline", status?.pending?.id)}>Decline</button>
    {:else}
      {#if status.invite}
        <div class="preference">
          <span>Scan QR code</span>
          <img alt="Display pairing QR code" src={"data:image/svg+xml;charset=utf-8," + encodeURIComponent(status.invite.qr)} />
        </div>
        <div class="preference">
          <span>Pair manually<br />Open {status.url} and enter this code.</span>
          <strong>{status.invite.code}</strong>
        </div>
        <div class="preference">
          <span>Expires in {status.invite.left}s</span>
          <div>
            <button disabled={busy} onclick={() => run("cancel")}>Cancel</button>
            <button disabled={busy} onclick={() => run("invite")}>Regenerate</button>
          </div>
        </div>
      {:else}
        <div class="preference">
          <span>Use a QR code or eight-character code</span>
          <button class="primary" disabled={busy} onclick={() => run("invite")}>Pair a display</button>
        </div>
      {/if}
    {/if}
    {#each Object.entries(status.devices) as [id, label]}
      <p>{label} <button onclick={() => run("revoke", id)}>Revoke</button></p>
    {/each}
  {:else}
    <p>
      Share read-only quotas and usage on trusted Wi-Fi. Reserve this address in your router. Sharing stops
      when Token Tracker quits.
    </p>
    <label class="preference">
      <span>LAN address</span>
      <select disabled={busy} bind:value={ip}>
        {#each status?.interfaces ?? [] as [name, address]}
          <option value={address}>{name} · {address}</option>
        {:else}<option value="">No private address available</option>{/each}
      </select>
    </label>
    <label class="preference">
      <span>Local hostname (optional)</span>
      <input type="text" disabled={busy} placeholder="computer.local" bind:value={hostname} />
    </label>
    {#if active === "enable"}<p role="status">Starting sharing…</p>{/if}
  {/if}
  {#if error}<p role="alert">{error}</p>{/if}
</div>

<style>
  .preference { flex-wrap: wrap; }
  code { display: block; margin: var(--space-2) 0; }
  code, strong, span { overflow-wrap: anywhere; }
  img { max-width: 100%; height: auto; }
  strong { font-variant-numeric: tabular-nums; }
  [role="alert"] { color: var(--danger); }
</style>
