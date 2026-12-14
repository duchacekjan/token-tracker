import { test, expect } from "@playwright/test";
import { readFile } from "node:fs/promises";
import { readFileSync } from "node:fs";

const { version } = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8"));

test.beforeEach(async ({ page }) => {
  await page.clock.install({ time: new Date(2026, 11, 4, 12) });
  await page.goto("/");
  await page.getByRole("button", { name: "Data", exact: true }).click();
  await expect(page.getByTestId("session-row")).toHaveCount(6);
});

test("filters sessions and updates the harness breakdown", async ({ page }) => {
  const total = page.locator("tfoot tr.total-row");
  await total.locator("td").last().hover();
  const tooltip = page.getByTestId("harness-tooltip");
  await expect(tooltip).toBeVisible();
  await expect(page.getByTestId("harness-claude")).toContainText("75.4%");
  await expect(page.getByTestId("harness-codex")).toContainText("24.6%");
  await page.getByTestId("source-filter").selectOption("codex");
  await expect(page.getByTestId("session-row")).toHaveCount(3);
  await total.focus();
  await expect(tooltip).toBeVisible();
  await expect(page.getByTestId("harness-codex")).toContainText("100.0%");
  await expect(page.getByTestId("harness-claude")).toHaveCount(0);
  await page.getByTestId("search-filter").fill("no-such-session");
  await expect(page.getByTestId("no-matches")).toBeVisible();
});

test("shows the app version in the window title", async ({ page }) => {
  await expect(page).toHaveTitle(`Token Tracker v${version}`);
  await expect(page.getByLabel("App version")).toHaveCount(0);
});

test("window title shows the desktop-reported -dev version label", async ({ browser }) => {
  const context = await browser.newContext();
  const page = await context.newPage();
  await page.addInitScript(() => {
    (window as any).__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: "main" } },
      transformCallback: () => 1,
      invoke: async (command: string) => {
        if (command === "get_version_label") return "9.9.9-dev";
        if (command === "list_sessions") return [];
        return null;
      },
    };
  });
  await page.goto("/");
  await expect(page).toHaveTitle("Token Tracker v9.9.9-dev");
  await context.close();
});

test("paginates sessions and adapts to narrow screens", async ({ page }) => {
  const sessions = await page.evaluate(async () => {
    const { mockApi } = await import("../src/lib/mock");
    const samples = await mockApi.listSessions();
    return Array.from({ length: 126 }, (_, index) => ({
      ...samples[index % samples.length],
      id: `pagination-${index}`,
    }));
  });
  await page.addInitScript((data) => {
    (window as any).__TAURI_INTERNALS__ = {
      transformCallback: () => 1,
      invoke: async (command: string) => {
        if (command === "list_sessions") return data;
        if (command === "plugin:event|listen") return 1;
        return null;
      },
    };
  }, sessions);
  await page.reload();
  await page.getByRole("button", { name: "Data", exact: true }).click();

  const pagination = page.getByRole("navigation", { name: "Session pages" });
  const first = pagination.getByRole("button", { name: "First page" });
  const previous = pagination.getByRole("button", { name: "Previous page" });
  const next = pagination.getByRole("button", { name: "Next page" });
  const last = pagination.getByRole("button", { name: "Last page" });
  await expect(page.getByTestId("session-row")).toHaveCount(20);
  await expect(pagination.getByLabel("Showing 1 to 20 of 126 sessions")).toBeVisible();
  await expect(first).toBeDisabled();
  await expect(previous).toBeDisabled();
  await next.click();
  await expect(pagination.getByLabel("Showing 21 to 40 of 126 sessions")).toBeVisible();
  await pagination.getByRole("button", { name: "Page 3", exact: true }).click();
  await expect(pagination.getByRole("button", { name: "Page 3", exact: true })).toHaveAttribute("aria-current", "page");
  await previous.click();
  await expect(pagination.getByLabel("Showing 21 to 40 of 126 sessions")).toBeVisible();
  await last.click();
  await expect(pagination.getByLabel("Showing 121 to 126 of 126 sessions")).toBeVisible();
  await expect(next).toBeDisabled();
  await expect(last).toBeDisabled();
  await first.click();
  await pagination.getByRole("combobox", { name: "Rows per page" }).selectOption("50");
  await expect(pagination.getByLabel("Showing 1 to 50 of 126 sessions")).toBeVisible();
  await last.click();
  await page.getByTestId("source-filter").selectOption("codex");
  await expect(pagination.getByLabel("Showing 51 to 63 of 63 sessions")).toBeVisible();
  await page.getByTestId("search-filter").fill("no-such-session");
  await expect(page.getByTestId("no-matches")).toBeVisible();
  await expect(first).toBeDisabled();
  await expect(last).toBeDisabled();
  await page.getByTestId("search-filter").clear();
  await page.getByTestId("source-filter").selectOption("all");
  await pagination.getByRole("combobox", { name: "Rows per page" }).selectOption("20");
  const desktopNumbers = await pagination.locator("button[aria-label^='Page ']:visible").count();

  await page.setViewportSize({ width: 420, height: 800 });
  for (const button of [first, previous, next, last]) await expect(button).toBeVisible();
  const narrowNumbers = await pagination.locator("button[aria-label^='Page ']:visible").count();
  expect(narrowNumbers).toBeLessThan(desktopNumbers);
  const layout = await pagination.evaluate((element) => {
    const buttons = [...element.querySelectorAll("button")].filter((button) => button.getBoundingClientRect().width > 0);
    return { top: buttons.map((button) => button.getBoundingClientRect().top), overflow: element.scrollWidth > element.clientWidth };
  });
  expect(new Set(layout.top).size).toBe(1);
  expect(layout.overflow).toBe(false);
});

