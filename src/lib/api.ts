import { invoke } from "@tauri-apps/api/core";
import type {
  ClaudeInstall,
  PricingStatus,
  QuotaResult,
  QuotaWindow,
  SessionDetail,
  SessionKey,
  SessionSummary,
  Settings,
  SettingsView,
  Source,
  WidgetMode,
} from "./types";
import { mockApi } from "./mock";
import { version } from "../../package.json";

const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export const listSessions = (): Promise<SessionSummary[]> =>
  inTauri ? invoke<SessionSummary[]>("list_sessions") : mockApi.listSessions();

export const getSession = (source: Source, id: string): Promise<SessionDetail> =>
  inTauri ? invoke<SessionDetail>("get_session", { source, id }) : mockApi.getSession(source, id);

export const getSettings = (): Promise<SettingsView> =>
  inTauri ? invoke<SettingsView>("get_settings") : mockApi.getSettings();

export const getVersionLabel = (): Promise<string | null> =>
  inTauri ? invoke<string | null>("get_version_label") : Promise.resolve(null);

/** Display version: the desktop label (with -dev in debug builds), else the bundled package version. */
export const resolveVersionLabel = (): Promise<string> =>
  getVersionLabel().then((value) => value || version).catch(() => version);

export const getQuotaWindows = (): Promise<QuotaResult> =>
  inTauri ? invoke<QuotaResult>("get_quota_windows") : Promise.resolve({ windows: [], authRequired: [] });

export const getClaudeInstall = (): Promise<ClaudeInstall> =>
  inTauri
    ? invoke<ClaudeInstall>("get_claude_install")
    : Promise.resolve({ cliAvailable: true, desktopInstalled: false, desktopOnly: false });

export const refreshQuotaAuth = (harness: Source): Promise<void> =>
  inTauri ? invoke<void>("refresh_quota_auth", { harness }) : Promise.resolve();

export const refreshAntigravityQuota = (): Promise<QuotaWindow[]> =>
  inTauri ? invoke<QuotaWindow[]>("refresh_antigravity_quota") : Promise.resolve([]);

export const saveSettings = (settings: Settings): Promise<SettingsView> =>
  inTauri ? invoke<SettingsView>("save_settings", { settings }) : mockApi.saveSettings(settings);

export const pickDirectory = (): Promise<string | null> =>
  inTauri ? invoke<string | null>("pick_directory") : Promise.resolve(null);

export const getDbWarning = (): Promise<string | null> =>
  inTauri ? invoke<string | null>("get_db_warning") : mockApi.getDbWarning();

export const refreshPricing = (): Promise<PricingStatus> =>
  inTauri ? invoke<PricingStatus>("refresh_pricing") : mockApi.refreshPricing();

export const getSessionsDetail = (keys: SessionKey[]): Promise<SessionDetail[]> =>
  inTauri ? invoke<SessionDetail[]>("get_sessions_detail", { keys }) : mockApi.getSessionsDetail(keys);

export const openDashboard = (): Promise<void> =>
  inTauri ? invoke<void>("open_dashboard") : Promise.resolve();

export const widgetLayout = (mode: WidgetMode, width: number, height: number): Promise<void> =>
  inTauri ? invoke<void>("widget_layout", { mode, width, height }) : Promise.resolve();

export const widgetDockDrag = (deltaY: number): Promise<void> =>
  inTauri ? invoke<void>("widget_dock_drag", { deltaY }) : Promise.resolve();

export const widgetDockEnd = (): Promise<void> =>
  inTauri ? invoke<void>("widget_dock_end") : Promise.resolve();

export const getWidgetMode = (): Promise<WidgetMode> =>
  inTauri ? invoke<WidgetMode>("widget_mode") : Promise.resolve("expanded");

/** Tauri: native save dialog; returns saved path or null if cancelled. Browser: Blob download; returns defaultName. */
export async function saveCsv(defaultName: string, contents: string): Promise<string | null> {
  if (inTauri) return invoke<string | null>("save_csv", { defaultName, contents });
  const url = URL.createObjectURL(new Blob([contents], { type: "text/csv;charset=utf-8" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = defaultName;
  a.style.display = "none";
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 0);
  return defaultName;
}

/** Tauri: restart the app as a single instance after an update (avoids a ghost Dock tile on macOS). */
export const relaunchAfterUpdate = (): Promise<void> =>
  inTauri ? invoke<void>("relaunch_after_update") : Promise.resolve();
