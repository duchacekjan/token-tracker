import { test, expect } from "@playwright/test";

test("sidebar switches between dashboard and settings", async ({ page }) => {
  await page.goto("/");
  const dashboard = page.getByRole("button", { name: "Dashboard" });
  const settings = page.getByRole("button", { name: "Settings" });
  await expect(dashboard).toHaveAttribute("aria-current", "page");
  await settings.click();
  await expect(settings).toHaveAttribute("aria-current", "page");
  await expect(page.getByRole("heading", { name: "Widget" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Back" })).toHaveCount(0);
  await dashboard.click();
  await expect(dashboard).toHaveAttribute("aria-current", "page");
  await expect(page.getByTestId("source-filter")).toBeVisible();
});

test("available update requires confirmation before installing", async ({ page }) => {
  await page.addInitScript(() => {
    const w = window as any;
    w.__calls = [];
    w.isTauri = true;
    w.__TAURI_INTERNALS__ = {
      transformCallback: () => 1,
      invoke: async (command: string) => {
        w.__calls.push(command);
        if (command === "plugin:updater|check") return { rid: 42, version: "0.7.0", currentVersion: "0.6.0" };
        if (command === "list_sessions") return [];
        if (command === "get_db_warning") return null;
        if (command === "plugin:event|listen") return 1;
        return null;
      },
    };
  });
  await page.goto("/");
  const update = page.getByRole("button", { name: "Install update 0.7.0" });
  await expect(update).toBeVisible();
  await expect(page.locator(".sidebar-bottom button").first()).toHaveAttribute("aria-label", "Install update 0.7.0");
  page.once("dialog", dialog => dialog.dismiss());
  await update.click();
  expect(await page.evaluate(() => (window as any).__calls)).not.toContain("plugin:updater|download_and_install");
  page.once("dialog", dialog => dialog.accept());
  await update.click();
  await expect.poll(() => page.evaluate(() => (window as any).__calls)).toContain("plugin:updater|download_and_install");
  await expect.poll(() => page.evaluate(() => (window as any).__calls)).toContain("plugin:process|restart");
});
