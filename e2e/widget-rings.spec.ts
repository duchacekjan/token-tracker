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
            { harness: "antigravity", label: "Weekly", usedPercent, resetsAt: new Date(Date.now() + 4 * 24 * 60 * 60 * 1000).toISOString() },
            { harness: "claude", label: "Session", usedPercent: 25, resetsAt: null },
            { harness: "claude", label: "Weekly", usedPercent: 75, resetsAt: new Date(Date.now() + 3 * 60 * 60 * 1000).toISOString() },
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

test("progress bars share a column with and without reset times", async ({ page }) => {
  await page.setViewportSize({ width: 194, height: 300 });
  await openWidget(page, 40, "progress_bar");
  const rows = page.locator(".progress-window");
  await expect(rows).toHaveCount(3);
  await expect(rows.nth(0).locator(".reset")).toHaveCount(0);
  await expect(rows.nth(1).locator(".reset")).toBeVisible();
  await expect(rows.nth(2).locator(".reset")).toBeVisible();

  const geometry = await rows.evaluateAll((elements) => elements.map((row) => {
    const track = row.querySelector(".track")!.getBoundingClientRect();
    const value = row.querySelector("strong")!.getBoundingClientRect();
    const bounds = row.getBoundingClientRect();
    return { left: track.left, width: track.width, valueRight: value.right, rowRight: bounds.right };
  }));
  for (const row of geometry) {
    expect(row.left).toBe(geometry[0].left);
    expect(row.width).toBe(40);
    expect(row.valueRight).toBe(geometry[0].valueRight);
    expect(row.valueRight).toBeLessThanOrEqual(row.rowRight);
  }
});

for (const style of ["donut", "progress_bar"] as const) {
  test(`initial loading follows the ${style} style`, async ({ page }) => {
    await page.addInitScript((chartStyle) => {
      let resolveSettings: (value: unknown) => void;
      let resolveQuota: (value: unknown) => void;
      const settings = new Promise((resolve) => { resolveSettings = resolve; });
      const quota = new Promise((resolve) => { resolveQuota = resolve; });
      (window as any).finishSettings = () => resolveSettings({ settings: { widgetChartStyle: chartStyle, widgetShowRemaining: false, widgetHarnesses: ["antigravity"] } });
      (window as any).finishQuota = () => resolveQuota({
        windows: [{ harness: "antigravity", label: "Weekly", usedPercent: 40, resetsAt: null }],
        authRequired: [], antigravityCliAvailable: true,
      });
      (window as any).__TAURI_INTERNALS__ = {
        metadata: { currentWindow: { label: "widget" } },
        transformCallback: () => 1,
        invoke: async (command: string) => {
          if (command === "get_settings") return settings;
          if (command === "get_quota_windows") return quota;
          if (command === "plugin:window|is_visible") return true;
          if (command === "plugin:event|listen") return 1;
          return null;
        },
      };
    }, style);
    await page.goto("/?view=widget");
    const loading = page.getByRole("status", { name: "Loading quota usage" });
    await expect(loading).toBeVisible();
    await expect(page.locator("section")).toHaveCount(0);
    await expect(loading.locator(".loading-track, .loading-ring")).toHaveCount(0);

    await page.evaluate(() => (window as any).finishSettings());
    await expect(loading.locator(style === "donut" ? ".loading-ring" : ".loading-track")).toBeVisible();
    await expect(page.locator("section")).toHaveCount(0);
    await page.evaluate(() => (window as any).finishQuota());
    await expect(loading).toHaveCount(0);
    await expect(page.getByRole("progressbar", { name: "Antigravity Weekly used" })).toBeVisible();
  });
}

for (const style of ["donut", "progress_bar"] as const) {
  for (const reducedMotion of [false, true]) {
    test(`${style} loading resolves with ${reducedMotion ? "reduced" : "full"} motion`, async ({ page }) => {
      await page.emulateMedia({ reducedMotion: reducedMotion ? "reduce" : "no-preference" });
      await page.addInitScript((chartStyle) => {
        const w = window as any;
        const callbacks: Record<number, (event: unknown) => void> = {};
        let nextCallback = 1;
        w.resolveQuota = () => {};
        w.__TAURI_INTERNALS__ = {
          metadata: { currentWindow: { label: "widget" } },
          transformCallback: (callback: (event: unknown) => void) => {
            const id = nextCallback++;
            callbacks[id] = callback;
            return id;
          },
          invoke: async (command: string, args: any) => {
            if (command === "get_settings") return { settings: { widgetChartStyle: chartStyle, widgetShowRemaining: false, widgetHarnesses: ["antigravity"] } };
            if (command === "get_quota_windows") return new Promise((resolve) => {
              w.resolveQuota = (usedPercent = 40) => resolve({ windows: [{ harness: "antigravity", label: "Weekly", usedPercent, resetsAt: null }], authRequired: [], antigravityCliAvailable: true });
              w.quotaRequestCount = (w.quotaRequestCount ?? 0) + 1;
            });
            if (command === "plugin:window|is_visible") return true;
            if (command === "plugin:event|listen") {
              if (args.event === "widget-shown") w.showWidget = () => callbacks[args.handler]({});
              return 1;
            }
            return null;
          },
        };
      }, style);
      await page.goto("/?view=widget");
      const animationSelector = style === "donut" ? ".loading-ring-fill" : ".loading-fill";
      const animated = page.locator(animationSelector);
      await expect(animated).toBeVisible();
      await expect(page.getByRole("status", { name: "Loading quota usage" })).toHaveCSS("flex-direction", style === "donut" ? "row" : "column");
      const sampleMotion = async () => animated.evaluate((element) => {
        const animations = element.getAnimations();
        if (!animations.length) return { count: 0, start: "", middle: "" };
        const animation = animations[0];
        animation.pause();
        animation.currentTime = 0;
        const property = element.classList.contains("loading-fill") ? "transform" : "stroke-dashoffset";
        const start = getComputedStyle(element).getPropertyValue(property);
        animation.currentTime = 600;
        return { count: animations.length, start, middle: getComputedStyle(element).getPropertyValue(property) };
      });
      const initial = await sampleMotion();
      expect(initial.count).toBe(1);
      expect(initial.middle).not.toBe(initial.start);
      await page.evaluate(() => (window as any).resolveQuota());
      const quota = page.getByRole("progressbar", { name: "Antigravity Weekly used" });
      await expect(quota).toHaveAttribute("aria-valuenow", "40");
      await expect(animated).toHaveCount(0);
      const fill = style === "donut"
        ? page.locator("section.antigravity circle.ring-fill")
        : page.locator("section.antigravity .track .fill");
      if (style === "donut") await expect(fill).toHaveAttribute("stroke-dasharray", "40 100");
      else await expect(fill).toHaveCSS("width", "16px");
      await page.evaluate(() => { void (window as any).showWidget(); });
      await expect.poll(() => page.evaluate(() => (window as any).quotaRequestCount)).toBe(2);
      await expect(animated).toHaveCount(0);
      await expect(quota).toHaveAttribute("aria-valuenow", "40");
      if (style === "donut") await expect(fill).toHaveAttribute("stroke-dasharray", "40 100");
      else await expect(fill).toHaveCSS("width", "16px");
      await page.evaluate(() => (window as any).resolveQuota(75));
      await expect(animated).toHaveCount(0);
      await expect(quota).toHaveAttribute("aria-valuenow", "75");
      if (style === "donut") await expect(fill).toHaveAttribute("stroke-dasharray", "75 100");
      else await expect(fill).toHaveCSS("width", "30px");
    });
  }
}
