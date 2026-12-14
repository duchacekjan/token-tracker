import { expect, test, type Page } from "@playwright/test";

type Win = { harness: string; label: string; usedPercent: number };
type Cfg = {
  style?: "ring" | "bar" | "percentage";
  orientation?: "top_to_bottom" | "bottom_to_top" | "upright";
  value?: "session" | "weekly";
  showRemaining?: boolean;
  harnesses?: string[];
  windows?: Win[];
  mode?: "expanded" | "collapsed" | "peek";
  deferDockDrag?: boolean;
  versionLabel?: string;
};

const DEFAULT_WINDOWS: Win[] = [
  { harness: "claude", label: "Session", usedPercent: 25 },
  { harness: "claude", label: "Weekly", usedPercent: 75 },
  { harness: "codex", label: "Session", usedPercent: 10 },
  { harness: "codex", label: "Weekly", usedPercent: 60 },
  { harness: "gemini", label: "Session", usedPercent: 20 },
  { harness: "antigravity", label: "Weekly", usedPercent: 40 },
];

async function openWidget(page: Page, cfg: Cfg = {}) {
  await page.addInitScript((cfg) => {
    const w = window as any;
    w.__calls = [];
    w.__cb = {};
    w.__listeners = {};
    w.__pendingDockDrags = [];
    let next = 1;
    w.__hover = (inside: boolean) => w.__cb[w.__listeners["widget-hover"]]({ payload: { inside } });
    w.__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: "widget" } },
      transformCallback: (cb: unknown) => { const id = next++; w.__cb[id] = cb; return id; },
      invoke: async (command: string, args: any) => {
        w.__calls.push({ cmd: command, args });
        if (command === "widget_dock_drag" && cfg.deferDockDrag) {
          return new Promise((resolve, reject) => w.__pendingDockDrags.push({ resolve, reject }));
        }
        if (command === "get_settings") return { settings: {
          widgetChartStyle: "progress_bar",
          widgetShowRemaining: cfg.showRemaining ?? false,
          widgetHarnesses: cfg.harnesses ?? ["claude", "codex", "gemini", "antigravity"],
          widgetCollapsedStyle: cfg.style ?? "ring",
          widgetCollapsedOrientation: cfg.orientation ?? "top_to_bottom",
          widgetCollapsedValue: cfg.value ?? "session",
          widgetFollowActiveScreen: true,
        } };
        if (command === "get_quota_windows") return { windows: cfg.windows.map((x: any) => ({ ...x, resetsAt: null })), authRequired: [], antigravityCliAvailable: true };
        if (command === "get_version_label") return cfg.versionLabel ?? null;
        if (command === "widget_mode") return cfg.mode ?? "expanded";
        if (command === "plugin:window|is_visible") return true;
        if (command === "plugin:event|listen") { w.__listeners[args.event] = args.handler; return args.handler; }
        return null;
      },
    };
  }, { ...cfg, windows: cfg.windows ?? DEFAULT_WINDOWS });
  await page.goto("/?view=widget");
}

const calls = (page: Page, cmd: string) =>
  page.evaluate((cmd) => (window as any).__calls.filter((c: any) => c.cmd === cmd).map((c: any) => c.args), cmd);
const layoutModes = async (page: Page) => (await calls(page, "widget_layout")).map((a: any) => a.mode);
const tab = (page: Page) => page.getByTestId("collapsed-tab");
const segText = (page: Page, harness: string) => page.locator(`[data-testid=collapsed-segment][data-harness=${harness}]`).textContent();

test("version shows the label reported by the desktop", async ({ page }) => {
  await openWidget(page, { versionLabel: "9.9.9-dev" });
  await expect(page.locator(".version")).toHaveText("v9.9.9-dev");
});

test("expanded: pill collapses into tab with one segment per enabled harness", async ({ page }) => {
  await openWidget(page, { harnesses: ["claude", "codex"] });
  const pill = page.getByRole("button", { name: "Collapse widget" });
  await expect(pill).toBeVisible();
  await pill.click();
  await expect(tab(page)).toBeVisible();
  await expect(pill).toHaveCount(0);
  await expect.poll(() => layoutModes(page)).toContain("collapsed");
  const segments = page.getByTestId("collapsed-segment");
  await expect(segments).toHaveCount(2);
  await expect(segments.nth(0)).toHaveAttribute("data-harness", "claude");
  await expect(segments.nth(1)).toHaveAttribute("data-harness", "codex");
});

