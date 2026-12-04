import { test, expect } from "@playwright/test";
import { readFile } from "node:fs/promises";

test.beforeEach(async ({ page }) => {
  await page.clock.install({ time: new Date(2026, 11, 4, 12) });
  await page.goto("/");
  await expect(page.getByTestId("session-row")).toHaveCount(6);
});

test("filters sessions and updates the harness breakdown", async ({ page }) => {
  await page.getByTestId("harness-pie").hover();
  const tooltip = page.getByTestId("harness-tooltip");
  await expect(tooltip).toBeVisible();
  await expect(page.getByTestId("harness-claude")).toContainText("75.4%");
  await expect(page.getByTestId("harness-codex")).toContainText("24.6%");
  await page.getByTestId("source-filter").selectOption("codex");
  await expect(page.getByTestId("session-row")).toHaveCount(3);
  await page.getByTestId("harness-pie").hover();
  await expect(page.getByTestId("harness-codex")).toContainText("100.0%");
  await expect(page.getByTestId("harness-claude")).toHaveCount(0);
  await page.getByTestId("search-filter").fill("no-such-session");
  await expect(page.getByTestId("no-matches")).toBeVisible();
});

test("restores relative and custom date selections across reloads", async ({ page }) => {
  const preset = page.getByTestId("date-preset");
  await expect(preset).toHaveValue("this-month");
  await preset.selectOption("yesterday");
  await page.reload();
  await expect(preset).toHaveValue("yesterday");
  await page.clock.fastForward("24:00:00");
  await page.reload();
  await expect(preset).toHaveValue("yesterday");
  await preset.selectOption("custom");
  await expect(page.getByTestId("date-from")).toHaveValue("2026-12-04");
  await page.getByTestId("date-from").fill("2026-12-01");
  await page.getByTestId("date-to").fill("2026-12-03");
  await page.reload();
  await expect(preset).toHaveValue("custom");
  await expect(page.getByTestId("date-from")).toHaveValue("2026-12-01");
  await expect(page.getByTestId("date-to")).toHaveValue("2026-12-03");
  await page.getByTestId("clear-dates").click();
  await page.reload();
  await expect(preset).toHaveValue("all");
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
