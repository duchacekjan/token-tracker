import { expect, test } from "@playwright/test";

test("harness with credentials but no quota shows a Refresh button", async ({ page }) => {
  await page.addInitScript(() => {
    (window as any).__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: "widget" } },
      transformCallback: () => 1,
      invoke: async (command: string) => {
        if (command === "get_settings") return { settings: { widgetChartStyle: "progress_bar", widgetShowRemaining: false, widgetHarnesses: ["codex"] } };
        if (command === "get_quota_windows") return { windows: [], authRequired: [], credentialsFound: ["codex"], antigravityCliAvailable: true };
        if (command === "plugin:window|is_visible") return true;
        if (command === "plugin:event|listen") return 1;
        return null;
      },
    };
  });
  await page.goto("/?view=widget");
  await expect(page.locator("section.codex h2")).toHaveText("Codex CLI");
  await expect(page.getByRole("button", { name: "Refresh Codex CLI quota" })).toBeVisible();
});
