import { test, expect } from "@playwright/test";
import { readFile } from "node:fs/promises";
import { readFileSync } from "node:fs";

const { version } = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8"));

test.beforeEach(async ({ page }) => {
  await page.clock.install({ time: new Date(2026, 11, 4, 12) });
  await page.goto("/");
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

test("restores relative and custom date selections across reloads", async ({ page }) => {
  const trigger = page.getByRole("button", { name: "Date range" });
  const popup = page.getByRole("dialog", { name: "Choose date range" });
  await expect(trigger).toContainText("This month");
  await trigger.click();
  await expect(popup.getByRole("button", { name: "Friday, December 4, 2026" })).toBeDisabled();
  await expect(popup.getByRole("button", { name: "Next month" })).toBeDisabled();
  await popup.getByRole("button", { name: "Yesterday", exact: true }).click();
  await page.reload();
  await expect(trigger).toContainText("Yesterday");
  await trigger.click();
  await expect(popup.getByRole("button", { name: "Thursday, December 3, 2026" })).toHaveAttribute("aria-pressed", "true");
  await popup.getByRole("button", { name: "Cancel" }).click();
  await page.clock.fastForward("24:00:00");
  await page.reload();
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
  await expect(trigger).toContainText("Dec 1, 2026");
  await expect(trigger).toContainText("Dec 3, 2026");
  await expect(page.getByTestId("session-row")).toHaveCount(3);
  await trigger.click();
  await popup.getByRole("button", { name: "All dates", exact: true }).click();
  await page.reload();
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
