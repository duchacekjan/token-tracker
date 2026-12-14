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
  let busy = false;

  async function run(action: string, value = "") {
    if (busy && action === "status") return;
    busy = true;
    if (action !== "status") error = "";
    try {
      status = await invoke<Status>("remote_display", { action, value, hostname: hostname.trim() });
      if (status.interfaces && !status.interfaces.some((i) => i[1] === ip))
        ip = status.interfaces[0]?.[1] ?? "";
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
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
<div class="remote">
  {#if status?.url}
    <div><strong>{status.url}</strong> <button onclick={() => run("disable")}>Disable sharing</button></div>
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
        <img
          alt="Pair display"
          width="180"
          src={"data:image/svg+xml;charset=utf-8," + encodeURIComponent(status.invite.qr)}
        />
        <strong class="code">{status.invite.code}</strong> · {status.invite.left}s
        <button onclick={() => run("cancel")}>Cancel</button>
      {/if}
      <button onclick={() => run("invite")}>{status.invite ? "Regenerate" : "Pair a display"}</button>
    {/if}
    {#each Object.entries(status.devices) as [id, label]}
      <p>{label} <button onclick={() => run("revoke", id)}>Revoke</button></p>
    {/each}
  {:else}
    <p>
      Share read-only quotas and usage on trusted Wi-Fi. Reserve this address in your router. Sharing stops
      when Token Tracker quits.
    </p>
    <select aria-label="LAN address" bind:value={ip}>
      {#each status?.interfaces ?? [] as [name, address]}
        <option value={address}>{name} · {address}</option>
      {:else}<option value="">No private address available</option>{/each}
    </select>
    <input
      type="text"
      aria-label="Optional local hostname"
      placeholder="Optional computer.local"
      bind:value={hostname}
    />
    <button disabled={!ip} onclick={() => run("enable", ip)}>Enable sharing</button>
  {/if}
  {#if error}<p role="alert">{error}</p>{/if}
</div>

<style>
  .remote {
    background: var(--surface);
    padding: 16px;
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  code,
  img {
    display: block;
    overflow-wrap: anywhere;
    margin: 8px 0;
  }
  .code {
    font: bold 22px monospace;
    letter-spacing: 3px;
  }
</style>
