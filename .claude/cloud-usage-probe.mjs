// Throwaway probe: records counts only, never message content, no network.
// Hook mode: reads hook JSON from stdin, appends one result line to
// os.tmpdir()/cloud-usage-probe.jsonl, prints nothing to stdout, exits 0.
// Manual mode: node cloud-usage-probe.mjs <transcript_path> prints result to stdout.
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const OUT_FILE = path.join(os.tmpdir(), "cloud-usage-probe.jsonl");

function sha12(text) {
  return crypto.createHash("sha256").update(text).digest("hex").slice(0, 12);
}

function num(value) {
  return typeof value === "number" && Number.isFinite(value) ? value : 0;
}

function sortedUnique(values) {
  return [...new Set(values.filter((v) => typeof v === "string"))].sort();
}

function readHookInput() {
  const text = fs.readFileSync(0, "utf8");
  return text.trim() ? JSON.parse(text) : {};
}

function buildResult(input, transcriptPath) {
  const result = {
    at: new Date().toISOString(),
    event: input.hook_event_name ?? null,
    remote: process.env.CLAUDE_CODE_REMOTE ?? null,
    hasRemoteSessionId: Boolean(process.env.CLAUDE_CODE_REMOTE_SESSION_ID),
    sessionId: input.session_id ?? null,
    transcriptPath,
    transcriptReadable: false,
    lines: 0,
    parseErrors: 0,
    assistantLines: 0,
    usageLines: 0,
    missingIds: 0,
    uniqueMessages: 0,
    models: [],
    totals: { input: 0, output: 0, cacheCreation: 0, cacheRead: 0 },
    idHashes: [],
    firstAt: null,
    lastAt: null,
    usageKeys: [],
    versions: [],
    entrypoints: [],
  };

  let raw;
  try {
    raw = fs.readFileSync(transcriptPath, "utf8");
  } catch {
    return result;
  }
  result.transcriptReadable = true;

  const rawLines = raw.split("\n").filter((line) => line.trim() !== "");
  result.lines = rawLines.length;

  // Last usage entry per key wins; Map keeps first-seen insertion order.
  const usageByKey = new Map();
  const versions = [];
  const entrypoints = [];
  const usageKeyNames = [];
  const timestamps = [];

  rawLines.forEach((line, index) => {
    let obj;
    try {
      obj = JSON.parse(line);
    } catch {
      result.parseErrors += 1;
      return;
    }
    if (obj === null || typeof obj !== "object") return;

    if (typeof obj.timestamp === "string") timestamps.push(obj.timestamp);
    if (typeof obj.version === "string") versions.push(obj.version);
    if (typeof obj.entrypoint === "string") entrypoints.push(obj.entrypoint);

    if (obj.type !== "assistant") return;
    result.assistantLines += 1;

    const message = obj.message;
    if (!message || typeof message !== "object" || !message.usage || typeof message.usage !== "object") {
      return;
    }
    result.usageLines += 1;

    for (const name of Object.keys(message.usage)) usageKeyNames.push(name);

    let key;
    if (typeof message.id === "string" && typeof obj.requestId === "string") {
      key = `${message.id}:${obj.requestId}`;
    } else {
      result.missingIds += 1;
      key = String(index);
    }
    usageByKey.set(key, { usage: message.usage, model: message.model });
  });

  const models = [];
  for (const { usage, model } of usageByKey.values()) {
    result.totals.input += num(usage.input_tokens);
    result.totals.output += num(usage.output_tokens);
    result.totals.cacheCreation += num(usage.cache_creation_input_tokens);
    result.totals.cacheRead += num(usage.cache_read_input_tokens);
    if (typeof model === "string") models.push(model);
  }

  result.uniqueMessages = usageByKey.size;
  result.models = sortedUnique(models.filter((m) => m !== "<synthetic>"));
  result.idHashes = [...usageByKey.keys()].map(sha12);
  result.usageKeys = sortedUnique(usageKeyNames);
  result.versions = sortedUnique(versions);
  result.entrypoints = sortedUnique(entrypoints);
  timestamps.sort();
  result.firstAt = timestamps[0] ?? null;
  result.lastAt = timestamps[timestamps.length - 1] ?? null;

  return result;
}

function main() {
  const manualPath = process.argv[2];
  const manual = manualPath !== undefined;

  const sink = (obj) => {
    if (manual) {
      process.stdout.write(JSON.stringify(obj, null, 2) + "\n");
    } else {
      fs.appendFileSync(OUT_FILE, JSON.stringify(obj) + "\n");
    }
  };

  let eventName = manual ? "manual" : null;
  try {
    const input = manual ? { hook_event_name: "manual" } : readHookInput();
    eventName = input.hook_event_name ?? null;
    const transcriptPath = manual ? manualPath : input.transcript_path;
    sink(buildResult(input, transcriptPath ?? null));
  } catch (err) {
    try {
      sink({ event: eventName, error: err instanceof Error ? err.message : String(err) });
    } catch {
      // Swallow sink failures; the hook must always exit 0.
    }
  }
  process.exitCode = 0;
}

main();