const styles: [Cfg, string, string, number][] = [
  [{ style: "ring" }, "ring", "top_to_bottom", 30],
  [{ style: "bar" }, "bar", "top_to_bottom", 18],
  [{ style: "percentage", orientation: "top_to_bottom" }, "percentage", "top_to_bottom", 16],
  [{ style: "percentage", orientation: "bottom_to_top" }, "percentage", "bottom_to_top", 16],
  [{ style: "percentage", orientation: "upright" }, "percentage", "upright", 22],
];
for (const [cfg, style, orientation, width] of styles) {
  test(`style ${style}/${orientation} renders ${width}px tab`, async ({ page }) => {
    await openWidget(page, { ...cfg, mode: "collapsed" });
    await expect(tab(page)).toBeVisible();
    await expect(tab(page)).toHaveAttribute("data-style", style);
    await expect(tab(page)).toHaveAttribute("data-orientation", orientation);
    await expect(page.getByTestId("collapsed-segment")).toHaveCount(4);
    const box = await tab(page).boundingBox();
    expect(Math.abs(box!.width - width)).toBeLessThanOrEqual(1);
    const seg = (await page.getByTestId("collapsed-segment").first().locator(".visual").boundingBox())!;
    expect(seg.x).toBeGreaterThanOrEqual(box!.x - 0.5);
    expect(seg.x + seg.width).toBeLessThanOrEqual(box!.x + box!.width + 0.5);
    expect(Math.abs(seg.x + seg.width / 2 - (box!.x + box!.width / 2))).toBeLessThanOrEqual(1);
    const flipped = await tab(page).locator(".inner").evaluate((el) => getComputedStyle(el).transform);
    if (orientation === "bottom_to_top") expect(flipped).toBe("matrix(-1, 0, 0, -1, 0, 0)");
    else expect(flipped).toBe("none");
    if (style === "percentage") {
      const text = (await page.locator(".num").allTextContents()).join("");
      if (orientation === "upright") expect(text).not.toContain("%");
      else expect(text).toContain("%");
    }
  });
}

test("value: session vs weekly, single-window fallback", async ({ page }) => {
  await openWidget(page, { style: "percentage", mode: "collapsed", value: "session" });
  await expect(page.getByTestId("collapsed-segment")).toHaveCount(4);
  expect(await segText(page, "claude")).toContain("Claude 25% used");
  expect(await segText(page, "codex")).toContain("10% used");
  expect(await segText(page, "antigravity")).toContain("40% used");
});

test("value: weekly picks Weekly window, single-window harness falls back", async ({ page }) => {
  await openWidget(page, { style: "percentage", mode: "collapsed", value: "weekly" });
  await expect(page.getByTestId("collapsed-segment")).toHaveCount(4);
  expect(await segText(page, "claude")).toContain("75% used");
  expect(await segText(page, "codex")).toContain("60% used");
  expect(await segText(page, "gemini")).toContain("20% used");
  expect(await segText(page, "antigravity")).toContain("40% used");
});

test("value: multi-bucket same label picks highest", async ({ page }) => {
  await openWidget(page, {
    style: "percentage", mode: "collapsed", harnesses: ["gemini"],
    windows: [
      { harness: "gemini", label: "Session", usedPercent: 20 },
      { harness: "gemini", label: "Session", usedPercent: 80 },
      { harness: "gemini", label: "Session", usedPercent: 50 },
    ],
  });
  await expect(page.getByTestId("collapsed-segment")).toHaveCount(1);
  expect(await segText(page, "gemini")).toContain("80% used");
});

test("value: showRemaining inverts number", async ({ page }) => {
  await openWidget(page, { style: "percentage", mode: "collapsed", showRemaining: true, harnesses: ["claude"] });
  const seg = page.locator("[data-testid=collapsed-segment][data-harness=claude]");
  await expect(seg).toContainText("75% remaining");
  await expect(seg.locator(".num")).toHaveText("75%");
});

test("peek: hover shows peek after ~150ms, leave returns to collapsed after ~400ms", async ({ page }) => {
  await openWidget(page, { mode: "collapsed" });
  await expect(tab(page)).toBeVisible();
  await expect.poll(() => layoutModes(page)).toContain("collapsed");
  await page.evaluate(() => (window as any).__hover(true));
  await expect.poll(() => layoutModes(page), { timeout: 2000 }).toContain("peek");
  await expect(tab(page)).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Collapse widget" })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Expand widget" })).toBeVisible();
  const before = (await layoutModes(page)).length;
  await page.evaluate(() => (window as any).__hover(false));
  await expect.poll(async () => (await layoutModes(page)).slice(before), { timeout: 2000 }).toContain("collapsed");
  await expect(tab(page)).toBeVisible();
});

