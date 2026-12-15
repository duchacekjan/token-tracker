import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtemp, readdir, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { spawnSync } from "node:child_process";

test("hook records only approved fields and clears on stop", async () => {
  const home = await mkdtemp(join(tmpdir(), "activity-hook-"));
  const run = (event, extra = {}) => spawnSync(process.execPath, ["scripts/activity-hook.mjs", "claude"], {
    input: JSON.stringify({ session_id: "secret-id", cwd: "/private/example", hook_event_name: event, prompt: "private prompt", ...extra }),
    env: { ...process.env, HOME: home, USERPROFILE: home, TOKEN_TRACKER_ACTIVITY_PID: String(process.pid) },
    encoding: "utf8",
  });
  try {
    assert.equal(run("UserPromptSubmit").status, 0);
    const dir = join(home, ".token-tracker", "activity");
    const [file] = await readdir(dir);
    const initial = JSON.parse(await readFile(join(dir, file), "utf8"));
    assert.deepEqual(Object.keys(initial).sort(), ["pid", "project", "since", "source", "state", "title", "updated"]);
    assert.equal(initial.project, "example");
    assert.equal(initial.state, "running");
    assert.ok(!JSON.stringify(initial).includes("private"));
    run("PreToolUse", { tool_name: "AskUserQuestion" });
    assert.equal(JSON.parse(await readFile(join(dir, file), "utf8")).state, "input");
    run("PostToolUse", { tool_name: "AskUserQuestion" });
    assert.equal(JSON.parse(await readFile(join(dir, file), "utf8")).state, "running");
    run("Stop");
    assert.deepEqual(await readdir(dir), []);
  } finally { await rm(home, { recursive: true, force: true }); }
});
