import { test, expect, type Page } from "@playwright/test";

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
          return w.__noUpdate ? null : { rid: 42, version: "0.7.0", currentVersion: "0.6.0" };
        }
        if (command === "plugin:updater|download") {
          w.__sendDownloadEvent = (event: unknown) => args.onEvent.onmessage(event);
          return await new Promise((resolve, reject) => {
            w.__finishDownload = () => w.__downloadShouldFail ? reject("Network error") : resolve(99);
          });
        }
        if (command === "plugin:updater|install" && w.__installShouldFail) throw "Install error";
        if (command === "plugin:process|restart" && w.__restartShouldFail) throw "Restart error";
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
          if (args.event === "check-for-updates") w.__manualCheck = () => w.__callbacks[args.handler]({});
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

async function openUpToDateDialog(page: Page) {
  await mockUpdater(page);
  await page.addInitScript(() => { (window as any).__noUpdate = true; });
  await page.goto("/");
  await expect.poll(() => page.evaluate(() => typeof (window as any).__manualCheck)).toBe("function");
  const dialog = page.locator("dialog.check-result-dialog");
  await expect(dialog).toBeHidden();
  await page.evaluate(() => (window as any).__manualCheck());
  await expect(dialog).toBeVisible();
  return dialog;
}

test("manual up-to-date result opens a dialog closed by OK", async ({ page }) => {
  const dialog = await openUpToDateDialog(page);
  await expect(dialog.locator("#check-result-title")).toHaveText("Updates");
  await expect(dialog.locator("#check-result-description")).toHaveText("Token Tracker is up to date.");
  await expect(dialog.locator("#check-result-description")).not.toHaveClass(/update-error/);
  await expect(page.locator(".update-status, .update-toast")).toHaveCount(0);
  await dialog.getByRole("button", { name: "OK" }).click();
  await expect(dialog).toBeHidden();
});

test("check result dialog closes on Escape", async ({ page }) => {
  const dialog = await openUpToDateDialog(page);
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
});

test("check result dialog closes on backdrop click but not on dialog click", async ({ page }) => {
  const dialog = await openUpToDateDialog(page);
  await dialog.locator("#check-result-title").click();
  await expect(dialog).toBeVisible();
  const box = await dialog.boundingBox();
  expect(box).not.toBeNull();
  expect(box!.x).toBeGreaterThan(5);
  await page.mouse.click(2, 2);
  await expect(dialog).toBeHidden();
});

test("manual check stays silent while pending and shows failures in a dialog", async ({ page }) => {
  await mockUpdater(page);
  await page.addInitScript(() => { (window as any).__noUpdate = true; });
  await page.goto("/");
  await expect.poll(() => page.evaluate(() => typeof (window as any).__manualCheck)).toBe("function");
  await page.evaluate(() => {
    const w = window as any;
    w.__delayCheck = true;
    w.__checkShouldFail = true;
    w.__manualCheck();
  });
  await expect.poll(() => page.evaluate(() => typeof (window as any).__finishCheck)).toBe("function");
  await expect(page.getByText("Checking for updates…")).toHaveCount(0);
  await expect(page.locator(".update-status, .update-toast")).toHaveCount(0);
  await expect(page.locator("dialog.check-result-dialog")).toBeHidden();
  await page.evaluate(() => (window as any).__finishCheck());
  const dialog = page.getByRole("dialog", { name: "Update check failed" });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole("heading", { name: "Update check failed" })).toBeVisible();
  const description = dialog.locator("#check-result-description");
  await expect(description).toContainText("Check error");
  await expect(description).toHaveClass(/update-error/);
  await dialog.getByRole("button", { name: "OK" }).click();
  await expect(dialog).toBeHidden();
});

test("native Settings action opens the Settings page", async ({ page }) => {
  await mockUpdater(page);
  await page.goto("/");
  await expect(page.getByRole("button", { name: "Dashboard" })).toHaveAttribute("aria-current", "page");
  await expect.poll(() => page.evaluate(() => typeof (window as any).__openSettings)).toBe("function");
  await page.evaluate(() => (window as any).__openSettings());
  await expect(page.getByRole("button", { name: "Settings" })).toHaveAttribute("aria-current", "page");
  await expect(page.getByRole("heading", { name: "Updates" })).toBeVisible();
});

test("tray Open Dashboard returns from Settings to the session list", async ({ page }) => {
  await mockUpdater(page);
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { name: "Widget" })).toBeVisible();
  await expect.poll(() => page.evaluate(() => typeof (window as any).__openDashboard)).toBe("function");
  await page.evaluate(() => (window as any).__openDashboard());
  await expect(page.getByRole("button", { name: "Dashboard" })).toHaveAttribute("aria-current", "page");
  await expect(page.getByTestId("source-filter")).toBeVisible();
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
  await page.evaluate(() => (window as any).__manualCheck());
  await expect.poll(checkCount).toBe(3);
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
  const checksBefore = (await page.evaluate(() => (window as any).__calls as string[])).filter(c => c === "plugin:updater|check").length;
  await page.evaluate(() => (window as any).__manualCheck());
  const readyDialog = page.locator("dialog.check-result-dialog");
  await expect(readyDialog.getByText("Version 0.7.0 is ready to install.")).toBeVisible();
  await readyDialog.getByRole("button", { name: "OK" }).click();
  await expect(readyDialog).toBeHidden();
  expect((await page.evaluate(() => (window as any).__calls as string[])).filter(c => c === "plugin:updater|check")).toHaveLength(checksBefore);
  await restart.click();
  await expect(prompt).toBeVisible();
  await prompt.getByRole("button", { name: "Later" }).click();
  await expect(prompt).not.toBeVisible();
  await restart.click();
  await expect(prompt).toBeVisible();
  await prompt.getByRole("button", { name: "Restart and install" }).click();
  await expect.poll(() => page.evaluate(() => (window as any).__calls)).toContain("plugin:updater|install");
  await expect.poll(() => page.evaluate(() => (window as any).__calls)).toContain("plugin:process|restart");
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
  expect(await page.evaluate(() => (window as any).__calls)).not.toContain("plugin:process|restart");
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
  await expect.poll(() => page.evaluate(() => ((window as any).__calls as string[]).filter(c => c === "plugin:process|restart").length)).toBe(2);
  const calls = await page.evaluate(() => (window as any).__calls as string[]);
  expect(calls.filter(c => c === "plugin:updater|download")).toHaveLength(1);
  expect(calls.filter(c => c === "plugin:updater|install")).toHaveLength(1);
});
