import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtemp, readdir, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

// Build first with cargo build --manifest-path src-tauri/activity-hook/Cargo.toml.
const hookBinary = join("src-tauri", "activity-hook", "target", "debug", process.platform === "win32" ? "token-tracker-hook.exe" : "token-tracker-hook");
import { spawnSync } from "node:child_process";

test("hook records only approved fields and clears on stop", async () => {
  const home = await mkdtemp(join(tmpdir(), "activity-hook-"));
  const run = (event, extra = {}) => spawnSync(hookBinary, ["claude"], {
    input: JSON.stringify({ session_id: "secret-id", cwd: "/private/example", hook_event_name: event, prompt: "private prompt", ...extra }),
    env: { ...process.env, HOME: home, USERPROFILE: home, TOKEN_TRACKER_ACTIVITY_PID: String(process.pid) },
    encoding: "utf8",
  });
  try {
    assert.equal(run("UserPromptSubmit").status, 0);
    const dir = join(home, ".token-tracker", "activity");
    const file = (await readdir(dir)).find(name => name.endsWith(".json"));
    const initial = JSON.parse(await readFile(join(dir, file), "utf8"));
    assert.deepEqual(Object.keys(initial).sort(), ["pid", "project", "since", "source", "state", "title", "updated"]);
    assert.equal(initial.project, "example");
    assert.equal(initial.state, "running");
    assert.ok(!JSON.stringify(initial).includes("private"));
    run("PreToolUse", { tool_name: "AskUserQuestion", tool_use_id: "question" });
    assert.equal(JSON.parse(await readFile(join(dir, file), "utf8")).state, "input");
    run("PostToolUse", { tool_name: "Bash", tool_use_id: "other" });
    assert.equal(JSON.parse(await readFile(join(dir, file), "utf8")).state, "input");
    run("PostToolUse", { tool_name: "AskUserQuestion", tool_use_id: "question" });
    assert.equal(JSON.parse(await readFile(join(dir, file), "utf8")).state, "running");
    run("Elicitation", { mcp_server_name: "server" });
    run("PostToolUse", { tool_use_id: "other" });
    assert.equal(JSON.parse(await readFile(join(dir, file), "utf8")).state, "input");
    run("ElicitationResult", { mcp_server_name: "other" });
    assert.equal(JSON.parse(await readFile(join(dir, file), "utf8")).state, "input");
    run("ElicitationResult", { mcp_server_name: "server" });
    assert.equal(JSON.parse(await readFile(join(dir, file), "utf8")).state, "running");
    run("SubagentStart", { agent_id: "agent-secret" });
    run("Stop");
    assert.equal(JSON.parse(await readFile(join(dir, file), "utf8")).state, "background");
    run("PreToolUse", { agent_id: "agent-secret", tool_name: "Bash" });
    assert.equal(JSON.parse(await readFile(join(dir, file), "utf8")).state, "background");
    run("SubagentStop", { agent_id: "agent-secret" });
    assert.deepEqual(await readdir(dir), []);
    run("UserPromptSubmit");
    run("StopFailure", { error: "rate_limit", error_details: "sensitive" });
    const limited = JSON.parse(await readFile(join(dir, file), "utf8"));
    assert.equal(limited.state, "out_of_usage");
    assert.ok(!JSON.stringify(limited).includes("sensitive"));
    run("UserPromptSubmit");
    assert.equal(JSON.parse(await readFile(join(dir, file), "utf8")).state, "running");
    run("StopFailure");
    assert.deepEqual(await readdir(dir), []);
    run("UserPromptSubmit");
    run("Interrupt");
    assert.deepEqual(await readdir(dir), []);
    run("UserPromptSubmit");
    run("SessionStart", { source: "resume" });
    assert.deepEqual(await readdir(dir), []);
  } finally { await rm(home, { recursive: true, force: true }); }
});

test("Codex paired subagents and blocking input remain ordered", async () => {
  const home = await mkdtemp(join(tmpdir(), "activity-codex-"));
  const run = (event, extra = {}) => spawnSync(hookBinary, ["codex"], {
    input: JSON.stringify({ session_id: "codex-id", cwd: "/tmp/example", hook_event_name: event, ...extra }),
    env: { ...process.env, HOME: home, USERPROFILE: home, TOKEN_TRACKER_ACTIVITY_PID: String(process.pid) },
    encoding: "utf8",
  });
  const dir = join(home, ".token-tracker", "activity");
  try {
    assert.equal(run("UserPromptSubmit").stdout, "{}");
    const file = (await readdir(dir)).find(name => name.endsWith(".json"));
    const state = async () => JSON.parse(await readFile(join(dir, file), "utf8")).state;
    run("SubagentStart", { agent_id: "a" });
    run("SubagentStart", { agent_id: "b" });
    run("PreToolUse", { tool_name: "request_user_input" });
    assert.equal(await state(), "input");
    run("SubagentStop", { agent_id: "a" });
    assert.equal(await state(), "input");
    run("SessionStart", { source: "compact" });
    run("Stop");
    assert.equal(await state(), "background");
    run("SubagentStop", { agent_id: "b" });
    assert.deepEqual(await readdir(dir), []);
    run("UserPromptSubmit");
    run("Interrupt");
    assert.deepEqual(await readdir(dir), []);
    run("UserPromptSubmit");
    run("SessionStart", { source: "resume" });
    assert.deepEqual(await readdir(dir), []);
  } finally { await rm(home, { recursive: true, force: true }); }
});