test("peek: leave before timer keeps peek only until 400ms; re-enter cancels collapse", async ({ page }) => {
  await openWidget(page, { mode: "collapsed" });
  await page.evaluate(() => (window as any).__hover(true));
  await expect.poll(() => layoutModes(page), { timeout: 2000 }).toContain("peek");
  await page.evaluate(() => (window as any).__hover(false));
  await page.evaluate(() => (window as any).__hover(true));
  await page.waitForTimeout(700);
  expect(await layoutModes(page)).not.toContain("expanded");
  expect((await layoutModes(page)).at(-1)).toBe("peek");
});

test("peek: layout width is 204 (card + 10px left strip)", async ({ page }) => {
  await openWidget(page, { mode: "peek" });
  await expect.poll(() => layoutModes(page)).toContain("peek");
  const peek = (await calls(page, "widget_layout")).find((a: any) => a.mode === "peek");
  expect(peek.width).toBe(204);
});

test("peek: pill is Expand, expands on click and via keyboard", async ({ page }) => {
  await openWidget(page, { mode: "peek" });
  const pill = page.getByRole("button", { name: "Expand widget" });
  await expect(pill).toBeVisible();
  await expect(pill).toHaveAttribute("title", "Expand");
  await pill.click();
  await expect.poll(() => layoutModes(page)).toContain("expanded");
  await expect(page.getByRole("button", { name: "Collapse widget" })).toBeVisible();
});

test("peek: pill reachable by Tab, Enter expands", async ({ page }) => {
  await openWidget(page, { mode: "peek" });
  const pill = page.getByRole("button", { name: "Expand widget" });
  await expect(pill).toBeVisible();
  await pill.focus();
  await expect(pill).toBeFocused();
  await page.keyboard.press("Enter");
  await expect.poll(() => layoutModes(page)).toContain("expanded");
});

test("peek: clicking body does not expand", async ({ page }) => {
  await openWidget(page, { mode: "peek" });
  const body = page.locator(".widget.peek");
  await expect(body).toBeVisible();
  const box = (await body.boundingBox())!;
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  await page.waitForTimeout(300);
  expect(await layoutModes(page)).not.toContain("expanded");
  expect(await calls(page, "widget_dock_drag")).toHaveLength(0);
  await expect(body).toBeVisible();
});

test("peek: dragging body does not move widget", async ({ page }) => {
  await openWidget(page, { mode: "peek" });
  const body = page.locator(".widget.peek");
  await expect(body).toBeVisible();
  const box = (await body.boundingBox())!;
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  for (let i = 1; i <= 8; i++) await page.mouse.move(x, y + i * 5);
  await page.mouse.up();
  expect(await calls(page, "widget_dock_drag")).toHaveLength(0);
  expect(await calls(page, "widget_dock_end")).toHaveLength(0);
  expect(await layoutModes(page)).not.toContain("expanded");
  await expect(body).toBeVisible();
});

test("peek: dragging handle sends dock deltas, ends drag, stays peek", async ({ page }) => {
  await openWidget(page, { mode: "peek" });
  const body = page.locator(".widget.peek");
  await expect(body).toBeVisible();
  const handle = page.getByRole("button", { name: "Drag widget" });
  await expect(handle).toBeVisible();
  const box = (await handle.boundingBox())!;
  const bodyBox = (await body.boundingBox())!;
  expect(box.width).toBe(72);
  expect(box.height).toBe(14);
  expect(box.y - bodyBox.y).toBe(2);
  const dots = handle.locator("span");
  await expect(dots).toHaveCount(14);
  const dotRows = await dots.evaluateAll((elements) =>
    elements.reduce<Record<string, number>>((rows, element) => {
      const top = element.getBoundingClientRect().top.toString();
      rows[top] = (rows[top] ?? 0) + 1;
      return rows;
    }, {}),
  );
  expect(Object.values(dotRows)).toEqual([7, 7]);
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  for (let i = 1; i <= 8; i++) await page.mouse.move(x, y + i * 5);
  await page.mouse.up();
  await expect.poll(async () => (await calls(page, "widget_dock_end")).length).toBe(1);
  const sum = (await calls(page, "widget_dock_drag")).reduce((s: number, a: any) => s + a.deltaY, 0);
  expect(Math.abs(sum - 40)).toBeLessThanOrEqual(2);
  await page.waitForTimeout(300);
  expect(await layoutModes(page)).not.toContain("expanded");
  expect(await layoutModes(page)).not.toContain("collapsed");
  await expect(body).toBeVisible();
});

