import { expect, test, type Page } from "@playwright/test";

async function openWidget(page: Page, usedPercent: number, style: "donut" | "progress_bar" = "donut") {
  await page.addInitScript(({ usedPercent, style }) => {
    (window as any).__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: "widget" } },
      transformCallback: () => 1,
      invoke: async (command: string) => {
        if (command === "get_settings") return { settings: { widgetChartStyle: style, widgetShowRemaining: false, widgetHarnesses: ["antigravity", "claude"] } };
        if (command === "get_quota_windows") return {
          windows: [
            { harness: "antigravity", label: "Weekly", usedPercent, resetsAt: null },
            { harness: "claude", label: "Session", usedPercent: 25, resetsAt: null },
            { harness: "claude", label: "Weekly", usedPercent: 75, resetsAt: null },
          ],
          authRequired: [], antigravityCliAvailable: true,
        };
        if (command === "plugin:window|is_visible") return true;
        if (command === "plugin:event|listen") return 1;
        return null;
      },
    };
  }, { usedPercent, style });
  await page.goto("/?view=widget");
  await expect(page.getByRole("progressbar", { name: "Antigravity Weekly used" })).toBeVisible();
}

for (const value of [0, 40, 100]) {
  test(`single quota shows full circle at ${value}%`, async ({ page }) => {
    await openWidget(page, value);
    const ring = page.locator("section.antigravity .ring");
    await expect(ring.locator("circle.ring-track")).toHaveCount(1);
    await expect(ring.locator("path")).toHaveCount(0);
    await expect(page.getByRole("progressbar", { name: "Antigravity Weekly used" })).toHaveAttribute("aria-valuenow", String(value));
    const fill = ring.locator("circle.ring-fill");
    if (value === 0) await expect(fill).toHaveCount(0);
    else await expect(fill).toHaveAttribute("stroke-dasharray", `${value} 100`);
    const paired = page.locator("section.claude .ring");
    await expect(paired.locator("path.ring-track")).toHaveCount(2);
    await expect(paired.locator("path.ring-fill").nth(0)).toHaveAttribute("stroke-dasharray", "25 100");
    await expect(paired.locator("path.ring-fill").nth(1)).toHaveAttribute("stroke-dasharray", "75 100");
  });
}

test("single quota keeps one standard-width progress bar", async ({ page }) => {
  await openWidget(page, 40, "progress_bar");
  const bar = page.getByRole("progressbar", { name: "Antigravity Weekly used" });
  await expect(bar).toHaveAttribute("aria-valuenow", "40");
  await expect(bar).toHaveCSS("width", "40px");
  await expect(bar.locator(".fill")).toHaveCSS("width", "16px");
  await expect(page.locator("section.antigravity [role=progressbar]")).toHaveCount(1);
});
