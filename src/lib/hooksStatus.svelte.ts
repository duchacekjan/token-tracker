import { invoke, isTauri } from "@tauri-apps/api/core";

export type HookSource = "codex" | "claude";
export type HookResult = { status: "installed" | "missing" | "outdated" | "error"; message?: string };

const sources: HookSource[] = ["codex", "claude"];

/** Shared activity hook status, so the sidebar and Settings show the same state. */
export const hookState = $state<{ hooks: Partial<Record<HookSource, HookResult>>; busy: Partial<Record<HookSource, boolean>> }>({
  hooks: {},
  busy: {},
});

export function hooksNeedReinstall(): boolean {
  return sources.some((source) => hookState.hooks[source]?.status === "outdated");
}

export async function manageHook(source: HookSource, action: "status" | "install" | "uninstall") {
  if (hookState.busy[source]) return;
  hookState.busy[source] = true;
  try {
    hookState.hooks[source] = await invoke<HookResult>("activity_hooks", { action, source });
  } catch (e) {
    hookState.hooks[source] = { status: "error", message: String(e) };
  } finally {
    hookState.busy[source] = false;
  }
}

export function checkHooks() {
  if (!isTauri()) return;
  for (const source of sources) void manageHook(source, "status");
}