test("peek: dock release waits for movement, including a failed movement", async ({ page }) => {
  await openWidget(page, { mode: "peek", deferDockDrag: true });
  const handle = page.getByRole("button", { name: "Drag widget" });
  await expect(handle).toBeVisible();
  const box = (await handle.boundingBox())!;
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x, y + 10);
  await expect.poll(async () => (await calls(page, "widget_dock_drag")).length).toBe(1);
  await page.mouse.move(x, y + 25);
  await page.mouse.up();
  await page.waitForTimeout(100);
  expect(await calls(page, "widget_dock_drag")).toHaveLength(1);
  expect(await calls(page, "widget_dock_end")).toHaveLength(0);

  await page.evaluate(() => (window as any).__pendingDockDrags.shift().resolve());
  await expect.poll(async () => (await calls(page, "widget_dock_drag")).length).toBe(2);
  expect(await calls(page, "widget_dock_end")).toHaveLength(0);
  await page.evaluate(() => (window as any).__pendingDockDrags.shift().reject(new Error("drag failed")));
  await expect.poll(async () => (await calls(page, "widget_dock_end")).length).toBe(1);
  const sum = (await calls(page, "widget_dock_drag")).reduce((total: number, args: any) => total + args.deltaY, 0);
  expect(Math.abs(sum - 25)).toBeLessThanOrEqual(2);
});

test("click tab expands", async ({ page }) => {
  await openWidget(page, { mode: "collapsed" });
  await tab(page).click();
  await expect.poll(() => layoutModes(page)).toContain("expanded");
  await expect(page.getByRole("button", { name: "Collapse widget" })).toBeVisible();
  await expect(tab(page)).toHaveCount(0);
});

test("drag tab sends dock deltas, ends drag, does not expand", async ({ page }) => {
  await openWidget(page, { mode: "collapsed" });
  await expect(tab(page)).toBeVisible();
  const box = (await tab(page).boundingBox())!;
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  for (let i = 1; i <= 8; i++) await page.mouse.move(x, y + i * 5);
  await page.mouse.up();
  await expect.poll(async () => (await calls(page, "widget_dock_end")).length).toBe(1);
  const sum = (await calls(page, "widget_dock_drag")).reduce((s: number, a: any) => s + a.deltaY, 0);
  expect(Math.abs(sum - 40)).toBeLessThanOrEqual(2);
  await page.waitForTimeout(300);
  expect(await layoutModes(page)).not.toContain("expanded");
  await expect(tab(page)).toBeVisible();
});

test("settings: orientation only for percentage, follow screen switch present", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { name: "Widget" })).toBeVisible();
  const orientation = page.getByRole("radiogroup", { name: "Orientation" });
  await expect(page.getByRole("switch", { name: "Follow active screen" })).toBeVisible();
  await expect(orientation).toHaveCount(0);
  await page.getByRole("radiogroup", { name: "Collapsed style" }).locator("label", { hasText: "Bar" }).click();
  await expect(orientation).toHaveCount(0);
  await page.getByRole("radiogroup", { name: "Collapsed style" }).locator("label", { hasText: "Percentage" }).click();
  await expect(orientation).toBeVisible();
  await page.getByRole("radiogroup", { name: "Collapsed style" }).locator("label", { hasText: "Ring" }).click();
  await expect(orientation).toHaveCount(0);
});

for (const style of ["ring", "bar", "percentage"] as const) {
  test(`collapsed ${style}: tab box contains every segment vertically`, async ({ page }) => {
    await openWidget(page, { style, harnesses: ["claude", "codex"], mode: "collapsed" });
    await expect(tab(page)).toBeVisible();
    const boxes = await page.evaluate(() => {
      const r = (el: Element) => { const b = el.getBoundingClientRect(); return { top: b.top, bottom: b.bottom, height: b.height }; };
      const t = document.querySelector("[data-testid=collapsed-tab]")!;
      return { tab: r(t), segs: [...document.querySelectorAll("[data-testid=collapsed-segment]")].map(r) };
    });
    expect(boxes.segs).toHaveLength(2);
    const sum = boxes.segs.reduce((a, s) => a + s.height, 0);
    expect(boxes.tab.height).toBeGreaterThanOrEqual(sum);
    for (const s of boxes.segs) {
      expect(s.top).toBeGreaterThanOrEqual(boxes.tab.top);
      expect(s.bottom).toBeLessThanOrEqual(boxes.tab.bottom);
    }
  });
}

test("dashboard shortcut uses the tray icon in expanded and hover views", async ({ page }) => {
  await openWidget(page, { mode: "expanded" });
  const button = page.getByRole("button", { name: "Open dashboard" });
  await expect(button.locator("img")).toHaveAttribute("src", /tray-template/);
  await button.click();
  await expect.poll(async () => (await calls(page, "open_dashboard")).length).toBe(1);
  await page.getByRole("button", { name: "Collapse widget" }).click();
  await page.evaluate(() => (window as any).__hover(true));
  await expect(button).toBeVisible();
  await button.click();
  await expect.poll(async () => (await calls(page, "open_dashboard")).length).toBe(2);
});
