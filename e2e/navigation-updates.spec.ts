import { test, expect, type Page } from "@playwright/test";

test("sidebar switches between dashboard, data and settings", async ({ page }) => {
  await page.clock.install({ time: new Date(2026, 11, 4, 12) });
  await page.goto("/");
  const dashboard = page.getByRole("button", { name: "Dashboard" });
  const data = page.getByRole("button", { name: "Data", exact: true });
  const settings = page.getByRole("button", { name: "Settings" });
  await expect(dashboard).toHaveAttribute("aria-current", "page");
  await expect(page.getByRole("button", { name: "Date range" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Monthly harness summary" })).toBeVisible();
  await expect(page.getByTestId("source-filter")).toHaveCount(0);
  await expect(page.getByTestId("session-row")).toHaveCount(0);
  await page.getByRole("button", { name: "Date range" }).click();
  await page.getByRole("dialog", { name: "Choose date range" }).getByRole("button", { name: "Yesterday", exact: true }).click();
  await data.click();
  await expect(data).toHaveAttribute("aria-current", "page");
  await expect(page.getByTestId("source-filter")).toBeVisible();
  await expect(page.getByTestId("search-filter")).toBeVisible();
  await expect(page.getByTestId("session-row")).toHaveCount(6);
  await expect(page.getByRole("button", { name: "Date range" })).toContainText("This month");
  await settings.click();
  await expect(settings).toHaveAttribute("aria-current", "page");
  await expect(page.getByRole("heading", { name: "Widget" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Back" })).toHaveCount(0);
  await dashboard.click();
  await expect(dashboard).toHaveAttribute("aria-current", "page");
  await expect(page.getByRole("button", { name: "Date range" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Date range" })).toContainText("Yesterday");
});

test("monthly overview stays unchanged when the dashboard date range changes", async ({ page }) => {
  await page.clock.install({ time: new Date(2027, 0, 4, 12) });
  await page.goto("/");
  const table = page.getByRole("heading", { name: "Monthly harness summary" }).locator("..").getByRole("table");
  const rows = table.locator("tbody tr");
  await expect(rows).toHaveCount(6);
  const initial = await rows.allTextContents();
  expect(initial.join(" ")).toMatch(/2027-01.*2026-12.*2026-11.*2026-10.*2026-09.*2026-08/);
  const month = rows.first().getByRole("button", { name: "2027-01" });
  await expect(month).toHaveAttribute("aria-expanded", "false");
  await month.click();
  await expect(month).toHaveAttribute("aria-expanded", "true");
  await expect(table.locator("tr.harness-row")).toHaveCount(2);
  await month.click();
  await expect(table.locator("tr.harness-row")).toHaveCount(0);
  await page.getByRole("button", { name: "Date range" }).click();
  await page.getByRole("dialog", { name: "Choose date range" }).getByRole("button", { name: "Last month", exact: true }).click();
  await expect.poll(() => rows.allTextContents()).toEqual(initial);
});

test("monthly overview shows six empty months without sessions", async ({ page }) => {
  await page.clock.install({ time: new Date(2027, 0, 4, 12) });
  await mockUpdater(page);
  await page.goto("/");
  const rows = page.getByRole("heading", { name: "Monthly harness summary" }).locator("..").locator("tbody tr");
  await expect(rows).toHaveCount(6);
  expect(await rows.allTextContents()).toEqual([
    "2027-01———", "2026-12———", "2026-11———", "2026-10———", "2026-09———", "2026-08———",
  ]);
});

test("monthly overview formats token units and treats unpriced costs as zero", async ({ page }) => {
  await page.clock.install({ time: new Date(2027, 0, 4, 12) });
  await page.goto("/");
  const sessions = await page.evaluate(async () => {
    const sample = (await (await import("../src/lib/mock")).mockApi.listSessions())[0];
    return [999, 1000, 1_000_000, 1_000_000_000, 709_000_000].map((tokens, index) => ({
      ...sample,
      id: `units-${index}`,
      startedAt: new Date(2027, -index, 2, 12).toISOString(),
      usage: { input: tokens, output: 0, cacheCreation: 0, cacheRead: 0, reasoning: 0 },
      costUsd: null,
    }));
  });
  await page.addInitScript((data) => {
    (window as any).__TAURI_INTERNALS__ = {
      transformCallback: () => 1,
      invoke: async (command: string) => command === "list_sessions" ? data : command === "plugin:event|listen" ? 1 : null,
    };
  }, sessions);
  await page.reload();
  const rows = page.getByRole("heading", { name: "Monthly harness summary" }).locator("..").locator("tbody tr");
  await expect(rows).toHaveCount(6);
  for (const [index, unit] of ["999 Tok", "1 KTok", "1 MTok", "1 BTok", "709 MTok"].entries()) {
    const row = rows.nth(index);
    await expect(row.locator("td").nth(2)).toHaveText(unit);
    await expect(row).toContainText("$0.00");
    const toggle = row.getByRole("button");
    await toggle.click();
    await expect(rows.nth(index + 1).locator("td").nth(2)).toHaveText(unit);
    await toggle.click();
  }
});

async function cumulativeOption(page: Page) {
  await expect(page.getByRole("heading", { name: /over time/i })).toBeVisible();
  const chart = page.locator(".chart").first();
  await expect(chart.locator("canvas")).toBeVisible();
  return chart.evaluate(async (element) => {
    const { echarts } = await import("../src/lib/charts/echarts");
    const value = echarts.getInstanceByDom(element as HTMLDivElement)!.getOption() as any;
    return {
      series: value.series.map((series: any) => ({ name: series.name, type: series.type, lineStyle: series.lineStyle.type, data: series.data })),
      dates: value.xAxis[0].data as string[],
    };
  });
}

test("dashboard shows cumulative tokens and cost with dashed forecasts", async ({ page }) => {
  await page.clock.install({ time: new Date(2026, 11, 4, 12) });
  await page.goto("/");
  await page.getByRole("button", { name: "Date range" }).click();
  await page.getByRole("dialog", { name: "Choose date range" }).getByRole("button", { name: "This month", exact: true }).click();
  await expect(page.getByRole("button", { name: "Date range" })).toContainText("This month");
  await expect.poll(async () => (await cumulativeOption(page)).dates.at(-1)).toBe("2026-12-31");
  const option = await cumulativeOption(page);
  expect(option.series.map((series: any) => [series.name, series.type, series.lineStyle])).toEqual([
    ["Tokens", "line", "solid"], ["Tokens", "line", "dashed"],
    ["Cost (USD)", "line", "solid"], ["Cost (USD)", "line", "dashed"],
  ]);
  expect(option.series[1].data.at(-1)).toBeGreaterThan(0);
  expect(option.series[3].data.at(-1)).toBeGreaterThan(0);
});

test("dashboard defaults to this billing cycle with a Day axis and no bucket selector", async ({ page }) => {
  await page.clock.install({ time: new Date(2026, 11, 4, 12) });
  await page.goto("/");
  await expect(page.getByRole("button", { name: "Date range" })).toContainText("This billing cycle");
  await expect(page.getByLabel("Bucket")).toHaveCount(0);
  const option = await cumulativeOption(page);
  expect(option.dates[0]).toBe("Day 1");
  expect(option.dates.every((label) => /^Day \d+$/.test(label))).toBe(true);
});

test("settings billing cycle start persists and clears", async ({ page }) => {
  await page.clock.install({ time: new Date(2026, 11, 4, 12) });
  await mockUpdater(page);
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { name: "Claude", exact: true })).toBeVisible();
  const panel = page.locator("#settings-claude + div.section.harness-panel");
  const cycleHeading = panel.getByRole("heading", { name: "Billing cycle", exact: true });
  const directoriesHeading = panel.getByRole("heading", { name: "Directories", exact: true });
  await expect(cycleHeading).toBeVisible();
  await expect(directoriesHeading).toBeVisible();
  expect((await cycleHeading.boundingBox())!.y).toBeLessThan((await directoriesHeading.boundingBox())!.y);
  const input = page.getByLabel("Claude billing cycle start", { exact: true });
  const clear = input.locator("..").getByRole("button", { name: "Clear" });
  await expect(input).toHaveText("Not set");
  await expect(input).toHaveAttribute("aria-expanded", "false");
  await expect(clear).toBeDisabled();
  await input.click();
  await expect(input).toHaveAttribute("aria-expanded", "true");
  const popover = page.getByRole("dialog", { name: "Choose Claude billing cycle start" });
  await popover.getByRole("button", { name: /December 15, 2026/ }).click();
  await expect(popover).toHaveCount(0);
  await expect(input).toBeFocused();
  await expect.poll(() => page.evaluate(() => (window as any).__settings.billingCycleStarts)).toEqual({ claude: "2026-12-15" });
  await expect(input).toContainText("15");
  await expect(clear).toBeEnabled();
  await clear.click();
  await expect(input).toHaveText("Not set");
  await expect.poll(() => page.evaluate(() => (window as any).__settings.billingCycleStarts)).toEqual({});
});

test("pie chart displays shares and token-slice costs", async ({ page }) => {
  await page.clock.install({ time: new Date(2026, 11, 4, 12) });
  await page.goto("/");
  const card = page.getByRole("heading", { name: "Tokens by harness" }).locator("..");
  const chart = card.locator(".chart");
  await expect(chart.locator("canvas")).toBeVisible();
  const summary = page.getByRole("heading", { name: "Monthly harness summary" }).locator("..");
  const cardHeight = (await card.boundingBox())!.height;
  await summary.getByRole("button", { name: "2026-12" }).click();
  expect((await card.boundingBox())!.height).toBeCloseTo(cardHeight, 0);
  const details = await chart.evaluate(async (element) => {
    const { echarts } = await import("../src/lib/charts/echarts");
    const option = echarts.getInstanceByDom(element as HTMLDivElement)!.getOption() as any;
    const slice = option.series[0].data[0];
    return {
      legend: option.legend[0].formatter(slice.name),
      tooltip: option.tooltip[0].formatter({ ...slice, marker: "" }),
    };
  });
  expect(details.legend).toMatch(/\d+\.\d%/);
  expect(details.tooltip).toMatch(/Cost: \$[\d,.]+/);
});

async function mockUpdater(page: Page) {
  await page.addInitScript(() => {
    const w = window as any;
    w.__calls = [];
    w.__downloadShouldFail = false;
    w.__callbacks = {};
    w.__settings = {
      extraClaudeDirs: [], extraCodexDirs: [], extraGeminiDirs: [], extraAntigravityDirs: [],
      widgetChartStyle: "progress_bar", widgetShowRemaining: false,
      widgetHarnesses: ["claude", "codex", "gemini", "antigravity"],
      widgetThresholds: { warning: 75, critical: 90, blocked: 100 }, backgroundMode: false,
      updateCheckInterval: "hourly",
    };
    const settingsView = () => ({ settings: w.__settings, claudeDirs: [], codexDirs: [], geminiDirs: [], antigravityDirs: [], pricing: { source: "bundled", updatedAt: null, modelCount: 0, error: null } });
    let nextCallback = 1;
    w.isTauri = true;
    w.__TAURI_INTERNALS__ = {
      transformCallback: (callback: unknown) => {
        const id = nextCallback++;
        w.__callbacks[id] = callback;
        return id;
      },
      invoke: async (command: string, args: any) => {
        w.__calls.push(command);
        if (command === "plugin:updater|check") {
          if (w.__delayCheck) await new Promise(resolve => { w.__finishCheck = resolve; });
          if (w.__checkShouldFail) throw "Check error";
          if (w.__checkError) throw w.__checkError;
          return w.__noUpdate ? null : { rid: 42, version: "0.7.0", currentVersion: "0.6.0" };
        }
        if (command === "plugin:updater|download") {
          w.__sendDownloadEvent = (event: unknown) => args.onEvent.onmessage(event);
          return await new Promise((resolve, reject) => {
            w.__finishDownload = () => w.__downloadShouldFail ? reject("Network error") : resolve(99);
          });
        }
        if (command === "plugin:updater|install" && w.__installShouldFail) throw "Install error";
        if (command === "relaunch_after_update" && w.__restartShouldFail) throw "Restart error";
        if (command === "list_sessions") return [];
        if (command === "get_db_warning") return null;
        if (command === "take_navigation_request") {
          const requested = w.__navigationRequested ?? null;
          w.__navigationRequested = null;
          return requested;
        }
        if (command === "get_settings") return settingsView();
        if (command === "save_settings") {
          w.__settings = args.settings;
          w.__settingsChanged?.({ payload: w.__settings });
          return settingsView();
        }
        if (command === "plugin:event|listen") {
          if (args.event === "navigation-requested") {
            w.__openSettings = () => {
              w.__navigationRequested = "settings";
              w.__callbacks[args.handler]({});
            };
            w.__openDashboard = () => {
              w.__navigationRequested = "dashboard";
              w.__callbacks[args.handler]({});
            };
          }
          if (args.event === "settings-changed") w.__settingsChanged = w.__callbacks[args.handler];
          if (args.event === "periodic-update-available") w.__periodicUpdate = () => w.__callbacks[args.handler]({});
          return 1;
        }
        return null;
      },
    };
  });
}

test("automatic update checks stay silent when up to date", async ({ page }) => {
  await mockUpdater(page);
  await page.addInitScript(() => { (window as any).__noUpdate = true; });
  await page.goto("/");
  await expect.poll(() => page.evaluate(() => (window as any).__calls)).toContain("plugin:updater|check");
  await expect(page.locator("dialog[open], .update-toast")).toHaveCount(0);
  await expect(page.getByRole("button", { name: /Download update/ })).toHaveCount(0);
});

test("automatic update check failures stay silent", async ({ page }) => {
  await mockUpdater(page);
  await page.addInitScript(() => { (window as any).__checkShouldFail = true; });
  await page.goto("/");
  await expect.poll(() => page.evaluate(() => (window as any).__calls)).toContain("plugin:updater|check");
  await expect(page.locator("dialog[open], .update-toast")).toHaveCount(0);
});

for (const missingPlatformError of [
  "the platform `darwin-aarch64` was not found in the response `platforms` object",
  'None of the fallback platforms `["darwin-aarch64", "darwin-x86_64"]` were found in the response `platforms` object',
]) {
  test(`missing update platform reports no update: ${missingPlatformError}`, async ({ page }) => {
    await mockUpdater(page);
    await page.goto("/");
    await expect(page.getByRole("button", { name: "Download update 0.7.0" })).toBeVisible();
    await page.evaluate((error) => { (window as any).__checkError = error; }, missingPlatformError);
    await page.getByRole("button", { name: "Settings" }).click();
    await page.getByRole("button", { name: "Check for updates" }).click();
    await expect(page.getByText("Token Tracker is up to date.")).toBeVisible();
    await expect(page.getByRole("button", { name: /Download update/ })).toHaveCount(0);
  });
}

test("manual update check still reports other failures", async ({ page }) => {
  await mockUpdater(page);
  await page.goto("/");
  await expect(page.getByRole("button", { name: "Download update 0.7.0" })).toBeVisible();
  await page.evaluate(() => { (window as any).__checkError = "Network error"; });
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("button", { name: "Check for updates" }).click();
  await expect(page.getByText("Could not check for updates: Network error")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Update check failed" })).toBeVisible();
});

test("native Settings action opens the Settings page", async ({ page }) => {
  await mockUpdater(page);
  await page.goto("/");
  await expect(page.getByRole("button", { name: "Dashboard" })).toHaveAttribute("aria-current", "page");
  await expect.poll(() => page.evaluate(() => typeof (window as any).__openSettings)).toBe("function");
  await page.evaluate(() => (window as any).__openSettings());
  await expect(page.getByRole("button", { name: "Settings" })).toHaveAttribute("aria-current", "page");
  await expect(page.getByRole("heading", { name: "General" })).toBeVisible();
});

test("tray Open Dashboard returns from Settings to the dashboard", async ({ page }) => {
  await mockUpdater(page);
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { name: "Widget" })).toBeVisible();
  await expect.poll(() => page.evaluate(() => typeof (window as any).__openDashboard)).toBe("function");
  await page.evaluate(() => (window as any).__openDashboard());
  await expect(page.getByRole("button", { name: "Dashboard" })).toHaveAttribute("aria-current", "page");
  await expect(page.getByRole("button", { name: "Date range" })).toBeVisible();
});

test("update interval is saved and native update notifications refresh availability", async ({ page }) => {
  await mockUpdater(page);
  await page.goto("/");
  await expect(page.getByRole("button", { name: "Download update 0.7.0" })).toBeVisible();
  const checkCount = () => page.evaluate(() => ((window as any).__calls as string[]).filter(c => c === "plugin:updater|check").length);
  expect(await checkCount()).toBe(1);

  await page.getByRole("button", { name: "Settings" }).click();
  const interval = page.getByLabel("Check for updates");
  await interval.selectOption("every_six_hours");
  await expect(interval).toBeEnabled();
  expect(await page.evaluate(() => (window as any).__settings.updateCheckInterval)).toBe("every_six_hours");

  await interval.selectOption("daily");
  await expect(interval).toBeEnabled();
  expect(await page.evaluate(() => (window as any).__settings.updateCheckInterval)).toBe("daily");

  await page.evaluate(() => (window as any).__periodicUpdate());
  await expect.poll(checkCount).toBe(2);

  await interval.selectOption("off");
  await expect(interval).toBeEnabled();
  expect(await page.evaluate(() => (window as any).__settings.updateCheckInterval)).toBe("off");
});

test("download progress disables the update button and deferring restart keeps the download", async ({ page }) => {
  await mockUpdater(page);
  await page.goto("/");
  const download = page.getByRole("button", { name: "Download update 0.7.0" });
  await expect(download).toBeVisible();
  await expect(download).not.toHaveClass(/update-ready/);
  const initialStyle = await download.evaluate(element => {
    const style = getComputedStyle(element);
    return { background: style.backgroundColor, borderWidth: style.borderWidth };
  });
  await expect(page.locator(".sidebar-bottom button").first()).toHaveAttribute("aria-label", "Download update 0.7.0");
  await download.click();

  const downloading = page.getByRole("button", { name: "Downloading update 0.7.0" });
  await expect(downloading).toBeDisabled();
  const progress = page.getByRole("progressbar", { name: "Update download progress" });
  await expect(progress).toBeVisible();
  await expect(downloading.getByRole("progressbar")).toHaveCount(0);
  await expect(progress).not.toHaveAttribute("aria-valuenow");
  await page.evaluate(() => {
    const w = window as any;
    w.__sendDownloadEvent({ event: "Started", data: { contentLength: 100 } });
    w.__sendDownloadEvent({ event: "Progress", data: { chunkLength: 40 } });
  });
  await expect(progress).toHaveAttribute("aria-valuenow", "40");
  await expect(page.getByText("Downloading update…", { exact: true })).toHaveCount(0);
  expect(await page.evaluate(() => (window as any).__calls)).not.toContain("plugin:updater|install");

  await page.evaluate(() => (window as any).__finishDownload());
  const prompt = page.getByRole("dialog", { name: "Update ready" });
  await expect(prompt).toBeVisible();
  await expect(prompt.getByText(/0\.7\.0/)).toBeVisible();
  await expect(prompt.getByRole("button", { name: "Later" })).toBeVisible();
  await expect(prompt.getByRole("button", { name: "Restart and install" })).toBeVisible();
  await expect(prompt.getByRole("button", { name: "Later" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(prompt).not.toBeVisible();
  expect(await page.evaluate(() => (window as any).__calls)).not.toContain("plugin:updater|install");
  const restart = page.getByRole("button", { name: "Restart and install update 0.7.0" });
  await expect(restart).toBeEnabled();
  await expect(restart).toHaveClass(/update-ready/);
  await page.mouse.move(400, 50);
  const readyStyle = await restart.evaluate(element => {
    const style = getComputedStyle(element);
    return { background: style.backgroundColor, border: style.borderColor, borderStyle: style.borderStyle, borderWidth: style.borderWidth, color: style.color };
  });
  expect(readyStyle.background).toBe(initialStyle.background);
  expect(readyStyle.borderWidth).not.toBe(initialStyle.borderWidth);
  expect(readyStyle.border).toBe(readyStyle.color);
  expect(readyStyle.borderStyle).toBe("solid");
  expect(readyStyle.borderWidth).toBe("1px");
  const buttonBox = await restart.boundingBox();
  const iconBox = await restart.locator("svg").boundingBox();
  expect(buttonBox).not.toBeNull();
  expect(iconBox).not.toBeNull();
  expect(Math.abs((iconBox!.x + iconBox!.width / 2) - (buttonBox!.x + buttonBox!.width / 2))).toBeLessThan(0.5);
  expect(Math.abs((iconBox!.y + iconBox!.height / 2) - (buttonBox!.y + buttonBox!.height / 2))).toBeLessThan(0.5);
  await restart.click();
  await expect(prompt).toBeVisible();
  await prompt.getByRole("button", { name: "Later" }).click();
  await expect(prompt).not.toBeVisible();
  await restart.click();
  await expect(prompt).toBeVisible();
  await prompt.getByRole("button", { name: "Restart and install" }).click();
  await expect.poll(() => page.evaluate(() => (window as any).__calls)).toContain("plugin:updater|install");
  await expect.poll(() => page.evaluate(() => (window as any).__calls)).toContain("relaunch_after_update");
  expect((await page.evaluate(() => (window as any).__calls as string[])).filter(c => c === "plugin:updater|download")).toHaveLength(1);
});

test("download errors are visible and allow retry", async ({ page }) => {
  await mockUpdater(page);
  await page.goto("/");
  await page.getByRole("button", { name: "Download update 0.7.0" }).click();
  await page.evaluate(() => {
    const w = window as any;
    w.__downloadShouldFail = true;
    w.__finishDownload();
  });
  await expect(page.getByText(/Could not download update:.*Network error/)).toBeVisible();
  await expect(page.getByRole("button", { name: "Download update 0.7.0" })).toBeEnabled();
  expect(await page.evaluate(() => (window as any).__calls)).not.toContain("plugin:updater|install");
});


test("installation failure is visible and the downloaded update remains retryable", async ({ page }) => {
  await mockUpdater(page);
  await page.goto("/");
  await page.getByRole("button", { name: "Download update 0.7.0" }).click();
  await page.evaluate(() => { (window as any).__installShouldFail = true; });
  await page.evaluate(() => (window as any).__finishDownload());
  await page.getByRole("dialog", { name: "Update ready" }).getByRole("button", { name: "Restart and install" }).click();
  await expect(page.getByText(/Could not install.*Install error/)).toBeVisible();
  await expect(page.getByRole("button", { name: "Restart and install update 0.7.0" })).toBeEnabled();
  expect(await page.evaluate(() => (window as any).__calls)).not.toContain("relaunch_after_update");
});

test("restart failure retries relaunch without reinstalling or redownloading", async ({ page }) => {
  await mockUpdater(page);
  await page.goto("/");
  await page.getByRole("button", { name: "Download update 0.7.0" }).click();
  await page.evaluate(() => { (window as any).__restartShouldFail = true; });
  await page.evaluate(() => (window as any).__finishDownload());
  await page.getByRole("dialog", { name: "Update ready" }).getByRole("button", { name: "Restart and install" }).click();
  await expect(page.getByText(/Could not restart after the update:.*Restart error/)).toBeVisible();
  const restart = page.getByRole("button", { name: "Restart application" });
  await expect(restart).toBeEnabled();
  await page.evaluate(() => { (window as any).__restartShouldFail = false; });
  await restart.click();
  await expect.poll(() => page.evaluate(() => ((window as any).__calls as string[]).filter(c => c === "relaunch_after_update").length)).toBe(2);
  const calls = await page.evaluate(() => (window as any).__calls as string[]);
  expect(calls.filter(c => c === "plugin:updater|download")).toHaveLength(1);
  expect(calls.filter(c => c === "plugin:updater|install")).toHaveLength(1);
});

test("Settings selects, text fields and date controls share one height", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const settings = page.locator(".settings-content");
  await expect(settings.getByLabel("LAN address")).toBeVisible();
  for (const selector of ["select", 'input[type="text"]', ".date-field"]) {
    const fields = settings.locator(selector);
    await expect(fields.first()).toBeVisible();
    for (const field of await fields.all()) await expect(field).toHaveCSS("height", "32px");
  }
  await expect(settings.getByRole("switch", { name: "Enable sharing" })).toHaveCSS("height", "20px");
});

test("activity plugins can be managed while sharing is disabled", async ({ page }) => {
  await mockUpdater(page);
  await page.goto("/");
  await page.evaluate(() => {
    const w = window as any;
    const bridge = w.__TAURI_INTERNALS__;
    const original = bridge.invoke;
    const states: Record<string, string> = { codex: "missing", claude: "outdated" };
    w.__hookCalls = [];
    let failed = false;
    bridge.invoke = async (command: string, args: any) => {
      if (command === "remote_display") return { enabled: false, trusted: [], https: false, devices: {}, interfaces: [] };
      if (command !== "activity_hooks") return original(command, args);
      w.__hookCalls.push({ ...args });
      if (args.source === "codex" && args.action === "install" && !failed) {
        failed = true;
        throw new Error("Install failed");
      }
      if (args.action === "install") states[args.source] = "installed";
      if (args.action === "uninstall") states[args.source] = "missing";
      return { status: states[args.source] };
    };
  });
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByRole("switch", { name: "Enable sharing" })).not.toBeChecked();
  const codex = page.locator(".preference").filter({ hasText: "Codex ·" });
  const claude = page.locator(".preference").filter({ hasText: "Claude Code ·" });
  await expect(page.getByText("Reinstall replaces older Token Tracker hooks with the plugin.")).toBeVisible();
  await expect(page.getByText("Check plugin installation and helper")).toBeVisible();
  await expect(codex).toContainText("Not installed");
  await expect(claude).toContainText("Reinstall needed");
  const sidebarDot = page.locator("button.nav-button .attention-dot");
  const navDot = page.getByRole("link", { name: /Active session tracking/ }).locator(".attention-dot");
  await expect(sidebarDot).toBeVisible();
  await expect(navDot).toBeVisible();
  await expect(page.getByRole("button", { name: "Settings, activity hooks need reinstalling" })).toBeVisible();
  await expect(sidebarDot).toHaveCSS("background-color", await page.evaluate(() => { const p = document.createElement("span"); p.style.color = "var(--info)"; document.body.append(p); const c = getComputedStyle(p).color; p.remove(); return c; }));
  await page.getByRole("link", { name: "Active session tracking" }).click();
  await expect(page).toHaveURL(/#settings-activity$/);
  await expect(page.locator("#settings-activity")).toBeInViewport();
  const codexGuide = page.locator("details.trust-guide").filter({ has: page.getByLabel("Set hooks as trusted for Codex") });
  const claudeGuide = page.locator("details.trust-guide").filter({ has: page.getByLabel("Set hooks as trusted for Claude Code") });
  await expect(codexGuide).not.toHaveAttribute("open", "");
  await expect(claudeGuide).not.toHaveAttribute("open", "");
  await page.evaluate(() => { (window as any).__hookCalls = []; });
  await codexGuide.locator("summary").click();
  await expect(codexGuide).toHaveAttribute("open", "");
  await expect(claudeGuide).not.toHaveAttribute("open", "");
  await expect(codexGuide).toContainText("Desktop");
  await expect(codexGuide).toContainText("Token Tracker plugin entries");
  await expect(codexGuide).toContainText("For older direct hooks, open From Config → User config");
  await expect(codexGuide).toContainText("CLI");
  await expect(codexGuide).toContainText("/hooks");
  await expect(codexGuide).toContainText("token-tracker-hook");
  await expect(codexGuide).toContainText("argument codex");
  await expect(codexGuide).toContainText("path may be quoted");
  await claudeGuide.locator("summary").click();
  await expect(claudeGuide).toHaveAttribute("open", "");
  await expect(claudeGuide).toContainText("Desktop");
  await expect(claudeGuide).toContainText("workspace trust");
  await expect(claudeGuide).toContainText("CLI");
  await expect(claudeGuide).toContainText("/hooks");
  await expect(claudeGuide).toContainText("token-tracker-hook");
  await expect(claudeGuide).toContainText("argument claude");
  await expect(claudeGuide).toContainText("path may be quoted");
  expect(await page.evaluate(() => (window as any).__hookCalls)).toEqual([]);
  await page.evaluate(() => { (window as any).__hookCalls = []; });
  await page.getByRole("button", { name: "Check plugins" }).click();
  await expect.poll(() => page.evaluate(() => (window as any).__hookCalls.length)).toBe(2);
  expect(await page.evaluate(() => (window as any).__hookCalls)).toEqual(expect.arrayContaining([
    { source: "codex", action: "status" },
    { source: "claude", action: "status" },
  ]));
  await codex.getByRole("button", { name: "Install" }).click();
  await expect(page.getByRole("alert")).toContainText("Install failed");
  await codex.getByRole("button", { name: "Retry" }).click();
  await codex.getByRole("button", { name: "Install" }).click();
  await expect(codex).toContainText("Installed");
  await expect(codex.getByRole("button", { name: "Reinstall" })).toBeVisible();
  const trash = codex.getByRole("button", { name: "Uninstall" });
  await expect(trash).toHaveText("");
  const [reinstallBox, trashBox] = await Promise.all([codex.getByRole("button", { name: "Reinstall" }).boundingBox(), trash.boundingBox()]);
  expect(Math.abs(trashBox!.width - trashBox!.height)).toBeLessThan(1);
  expect(Math.abs(trashBox!.height - reinstallBox!.height)).toBeLessThan(1);
  await expect(trash).toHaveCSS("color", await page.evaluate(() => { const p = document.createElement("span"); p.style.color = "var(--danger)"; document.body.append(p); const c = getComputedStyle(p).color; p.remove(); return c; }));
  await claude.getByRole("button", { name: "Reinstall" }).click();
  await expect(claude).toContainText("Installed");
  await expect(sidebarDot).toHaveCount(0);
  await expect(navDot).toHaveCount(0);
  await codex.getByRole("button", { name: "Uninstall" }).click();
  await expect(codex).toContainText("Not installed");
  await expect(codex.getByRole("button", { name: "Install" })).toBeVisible();
  await expect(codex.getByRole("button", { name: "Reinstall" })).toHaveCount(0);
  await expect(codex.getByRole("button", { name: "Uninstall" })).toHaveCount(0);
  await expect(claude).toContainText("Installed");
  expect(await page.evaluate(() => (window as any).__hookCalls)).toEqual(expect.arrayContaining([
    { source: "codex", action: "install" },
    { source: "claude", action: "install" },
    { source: "codex", action: "uninstall" },
  ]));
});

test("paired displays can be renamed and revoked", async ({ page }) => {
  await mockUpdater(page);
  await page.goto("/");
  await page.evaluate(() => {
    const w = window as any;
    const bridge = w.__TAURI_INTERNALS__;
    const invoke = bridge.invoke;
    const devices: Record<string, string> = {
      first: "192.168.25.106 · 63d893",
      second: "192.168.25.101 · 90a475",
    };
    const deviceNames: Record<string, string> = {};
    w.__deviceActions = [];
    bridge.invoke = async (command: string, args: any) => {
      if (command !== "remote_display") return invoke(command, args);
      if (args.action === "rename") {
        w.__deviceActions.push({ action: args.action, value: args.value, name: args.name });
        const name = args.name.trim();
        if (name) deviceNames[args.value] = name;
        else delete deviceNames[args.value];
      }
      if (args.action === "revoke") {
        w.__deviceActions.push({ action: args.action, value: args.value });
        delete devices[args.value];
        delete deviceNames[args.value];
      }
      return { enabled: true, trusted: [], https: false, url: "http://192.168.25.1:8743", devices: { ...devices }, deviceNames: { ...deviceNames } };
    };
  });
  await page.getByRole("button", { name: "Settings" }).click();
  const first = page.locator(".device").first();
  const second = page.locator(".device").nth(1);
  await expect(first).toBeVisible();
  const firstEdit = first.getByRole("button", { name: "Rename device" });
  const firstRevoke = first.getByRole("button", { name: "Revoke" });
  const secondRevoke = second.getByRole("button", { name: "Revoke" });
  await expect(firstEdit.locator("svg")).toBeVisible();
  expect((await firstEdit.boundingBox())!.x).toBeLessThan((await first.getByText("192.168.25.106 · 63d893").boundingBox())!.x);
  expect(Math.abs((await firstRevoke.boundingBox())!.x - (await secondRevoke.boundingBox())!.x)).toBeLessThan(1);

  await firstEdit.click();
  const name = first.getByRole("textbox", { name: "Device name" });
  await expect(name).toBeFocused();
  await name.fill("Living room");
  await page.waitForTimeout(1200);
  await expect(name).toHaveValue("Living room");
  await first.getByRole("button", { name: "Cancel" }).click();
  await expect(name).toHaveCount(0);
  expect(await page.evaluate(() => (window as any).__deviceActions)).toEqual([]);

  await firstEdit.click();
  await name.fill("Living room");
  await first.getByRole("button", { name: "Save" }).click();
  await expect(first.getByText("Living room", { exact: true })).toBeVisible();
  await expect(first.getByText("192.168.25.106 · 63d893", { exact: true })).toBeVisible();
  await firstEdit.click();
  await name.fill("");
  await first.getByRole("button", { name: "Save" }).click();
  await expect(first.getByText("Living room", { exact: true })).toHaveCount(0);
  await expect(first.getByText("192.168.25.106 · 63d893", { exact: true })).toBeVisible();
  await firstRevoke.click();
  await expect(page.locator(".device")).toHaveCount(1);
  await expect(page.locator(".device").first()).toContainText("192.168.25.101 · 90a475");
  expect(await page.evaluate(() => (window as any).__deviceActions)).toEqual([
    { action: "rename", value: "first", name: "Living room" },
    { action: "rename", value: "first", name: "" },
    { action: "revoke", value: "first" },
  ]);
});

test("sharing trusts a LAN and pairs using the selected IP address", async ({ page }) => {
  await mockUpdater(page);
  await page.goto("/");
  await page.evaluate(() => {
    const bridge = (window as any).__TAURI_INTERNALS__;
    const invoke = bridge.invoke;
    let enabled = false;
    let trusted = false;
    let inviting = false;
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: async (value: string) => { (window as any).copied = value; } },
    });
    bridge.invoke = async (command: string, args: any) => {
      if (command !== "remote_display") return invoke(command, args);
      if (args.action === "enable") {
        enabled = true;
      }
      if (args.action === "trust") trusted = args.value === "home";
      if (args.action === "forget") enabled = trusted = false;
      if (args.action === "disable") enabled = false;
      if (args.action === "invite") inviting = true;
      if (args.action === "cancel" || (window as any).expire) inviting = false;
      if (["approve", "decline"].includes(args.action) && args.value === "request-id") {
        (window as any).decision = args.action;
        (window as any).scanned = false;
      }
      if ((window as any).scanned) inviting = false;
      (window as any).expire = false;
      const id = (window as any).away ? "other" : "home";
      const common = { enabled, trusted: trusted ? ["home"] : [] };
      return enabled && trusted && id === "home" ? {
        ...common, url: "http://192.168.1.5:8743", devices: {},
        https: false,
        pending: (window as any).scanned ? { id: "request-id", ip: "192.168.1.6" } : null,
        invite: inviting ? { code: "0AZ1-B2C3", left: 60, qr: '<svg xmlns="http://www.w3.org/2000/svg"/>' } : null,
      } : { ...common, https: false, interfaces: [{ interface: "en0", ip: "192.168.1.5", gateway: "192.168.1.1", id }] };
    };
  });
  await page.getByRole("button", { name: "Settings" }).click();
  const displayLink = page.getByRole("link", { name: "Remote Display" });
  await expect(displayLink.locator("svg.nav-icon")).toBeVisible();
  const toggle = page.getByRole("switch", { name: "Enable sharing" });
  await expect(toggle).not.toBeChecked();
  await expect(toggle).toHaveCSS("width", "36px");
  await expect(page.getByLabel("Local hostname")).toHaveCount(0);
  await toggle.click();
  await expect(toggle).toBeChecked();
  await expect(page.getByRole("button", { name: "Pair a display" })).toHaveCount(0);
  await page.getByRole("button", { name: "Trust and share" }).click();
  const url = page.getByText("http://192.168.1.5:8743", { exact: true });
  await expect(url).toBeVisible();
  await page.evaluate(() => { (window as any).away = true; });
  await expect(page.getByText(/Sharing paused/)).toBeVisible();
  await expect(url).toHaveCount(0);
  await page.evaluate(() => { (window as any).away = false; });
  await expect(url).toBeVisible();
  await expect(page.getByText(/HTTP sharing is unencrypted/)).toBeVisible();
  await expect(page.getByText("Certificate setup")).toHaveCount(0);
  await expect(page.getByRole("button", { name: /fingerprint/i })).toHaveCount(0);
  await page.getByRole("button", { name: "Pair a display" }).click();
  const dialog = page.getByRole("dialog", { name: "Pair a display" });
  const qr = dialog.getByAltText("Display pairing QR code");
  await expect(qr).toBeVisible();
  await expect(dialog.getByRole("timer")).toHaveText("Expires in 1:00");
  await expect(dialog.getByRole("group")).toHaveText("0AZ1-B2C3");
  await expect(dialog.getByRole("button", { name: /Use hostname|Use IP address/ })).toHaveCount(0);
  const copyCode = dialog.getByRole("button", { name: "Copy pairing code" });
  await copyCode.click();
  expect(await page.evaluate(() => (window as any).copied)).toBe("0AZ1-B2C3");
  await dialog.getByText("Pair manually").click();
  const codeBox = await dialog.getByRole("group").boundingBox();
  const addressBox = await dialog.getByRole("textbox").boundingBox();
  expect(codeBox!.y + codeBox!.height).toBeLessThan(addressBox!.y);
  await expect(qr).toHaveCount(0);
  await expect(dialog.getByRole("group")).toHaveText("0AZ1-B2C3");
  await expect(dialog.locator("strong")).toHaveCount(8);
  await expect(dialog.getByRole("textbox")).toHaveValue("http://192.168.1.5:8743");
  await dialog.getByRole("button", { name: "Copy display address" }).click();
  expect(await page.evaluate(() => (window as any).copied)).toBe("http://192.168.1.5:8743");
  await copyCode.click();
  expect(await page.evaluate(() => (window as any).copied)).toBe("0AZ1-B2C3");
  await page.evaluate(() => { (window as any).expire = true; });
  await expect(dialog.getByRole("alert")).toContainText("expired");
  await expect(dialog.getByRole("group")).toHaveCount(0);
  await expect(copyCode).toHaveCount(0);
  await dialog.getByText("Regenerate").click();
  await expect(dialog.getByRole("timer")).toBeVisible();
  await dialog.getByText("Show QR code").click();
  await expect(qr).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  for (const decision of ["Decline", "Approve"]) {
    await page.getByRole("button", { name: "Pair a display" }).click();
    await expect(qr).toBeVisible();
    await page.evaluate(() => { (window as any).scanned = true; });
    await expect(dialog.getByRole("status")).toContainText("192.168.1.6");
    await expect(qr).toHaveCount(0);
    await page.keyboard.press("Escape");
    await dialog.getByRole("button", { name: decision }).click();
    await expect(dialog).toHaveCount(0);
    expect(await page.evaluate(() => (window as any).decision)).toBe(decision.toLowerCase());
  }
  await toggle.click();
  await expect(toggle).not.toBeChecked();
  await expect(page.getByLabel("LAN address")).toBeVisible();
  await page.getByRole("button", { name: "Forget all and stop sharing" }).click();
  await toggle.click();
  await expect(page.getByRole("button", { name: "Trust and share" })).toBeVisible();
  await expect(url).toHaveCount(0);
});