test("restores relative and custom date selections across reloads", async ({ page }) => {
  const trigger = page.getByRole("button", { name: "Date range" });
  const popup = page.getByRole("dialog", { name: "Choose date range" });
  await expect(trigger).toContainText("This month");
  await trigger.click();
  await expect(popup.getByRole("button", { name: "Friday, December 4, 2026" })).toBeDisabled();
  await expect(popup.getByRole("button", { name: "Next month" })).toBeDisabled();
  await popup.getByRole("button", { name: "Yesterday", exact: true }).click();
  await page.reload();
  await page.getByRole("button", { name: "Data", exact: true }).click();
  await expect(trigger).toContainText("Yesterday");
  await trigger.click();
  await expect(popup.getByRole("button", { name: "Thursday, December 3, 2026" })).toHaveAttribute("aria-pressed", "true");
  await popup.getByRole("button", { name: "Cancel" }).click();
  await page.clock.fastForward("24:00:00");
  await page.reload();
  await page.getByRole("button", { name: "Data", exact: true }).click();
  await expect(trigger).toContainText("Yesterday");
  await trigger.click();
  await expect(popup.getByRole("button", { name: "Friday, December 4, 2026" })).toHaveAttribute("aria-pressed", "true");
  await popup.getByRole("button", { name: "Cancel" }).click();

  await trigger.click();
  await popup.getByRole("button", { name: "Custom", exact: true }).click();
  await popup.getByRole("button", { name: "Tuesday, December 1, 2026" }).click();
  await expect(popup.getByRole("button", { name: "Apply" })).toBeDisabled();
  await popup.getByRole("button", { name: "Thursday, December 3, 2026" }).click();
  await popup.getByRole("button", { name: "Cancel" }).click();
  await expect(trigger).toContainText("Yesterday");

  await trigger.click();
  await popup.getByRole("button", { name: "Custom", exact: true }).click();
  await popup.getByRole("button", { name: "Tuesday, December 1, 2026" }).click();
  await popup.getByRole("button", { name: "Thursday, December 3, 2026" }).click();
  await popup.getByRole("button", { name: "Apply" }).click();
  await page.reload();
  await page.getByRole("button", { name: "Data", exact: true }).click();
  await expect(trigger).toContainText("Dec 1, 2026");
  await expect(trigger).toContainText("Dec 3, 2026");
  await expect(page.getByTestId("session-row")).toHaveCount(3);
  await trigger.click();
  await popup.getByRole("button", { name: "All dates", exact: true }).click();
  await page.reload();
  await page.getByRole("button", { name: "Data", exact: true }).click();
  await expect(trigger).toContainText("All dates");
  await expect(page.getByTestId("session-row")).toHaveCount(6);
});

test("exports the filtered sessions as CSV", async ({ page }) => {
  await page.getByTestId("source-filter").selectOption("codex");
  await page.getByTestId("open-export").click();
  const downloadPromise = page.waitForEvent("download");
  await page.getByTestId("confirm-export").click();
  const download = await downloadPromise;
  expect(download.suggestedFilename()).toMatch(/\.csv$/);
  const csv = await readFile((await download.path())!, "utf8");
  const rows = csv.trim().split(/\r?\n/);
  expect(rows).toHaveLength(4);
  expect(rows[0]).toContain("session_id");
  expect(rows.slice(1).every(row => row.startsWith("codex,"))).toBe(true);
});
