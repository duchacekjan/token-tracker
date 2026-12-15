import { createHash, randomUUID } from "node:crypto";
import { execFileSync } from "node:child_process";
import { mkdir, readFile, rename, rm, stat, writeFile } from "node:fs/promises";
import { homedir } from "node:os";
import { basename, join } from "node:path";

const source = process.argv[2];
const directory = join(homedir(), ".token-tracker", "activity");
const shells = /^(sh|bash|zsh|dash|fish|cmd\.exe|powershell\.exe|pwsh\.exe)$/i;

function parent(pid) {
  try {
    if (process.platform === "win32") {
      const script = `$p=Get-CimInstance Win32_Process -Filter 'ProcessId = ${pid}'; if($p){Write-Output ("{0} {1}" -f $p.ParentProcessId,$p.Name)}`;
      const output = execFileSync("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", script], { encoding: "utf8", timeout: 3000 }).trim();
      const match = output.match(/^(\d+)\s+([^\r\n]+)$/);
      return match && { ppid: Number(match[1]), name: match[2] };
    }
    const output = execFileSync("ps", ["-p", String(pid), "-o", "ppid=", "-o", "comm="], { encoding: "utf8", timeout: 1000 }).trim();
    const match = output.match(/^(\d+)\s+(.+)$/);
    return match && { ppid: Number(match[1]), name: basename(match[2]) };
  } catch { return null; }
}

function hostPid() {
  const override = Number(process.env.TOKEN_TRACKER_ACTIVITY_PID);
  if (Number.isSafeInteger(override) && override > 1) return override;
  let pid = process.ppid;
  for (let i = 0; i < 12 && pid > 1; i++) {
    const info = parent(pid);
    if (!info) return null;
    if (!shells.test(info.name)) return pid;
    pid = info.ppid;
  }
  return null;
}

async function main() {
  if (!["codex", "claude"].includes(source)) return;
  let input = "";
  for await (const chunk of process.stdin) {
    input += chunk;
    if (input.length > 1024 * 1024) return;
  }
  const event = JSON.parse(input);
  if (typeof event.session_id !== "string" || !event.session_id || typeof event.cwd !== "string") return;
  const hash = createHash("sha256").update(source + ":" + event.session_id).digest("hex");
  await mkdir(directory, { recursive: true, mode: 0o700 });
  const path = join(directory, hash + ".json");
  const lock = join(directory, hash + ".lock");
  let acquired = false;
  for (let i = 0; i < 100; i++) {
    try { await mkdir(lock); acquired = true; break; }
    catch {
      try { if (Date.now() - (await stat(lock)).mtimeMs > 30000) await rm(lock, { recursive: true, force: true }); } catch {}
      await new Promise(resolve => setTimeout(resolve, 20));
    }
  }
  if (!acquired) return;
  try {
    const kind = event.hook_event_name;
    const metadataPath = join(directory, "." + hash + ".state");
    let metadata = { foreground: null, agents: [] };
    try { metadata = JSON.parse(await readFile(metadataPath, "utf8")); } catch {}
    if (!Array.isArray(metadata.agents)) metadata.agents = [];
    if (!Array.isArray(metadata.pending)) metadata.pending = [];
    if (kind === "SessionEnd" || kind === "Interrupt" || kind === "StopFailure") {
      await rm(path, { force: true });
      await rm(metadataPath, { force: true });
      return;
    }
    const pid = hostPid();
    if (!pid) return;
    if (metadata.pid && metadata.pid !== pid) metadata = { foreground: null, agents: [], pending: [] };
    metadata.pid = pid;
    if (kind === "SessionStart") {
      if (event.source !== "compact") {
        await rm(path, { force: true });
        await rm(metadataPath, { force: true });
      }
      return;
    }
    const agent = typeof event.agent_id === "string" && event.agent_id
      ? createHash("sha256").update(event.agent_id).digest("hex") : null;
    const callId = typeof event.tool_use_id === "string" && event.tool_use_id
      ? createHash("sha256").update(event.tool_use_id).digest("hex") : null;
    const elicitationId = typeof event.mcp_server_name === "string" && event.mcp_server_name
      ? "elicitation:" + createHash("sha256").update(event.mcp_server_name).digest("hex") + ":" +
        (typeof event.elicitation_id === "string" && event.elicitation_id
          ? createHash("sha256").update(event.elicitation_id).digest("hex") : "form")
      : null;
    if (kind === "SubagentStart" && agent) {
      metadata.agents = [...new Set([...metadata.agents, agent])];
    } else if (kind === "SubagentStop" && agent) {
      metadata.agents = metadata.agents.filter(id => id !== agent);
    } else if (agent) {
      return;
    } else if (kind === "Stop") {
      metadata.foreground = null;
      metadata.pending = [];
    } else if (kind === "PermissionRequest" || (kind === "PreToolUse" &&
      (event.tool_name === "AskUserQuestion" || (source === "codex" && event.tool_name === "request_user_input"))) || kind === "Elicitation") {
      metadata.pending = [...new Set([...metadata.pending, (kind === "Elicitation" ? elicitationId : callId) || "unknown"])];
      metadata.foreground = "input";
    } else if (["UserPromptSubmit", "PreToolUse", "PostToolUse", "PostToolUseFailure", "ElicitationResult"].includes(kind)) {
      if (kind === "UserPromptSubmit") metadata.pending = [];
      else if (kind === "ElicitationResult" && elicitationId)
        metadata.pending = metadata.pending.filter(id => id !== elicitationId);
      else if (["PostToolUse", "PostToolUseFailure"].includes(kind) && callId)
        metadata.pending = metadata.pending.filter(id => id !== callId);
      metadata.foreground = metadata.pending.length ? "input" : "running";
    } else return;
    const state = metadata.foreground || (metadata.agents.length ? "background" : null);
    if (!state) {
      await rm(path, { force: true });
      await rm(metadataPath, { force: true });
      return;
    }
    await writeFile(metadataPath, JSON.stringify(metadata), { mode: 0o600 });
    let previous;
    try { previous = JSON.parse(await readFile(path, "utf8")); } catch {}
    const now = new Date().toISOString();
    const clean = value => String(value).replace(/[\x00-\x1f\x7f]/g, "").trim().slice(0, 100);
    const title = clean(process.env.TOKEN_TRACKER_ACTIVITY_TITLE || "") || "Session " + hash.slice(0, 6);
    const value = { source, project: clean(basename(event.cwd)) || "Project", title, state, since: previous?.state === state ? previous.since : now, pid, updated: now };
    const temp = join(directory, "." + hash + "." + randomUUID());
    await writeFile(temp, JSON.stringify(value), { mode: 0o600 });
    await rename(temp, path);
  } finally { await rm(lock, { recursive: true, force: true }); }
}
main().catch(() => {}).finally(() => { if (source === "codex") process.stdout.write("{}"); });
