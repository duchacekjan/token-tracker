import { test, expect, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";

const { version } = JSON.parse(readFileSync("package.json", "utf8")) as { version: string };

const rows = ["claude", "codex", "gemini", "antigravity"].map((id, i) => ({
  id,
  status: i === 3 ? "auth" : "live",
  last: null,
  windows: ["Session", "Weekly"].slice(0, i === 2 ? 1 : 2).map((label) => ({
    label,
    usedPercent: i === 1 ? 93 : 42,
    resetsAt: new Date(Date.now() + 5 * 86400000 + 12 * 3600000).toISOString(),
  })),
  usage: Object.fromEntries(
    ["Today", "Week", "Month", "Billing"].map((period, n) => [
      period,
      {
        tokens: i === 3 ? null : (n + 1) * 1e6,
        cost: i === 3 ? null : 123456.78 + n,
        coverage: i === 1 ? "partial" : "full",
      },
    ]),
  ),
}));

async function display(page: Page, count = 4, paired = true, remaining = true) {
  const snapshot = {
    version: 1,
    rows: rows.slice(0, count),
    remaining,
    updated: new Date().toISOString(),
  };
  await page.route("**/snapshot*", (route) =>
    paired ? route.fulfill({ json: snapshot }) : route.fulfill({ status: 401 }),
  );
  await page.route("**/events*", (route) =>
    route.fulfill({ contentType: "text/event-stream", body: "data: " + JSON.stringify(snapshot) + "\n\n" }),
  );
  await page.route("**/pair", async (route) => {
    paired = ["00AZ-12B3", "secret"].includes(route.request().postDataJSON());
    await route.fulfill({ status: paired ? 200 : 403 });
  });
}

test("clicking outside Settings closes it while inside clicks keep it open", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await display(page, 1);
  await page.goto("/src/display/index.html");
  await page.getByRole("button", { name: "Settings" }).click();
  const dialog = page.getByRole("dialog", { name: "Settings" });
  const box = (await dialog.boundingBox())!;
  expect(box.x).toBeGreaterThan(0);
  await page.mouse.click(box.x + 3, box.y + 3);
  await expect(dialog).toBeVisible();
  await page.mouse.move(box.x + 3, box.y + 3);
  await page.mouse.down();
  await page.mouse.move(1, 1);
  await page.mouse.up();
  await expect(dialog).toBeVisible();
  await page.mouse.click(1, 1);
  await expect(dialog).toBeHidden();
});

for (const count of [1, 2, 3, 4]) {
  test("display preferences with " + count + " harnesses", async ({ page }) => {
    if (count === 1) await page.addInitScript(() => { localStorage.layout = "Grid"; });
    await display(page, count);
    await page.goto("/src/display/index.html");
    await expect(page.locator("article")).toHaveCount(Math.min(count, 2));
    await expect(page.locator(".meter b").first()).toHaveText("58%");
    await expect(page.locator("footer")).toContainText("Updated");
    await expect(page.locator("footer")).not.toContainText("Quota");
    await page.getByRole("button", { name: "Settings" }).click();
    await expect(page.getByRole("button", { name: "Progress bar", exact: true })).toHaveAttribute("aria-pressed", "true");
    if (count > 1) await page.getByLabel("Move codex up").click();
    for (const [index, period] of ["Today", "Week", "Month", "Billing"].entries()) {
      await page.getByLabel("Usage period").selectOption(period);
      await expect(page.locator(".usage").first()).toContainText(index + 1 + " MTok");
      await expect(page.locator(".usage").first()).toContainText("$123,45" + (6 + index) + ".78");
    }
    for (const [width, height] of [
      [768, 1024],
      [1280, 1600],
      [390, 1600],
      [1180, 820],
    ]) {
      await page.setViewportSize({ width, height });
      for (const layout of ["Progress bar", "Ring"]) {
        await page.getByRole("button", { name: layout, exact: true }).click();
        await expect(page.locator(".usage")).toHaveCount(Math.min(count, 2));
        if (layout === "Ring") await expect(page.locator(".ring-row")).toHaveCount(Math.min(count, 2));
        expect(await page.evaluate(() => document.body.scrollWidth <= innerWidth)).toBeTruthy();
      }
    }
    await page.getByRole("button", { name: "Dark" }).click();
    await page.reload();
    await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
    await expect(page.locator("article h2").first()).toHaveText(count > 1 ? "Codex" : "Claude");
    await expect(page.locator(".usage").first()).toContainText("4 MTok");
  });
}
test("manual pairing preserves leading zeros and retries", async ({ page }) => {
  await display(page, 1, false);
  await page.goto("/src/display/index.html");
  await page.getByRole("textbox").first().fill("11111111");
  await page.getByRole("button", { name: "Pair display" }).click();
  await expect(page.getByRole("status")).toContainText("expired");
  await page.getByRole("textbox").first().fill("00az 12b3");
  await page.getByRole("button", { name: "Pair display" }).click();
  await expect(page.locator("article")).toHaveCount(1);
});
test("QR fragment clears before pairing", async ({ page }) => {
  await display(page, 1, false);
  let approve!: () => void;
  const waiting = new Promise<void>(resolve => { approve = resolve; });
  await page.route("**/pair", async route => {
    await waiting;
    await route.fallback();
  });
  await page.goto("/src/display/index.html#secret");
  await expect(page.getByRole("status")).toContainText("Waiting for desktop approval");
  await expect(page.getByRole("textbox").first()).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Pair display" })).toHaveCount(0);
  approve();
  await expect(page.locator("article")).toHaveCount(1);
  expect(new URL(page.url()).hash).toBe("");
});

test("revoked and incompatible streams clear private values", async ({ page }) => {
  await page.addInitScript(() => (localStorage.paired = "1"));
  await display(page, 1);
  await page.goto("/src/display/index.html");
  await expect(page.locator("article")).toHaveCount(1);
  await page.route("**/snapshot*", (route) => route.fulfill({ status: 401 }));
  await page.evaluate(() => window.dispatchEvent(new Event("online")));
  await expect(page.getByRole("status")).toContainText("revoked");
  await expect(page.locator("article")).toHaveCount(0);
  await page.route("**/snapshot*", (route) => route.fulfill({ json: { version: 2 } }));
  await page.reload();
  await expect(page.getByText(/Incompatible version/)).toBeVisible();
});

test("quota cards leave extra viewport height below the content", async ({ page }) => {
  await display(page, 1);
  await page.setViewportSize({ width: 820, height: 768 });
  await page.goto("/src/display/index.html");
  const card = page.locator("article");
  await expect(card).toHaveCSS("row-gap", "8px");
  const area = page.locator(".cards");
  expect((await card.boundingBox())!.height).toBeGreaterThan((await area.boundingBox())!.height * 0.9);
  await page.setViewportSize({ width: 820, height: 1180 });
  await expect.poll(async () => (await card.boundingBox())!.height <= (await area.boundingBox())!.height / 2 + 1).toBe(true);
});

test.describe("phone display", () => {
  test.use({ isMobile: true, hasTouch: true });

  test("tapping outside Settings closes it", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await display(page, 1);
    await page.goto("/src/display/index.html");
    await page.getByRole("button", { name: "Settings" }).tap();
    const dialog = page.getByRole("dialog", { name: "Settings" });
    const box = (await dialog.boundingBox())!;
    expect(box.x).toBeGreaterThan(0);
    await page.touchscreen.tap(box.x + 3, box.y + 3);
    await expect(dialog).toBeVisible();
    await page.touchscreen.tap(1, 1);
    await expect(dialog).toBeHidden();
  });

  test("mobile connection dot stays beside Settings and reports offline", async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 568 });
    await page.addInitScript(() => {
      (window as any).EventSource = class {
        constructor() { (window as any).stream = this; }
        close() {}
      };
    });
    await display(page, 1);
    await page.goto("/src/display/index.html");
    const dot = page.locator(".connection [role=status]");
    const settings = page.getByRole("button", { name: "Settings" });
    await expect(dot).toHaveText("Connected");
    await expect(page.locator(".display")).toHaveCSS("padding-top", "12px");
    let connectedGap = 0;
    const checkDot = async (token: string) => {
      await expect(dot).toHaveCSS("width", "8px");
      await expect(dot).toHaveCSS("height", "8px");
      expect(await dot.evaluate((el, token) => {
        const style = getComputedStyle(el);
        const color = style.getPropertyValue(token).trim();
        const rgb = color.slice(1).match(/../g)!.map(hex => parseInt(hex, 16));
        return style.backgroundColor === "rgb(" + rgb.join(", ") + ")";
      }, token)).toBe(true);
      const box = (await dot.boundingBox())!;
      const gear = (await settings.boundingBox())!;
      expect(box.x + box.width).toBeLessThan(gear.x);
      connectedGap = gear.x - box.x - box.width;
      expect(Math.abs(box.y + box.height / 2 - gear.y - gear.height / 2)).toBeLessThan(1);
    };
    await checkDot("--codex");
    await page.evaluate(() => (window as any).stream.onerror());
    await expect(dot).toContainText("Offline");
    const reconnect = page.getByRole("button", { name: "Reconnect" });
    await expect(reconnect).toBeVisible();
    await expect(dot).toHaveCSS("width", "0px");
    await expect(dot).toHaveCSS("background-color", "rgba(0, 0, 0, 0)");
    await expect(dot).toContainText("Offline");
    const icon = reconnect.locator("svg");
    const iconBox = (await icon.boundingBox())!;
    expect([iconBox.width, iconBox.height]).toEqual([20, 20]);
    expect(await icon.evaluate(el => {
      const probe = document.createElement("i");
      probe.style.color = "var(--warn)";
      document.body.append(probe);
      const warn = getComputedStyle(probe).color;
      probe.remove();
      return getComputedStyle(el).color === warn;
    })).toBe(true);
    const button = (await reconnect.boundingBox())!;
    const gear = (await settings.boundingBox())!;
    expect(button.x + button.width).toBeLessThanOrEqual(gear.x);
    expect(gear.x - button.x - button.width).toBeCloseTo(connectedGap, 1);
    expect(Math.abs(button.y + button.height / 2 - gear.y - gear.height / 2)).toBeLessThan(1);
    await page.setViewportSize({ width: 844, height: 390 });
    await expect(dot).toHaveCSS("width", "0px");
  });

  test("Home Screen mode reserves space for the system bar", async ({ page }) => {
    await page.addInitScript(() => Object.defineProperty(navigator, "standalone", { value: true }));
    await display(page, 1);
    await page.goto("/src/display/index.html");
    for (const size of [{ width: 390, height: 844 }, { width: 1024, height: 768 }]) {
      await page.setViewportSize(size);
      await expect(page.locator(".display")).toHaveCSS("padding-top", "44px");
    }
  });

  for (const [width, height] of [[320, 568], [390, 844]]) {
    test(`pair, rotate and switch layouts at ${width}px`, async ({ page }) => {
      await page.setViewportSize({ width, height });
      await display(page, 4, false);
      await page.goto("/src/display/index.html");
      const fits = async () => {
        expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
        expect(await page.locator("form, dialog[open], .scroll, .usage, article").evaluateAll(
          elements => elements.every(el => el.scrollWidth <= el.clientWidth + 1),
        )).toBe(true);
      };
      const fields = page.getByRole("textbox");
      await expect(fields).toHaveCount(8);
      await fields.first().tap();
      await page.keyboard.type("abc");
      await expect(fields.nth(3)).toBeFocused();
      await page.keyboard.press("Backspace");
      await expect(fields.nth(2)).toBeFocused();
      await expect(fields.nth(2)).toHaveValue("");
      await fields.nth(1).tap();
      await page.keyboard.press("Delete");
      await expect(fields.first()).toBeFocused();
      await expect(fields.nth(1)).toHaveValue("");
      await page.keyboard.type("abcdefgh");
      await expect(fields.last()).toBeFocused();
      await fields.nth(5).tap();
      await fields.nth(5).evaluate(field => {
        const clipboardData = new DataTransfer();
        clipboardData.setData("text/plain", "00az-12b3");
        field.dispatchEvent(new ClipboardEvent("paste", { clipboardData, bubbles: true, cancelable: true }));
      });
      expect(await fields.evaluateAll(nodes => nodes.map(n => (n as HTMLInputElement).value).join(""))).toBe("00AZ12B3");
      await fits();
      await page.getByRole("button", { name: "Pair display" }).tap();
      await expect(page.locator("article")).toHaveCount(2);
      for (const size of [{ width, height }, { width: height, height: width }]) {
        await page.setViewportSize(size);
        for (const layout of ["Progress bar", "Ring"]) {
          await page.getByRole("button", { name: "Settings" }).tap();
          await fits();
          await page.getByRole("button", { name: layout, exact: true }).tap();
          await page.getByLabel("Usage period").selectOption("Billing");
          await page.getByRole("button", { name: "Close" }).tap();
          await expect(page.locator(".usage")).toHaveCount(2);
          await expect(page.locator(".usage").first()).toContainText("$123,459.78");
          await fits();
          const cards = page.locator("article");
          const first = await cards.nth(0).boundingBox();
          const second = await cards.nth(1).boundingBox();
          const meter = cards.first().locator(".meter").first();
          const reset = meter.locator("small");
          await expect(reset).toContainText("Resets in");
          expect((await reset.boundingBox())!.y).toBeLessThan((await meter.locator("b").boundingBox())!.y + 10);
          if (size.width > size.height) expect(second!.x).toBeGreaterThan(first!.x);
          else expect(first!.x).toBeCloseTo(second!.x, 0);
          if (layout === "Ring") await expect(page.locator(".ring-row")).toHaveCount(2);
        }
      }
    });
  }
});

test("visible display reconnects after desktop restart and shows quota used", async ({ page }) => {
  await display(page, 1, true, false);
  let attempts = 0;
  await page.route("**/snapshot*", (route) =>
    ++attempts <= 4 ? route.fulfill({ status: 503 }) : route.fallback(),
  );
  await page.goto("/src/display/index.html");
  await expect(page.locator(".meter b").first()).toHaveText("42%", { timeout: 12000 });
  await expect(page.locator("footer")).not.toContainText("Quota");
});

test("quota percentage colours follow the bar state", async ({ page }) => {
  await display(page, 2, true, false);
  await page.goto("/src/display/index.html");
  const labels = page.locator(".meter b");
  const colors = await labels.evaluateAll((els) => els.map((el) => getComputedStyle(el).color));
  const text = await page.evaluate(() => getComputedStyle(document.body).color);
  expect(colors[0]).toBe(text);
  const theme = await page.evaluate(() => document.documentElement.dataset.theme);
  expect(colors[2]).toBe(theme === "dark" ? "rgb(230, 126, 34)" : "rgb(161, 79, 0)");
});

test("offline reconnect button retries before the automatic timer", async ({ page }) => {
  await page.clock.install({ time: new Date("2026-01-01T00:00:00Z") });
  await page.clock.pauseAt(new Date("2026-01-01T00:00:01Z"));
  await display(page, 1);
  await page.route("**/snapshot*", (route) => route.fulfill({ status: 503 }), { times: 1 });
  await page.goto("/src/display/index.html");
  const reconnect = page.getByRole("button", { name: "Reconnect" });
  await expect(reconnect.locator("svg")).toBeVisible();
  await expect(reconnect.locator("svg")).toHaveCSS("width", "20px");
  await expect(reconnect.locator("svg")).toHaveCSS("height", "20px");
  await expect(page.locator(".connection")).toContainText("Offline");
  await reconnect.click();
  await expect(page.getByRole("button", { name: "Settings" }).locator("svg")).toBeVisible();
});

test("reconnect reloads only a changed display build and keeps preferences", async ({ page }) => {
  let build = "original";
  let loads = 0;
  let snapshots = 0;
  await page.route("**/src/display/index.html", async (route) => {
    loads++;
    const response = await route.fetch();
    const html = await response.text();
    await route.fulfill({
      response,
      body: html.replace("<head>", `<head><meta name="display-build" content="${build}">`),
    });
  });
  await page.route("**/snapshot*", (route) => {
    snapshots++;
    return route.fulfill({
      headers: { "x-display-build": build },
      json: { version: 1, remaining: true, rows, updated: new Date().toISOString() },
    });
  });
  await page.addInitScript(() => {
    (window as any).EventSource = class { close() {} };
  });
  await page.goto("/src/display/index.html");
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("button", { name: "Ring" }).click();
  await page.getByRole("button", { name: "Close" }).click();
  const reconnect = () => page.evaluate(() => window.dispatchEvent(new Event("online")));
  await reconnect();
  await expect.poll(() => snapshots).toBe(2);
  expect(loads).toBe(1);
  build = "updated";
  await reconnect();
  await expect.poll(() => loads).toBe(2);
  await expect(page.locator('meta[name="display-build"]')).toHaveAttribute("content", "updated");
  await expect(page.locator(".ring-row").first()).toBeVisible();
  expect(await page.evaluate(() => sessionStorage.getItem("displayReload"))).toBeNull();
  expect(loads).toBe(2);
});

test("manual reload keeps the page offline and fetches the same build when available", async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 568 });
  await display(page, 1);
  await page.goto("/src/display/index.html");
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("button", { name: "Ring" }).click();
  const interval = page.getByLabel("Autoscroll interval");
  const period = page.getByLabel("Usage period");
  await interval.selectOption("30");
  await period.selectOption("Billing");
  const disconnect = page.getByRole("button", { name: "Disconnect" });
  const reload = page.getByRole("button", { name: "Refresh" });
  await expect(reload.locator("svg")).toHaveCount(1);
  await expect(disconnect.locator("svg")).toHaveCount(1);
  const bounds = await Promise.all([interval, period, reload, disconnect].map(el => el.boundingBox()));
  expect(bounds[0]!.width).toBeCloseTo(bounds[1]!.width, 1);
  for (const box of bounds) {
    expect(box!.height).toBeCloseTo(bounds[0]!.height, 1);
    expect(box!.x).toBeGreaterThanOrEqual(0);
    expect(box!.x + box!.width).toBeLessThanOrEqual(320);
  }
  await page.route("**/src/display/index.html", route => route.abort(), { times: 1 });
  await reload.click();
  await expect(page.getByRole("alert")).toContainText("Cannot reach the desktop");
  await expect(reload).toBeEnabled();
  await Promise.all([page.waitForEvent("framenavigated", frame => frame === page.mainFrame()), reload.click()]);
  await expect(page.locator(".ring-row").first()).toBeVisible();
  await expect(page.getByRole("dialog")).toBeHidden();
});

test("footer shows the desktop-reported version, including -dev", async ({ page }) => {
  await display(page);
  await page.route("**/src/display/index.html", async (route) => {
    const response = await route.fetch();
    const html = (await response.text()).replace("<head>", '<head><meta name="display-version" content="9.9.9-dev">');
    await route.fulfill({ response, body: html });
  });
  await page.goto("/src/display/index.html");
  await expect(page.locator("footer .version")).toHaveText("v9.9.9-dev");
});

test("footer falls back to the bundled version without the meta tag", async ({ page }) => {
  await display(page);
  await page.goto("/src/display/index.html");
  await expect(page.locator("footer .version")).toHaveText("v" + version);
});

test("Keep awake explains unavailable support", async ({ page }) => {
  await page.addInitScript(() => { Object.defineProperty(navigator, "wakeLock", { value: undefined, configurable: true }); });
  await display(page, 1);
  await page.goto("/src/display/index.html");
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByRole("switch", { name: "Keep awake" })).toBeDisabled();
  await expect(page.getByText("Keep awake is not supported by this browser.")).toBeVisible();
});

test("Keep awake explains the secure context requirement", async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(window, "isSecureContext", { value: false, configurable: true });
    Object.defineProperty(navigator, "wakeLock", { value: undefined, configurable: true });
  });
  await display(page, 1);
  await page.goto("/src/display/index.html");
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByRole("switch", { name: "Keep awake" })).toBeDisabled();
  await expect(page.getByText("Keep awake requires HTTPS or localhost.")).toBeVisible();
});

test("Keep awake requests and releases a lock and saves the preference", async ({ page }) => {
  await page.addInitScript(() => {
    (window as any).wakeRequests = 0;
    (window as any).wakeReleases = 0;
    Object.defineProperty(navigator, "wakeLock", { configurable: true, value: {
      request: async () => { (window as any).wakeRequests++; return { release: async () => { (window as any).wakeReleases++; } }; },
    } });
  });
  await display(page, 1);
  await page.goto("/src/display/index.html");
  await page.getByRole("button", { name: "Settings" }).click();
  const toggle = page.getByRole("switch", { name: "Keep awake" });
  await toggle.check();
  await expect.poll(() => page.evaluate(() => (window as any).wakeRequests)).toBe(1);
  await expect.poll(() => page.evaluate(() => localStorage.awake)).toBe("true");
  await page.reload();
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(toggle).toBeChecked();
  await expect.poll(() => page.evaluate(() => (window as any).wakeRequests)).toBe(1);
  await toggle.uncheck();
  await expect.poll(() => page.evaluate(() => (window as any).wakeReleases)).toBe(1);
  await expect.poll(() => page.evaluate(() => localStorage.awake)).toBe("false");
});

for (const [name, size] of [["desktop", { width: 1280, height: 800 }], ["phone", { width: 390, height: 844 }]] as const) {
  test("footer shows version left and update time right on " + name, async ({ page }) => {
    await page.addInitScript(() => {
      Object.defineProperty(navigator, "wakeLock", {
        value: { request: async () => ({ release: async () => {} }) },
        configurable: true,
      });
    });
    await page.setViewportSize(size);
    await display(page);
    await page.goto("/src/display/index.html");
    const footer = page.locator("footer");
    await expect(footer).toContainText("Updated");
    await expect(footer).not.toContainText("Keep awake");
    const left = await footer.getByText("v" + version, { exact: true }).boundingBox();
    const right = await footer.getByText(/^Updated/).boundingBox();
    const box = await footer.boundingBox();
    expect(left!.x).toBeLessThan(right!.x);
    expect(Math.abs(left!.y - right!.y)).toBeLessThan(left!.height);
    expect(box!.x + box!.width - (right!.x + right!.width)).toBeLessThan(box!.width * 0.1);
    await page.getByRole("button", { name: "Settings" }).click();
    await expect(page.getByRole("dialog").getByLabel("Keep awake")).toBeVisible();
  });
}

test("offline stages retain, mute, and clear data across layouts", async ({ page }) => {
  await page.clock.install({ time: new Date() });
  await page.addInitScript(() => {
    (window as any).EventSource = class {
      onerror?: () => void;
      constructor() { (window as any).displayStream = this; }
      close() {}
    };
  });
  let available = true;
  let attempts = 0;
  await display(page, 2);
  await page.route("**/snapshot*", (route) => {
    attempts++;
    return available ? route.fallback() : route.fulfill({ status: 503 });
  });
  await page.goto("/src/display/index.html");
  await expect(page.locator(".meter b").first()).toHaveText("58%");
  available = false;
  await page.evaluate(() => (window as any).displayStream.onerror());
  await expect(page.locator(".connection")).toContainText("Offline");
  await page.clock.fastForward("04:55");
  await expect(page.locator(".meter b").first()).toHaveText("58%");
  await page.getByRole("button", { name: "Reconnect" }).click();
  await expect.poll(() => attempts).toBeGreaterThan(1);
  await page.clock.fastForward("00:05");

  const checkLayouts = async (stage: "muted" | "zero" | "offline") => {
    for (const layout of ["Progress bar", "Ring"]) {
      await page.getByRole("button", { name: "Settings" }).click();
      await page.getByRole("button", { name: layout, exact: true }).click();
      await page.getByRole("button", { name: "Close" }).click();
      const meter = page.locator(".meter b");
      await expect(meter.first()).toHaveText(stage === "muted" ? "58%" : "0%");
      await expect(meter.nth(1)).toHaveText(stage === "muted" ? "58%" : "0%");
      const muted = await page.evaluate(() => {
        const probe = document.createElement("span");
        probe.style.color = "var(--muted)";
        document.body.append(probe);
        const color = getComputedStyle(probe).color;
        probe.remove();
        return color;
      });
      await expect(meter.first()).toHaveCSS("color", muted);
      await expect(page.locator("article h2").first()).toHaveCSS("color", muted);
      await expect(page.locator(".usage strong").first()).toHaveCSS("color", muted);
      if (stage === "offline") {
        await expect(page.locator(".usage strong").first()).toHaveText("Offline");
        await expect(page.locator(".meter small")).toHaveCount(0);
      } else {
        await expect(page.locator(".usage strong").first()).toContainText("1 MTok");
        await expect(page.locator(".meter small").first()).toContainText("Resets in");
      }
      const fill = layout === "Ring" ? page.locator(".ring-fill").first() : page.locator(".track div").first();
      if (layout === "Ring" && stage !== "muted") { await expect(fill).toHaveCount(0); continue; }
      const color = await fill.evaluate((el, rings) => rings ? getComputedStyle(el).stroke : getComputedStyle(el).backgroundColor, layout === "Ring");
      expect(color).toBe(muted);
    }
  };

  await checkLayouts("muted");
  await page.clock.fastForward("10:00");
  await checkLayouts("zero");
  await page.clock.fastForward("45:00");
  await checkLayouts("offline");
  available = true;
  await page.getByRole("button", { name: "Reconnect" }).click();
  await expect(page.locator(".connection")).toContainText("Connected");
  await expect(page.locator(".meter b").first()).toHaveText("58%");
  await expect(page.locator(".usage strong").first()).toContainText("1 MTok");
});

test("browser network loss immediately shows the final offline state", async ({ page, context }) => {
  await page.addInitScript(() => {
    (window as any).EventSource = class { close() {} };
  });
  await display(page, 1);
  let available = true;
  let attempts = 0;
  await page.route("**/snapshot*", (route) => {
    attempts++;
    return available ? route.fallback() : route.fulfill({ status: 503 });
  });
  await page.goto("/src/display/index.html");
  await expect(page.locator(".meter b").first()).toHaveText("58%");
  await context.setOffline(true);
  await expect(page.locator(".meter b").first()).toHaveText("0%");
  await expect(page.locator(".usage strong").first()).toHaveText("Offline");
  await expect(page.locator(".meter small")).toHaveCount(0);
  available = false;
  const before = attempts;
  await context.setOffline(false);
  await expect.poll(() => attempts).toBeGreaterThan(before);
  await expect(page.locator(".meter b").first()).toHaveText("0%");
  await expect(page.locator(".usage strong").first()).toHaveText("Offline");
  available = true;
  await page.getByRole("button", { name: "Reconnect" }).click();
  await expect(page.locator(".meter b").first()).toHaveText("58%");
});

test("limited sessions show their state and compact elapsed time", async ({ page }) => {
  const now = new Date("2026-12-15T12:00:00Z");
  await page.clock.install({ time: now });
  const snapshot = {
    version: 1, remaining: true, rows: rows.slice(0, 1), updated: now.toISOString(),
    activities: [196, 2201, 0].map((minutes, index) => ({
      source: "claude", project: "Demo", title: `Task ${index}`,
      state: "out_of_usage", since: new Date(now.getTime() - minutes * 60_000).toISOString(),
    })),
  };
  await page.addInitScript(() => { (window as any).EventSource = class { constructor() { (window as any).stream = this; } close() {} }; });
  await page.route("**/snapshot*", route => route.fulfill({ json: snapshot }));
  await page.goto("/src/display/index.html");
  const activities = page.locator(".activity");
  await expect(activities).toHaveCount(3);
  for (const [index, duration] of ["3h 16m", "1d 12h 41m", "0m"].entries()) {
    await expect(activities.nth(index)).toContainText("Out of usage");
    await expect(activities.nth(index)).not.toContainText("Running");
    await expect(activities.nth(index)).toContainText(duration);
  }
  snapshot.activities[0].state = "running";
  await page.evaluate(value => (window as any).stream.onmessage({ data: JSON.stringify(value) }), snapshot);
  await expect(activities.first()).toContainText("Running");
  await expect(activities.first()).not.toContainText("Out of usage");
});

test("live exhausted quotas mark running sessions and recover", async ({ page }) => {
  const now = new Date("2026-12-15T12:00:00Z");
  await page.clock.install({ time: now });
  const future = new Date(now.getTime() + 3600000).toISOString();
  const snapshot = {
    version: 1, remaining: true, updated: now.toISOString(),
    rows: [{ ...rows[0], status: "live", windows: [
      { label: "Session", usedPercent: 100, resetsAt: future },
      { label: "Weekly", usedPercent: 25, resetsAt: future },
    ] }],
    activities: ["running", "input", "background"].map(state => ({ source: "claude", project: "Demo", title: state, state, since: now.toISOString() })),
  };
  await page.addInitScript(() => { (window as any).EventSource = class { constructor() { (window as any).stream = this; } close() {} }; });
  await page.route("**/snapshot*", route => route.fulfill({ json: snapshot }));
  await page.goto("/src/display/index.html");
  const activity = (title: string) => page.locator(".activity").filter({ has: page.getByText(title, { exact: true }) });
  const send = async () => page.evaluate(value => (window as any).stream.onmessage({ data: JSON.stringify(value) }), snapshot);
  await expect(activity("running")).toContainText("Out of usage");
  await expect(activity("input")).toContainText("Needs input");
  await expect(activity("background")).toContainText("Background task");
  snapshot.remaining = false;
  snapshot.rows[0].windows[0].usedPercent = 99;
  snapshot.rows[0].windows[1].usedPercent = 100;
  await send();
  await expect(activity("running")).toContainText("Out of usage");
  snapshot.rows[0].windows[1].resetsAt = new Date(now.getTime() - 60000).toISOString();
  await send();
  await expect(activity("running")).toContainText("Running");
  snapshot.rows[0].windows[1].resetsAt = future;
  snapshot.rows[0].status = "stale";
  await send();
  await expect(activity("running")).toContainText("Running");
  snapshot.rows[0].status = "live";
  snapshot.rows[0].windows[1].usedPercent = 99;
  await send();
  await expect(activity("running")).toContainText("Running");
});

test("active sessions show input first, respect settings and show None offline", async ({ page }) => {
  const snapshot = {
    version: 1, remaining: true, rows: rows.slice(0, 2), updated: new Date().toISOString(),
    activities: [
      { source: "codex", project: "Demo", title: "Work", state: "running", since: new Date().toISOString() },
      { source: "codex", project: "Demo", title: "Review", state: "input", since: new Date().toISOString() },
      { source: "codex", project: "Demo", title: "Job", state: "background", since: new Date().toISOString() },
    ],
  };
  const queries: string[] = [];
  await page.addInitScript(() => { (window as any).EventSource = class { constructor() { (window as any).stream = this; } close() {} }; });
  await page.route("**/snapshot*", route => {
    queries.push(new URL(route.request().url()).search);
    return route.fulfill({ json: snapshot });
  });
  await page.goto("/src/display/index.html");
  const section = page.locator("article").filter({ hasText: "Codex" }).getByRole("region", { name: "Active sessions" });
  await expect(section).toContainText("Review");
  await expect(section.locator(".activity").first()).toContainText("Needs input");
  await expect(section).toContainText("Background task");
  await expect(section).toContainText("Demo");
  expect(queries[0]).toContain("activities=1");
  await page.getByRole("button", { name: "Settings" }).click();
  const toggle = page.getByRole("switch", { name: "Show active sessions" });
  await expect(toggle).toBeChecked();
  await expect(toggle).toHaveCSS("appearance", "none");
  await toggle.uncheck();
  await expect(section).toHaveCount(0);
  await expect.poll(() => queries.at(-1)).toBe("");
  await page.reload();
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(toggle).not.toBeChecked();
  await toggle.check();
  await expect.poll(() => queries.at(-1)).toContain("activities=1");
  await page.getByRole("button", { name: "Close" }).click();
  await expect(section).toBeVisible();
  await page.evaluate(() => (window as any).stream.onerror());
  await expect(section).toBeVisible();
  await expect(section).toContainText("None");
  await expect(section.locator(".activity")).toHaveCount(0);
  await page.context().setOffline(true);
  await page.evaluate(() => window.dispatchEvent(new Event("offline")));
  await expect(section).toContainText("None");
  await expect(section.locator(".activity")).toHaveCount(0);
});

test("session updates stream through running, input and idle", async ({ page }) => {
  const snapshot = { version: 1, remaining: true, rows: rows.slice(0, 2), updated: new Date().toISOString(), activities: [] as any[] };
  await page.addInitScript(() => { (window as any).EventSource = class {
    constructor(url: string) { (window as any).stream = this; (window as any).streamUrl = url; }
    close() {}
  }; });
  await page.route("**/snapshot*", route => route.fulfill({ json: snapshot }));
  await page.goto("/src/display/index.html");
  await expect(page.locator("article")).toHaveCount(2);
  expect(await page.evaluate(() => (window as any).streamUrl)).toBe("/events?activities=1");
  const section = page.locator("article").filter({ hasText: "Codex" }).getByRole("region", { name: "Active sessions" });
  await expect(section).toContainText("Active sessions");
  await expect(section).toContainText("None");
  const send = async (state: string | null) => {
    snapshot.activities = state ? [{ source: "codex", project: "Demo", title: "Work", state, since: new Date().toISOString() }] : [];
    await page.evaluate(value => (window as any).stream.onmessage({ data: JSON.stringify(value) }), snapshot);
  };
  await send("running");
  await expect(section.locator(".activity-heading strong")).toHaveText("Active sessions");
  await expect(section).toContainText("Running");
  await send("input");
  await expect(section).toContainText("Needs input");
  await send(null);
  await expect(section).toContainText("None");
});

test('carousel advances one harness, pauses for settings and saves interval', async ({ page }) => {
  await page.clock.install();
  await display(page, 4);
  await page.goto("/src/display/index.html");
  const cards = page.getByRole('region', { name: 'Harness cards' });
  const names = () => cards.locator('article h2').allTextContents();
  await expect.poll(names).toEqual(['Claude', 'Codex']);
  await page.clock.fastForward('00:10');
  await expect.poll(names).toEqual(['Codex', 'Gemini']);
  await page.clock.fastForward('00:10');
  await expect.poll(names).toEqual(['Gemini', 'Antigravity']);
  await page.clock.fastForward('00:10');
  await expect.poll(names).toEqual(['Claude', 'Codex']);
  await page.getByRole('button', { name: 'Settings' }).click();
  const interval = page.getByLabel('Autoscroll interval');
  await expect(interval).toHaveValue('10');
  await expect(interval.locator('option')).toHaveText(['5s', '10s', '15s', '20s', '25s', '30s']);
  await interval.selectOption('15');
  await page.clock.fastForward('00:30');
  await expect.poll(names).toEqual(['Claude', 'Codex']);
  await page.getByRole('button', { name: 'Close' }).click();
  await page.reload();
  await page.getByRole('button', { name: 'Settings' }).click();
  await expect(interval).toHaveValue('15');
});

for (const count of [1, 2, 3, 4]) {
  test(`session overflow stays within cards with ${count} harnesses`, async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    const activities = Array.from({ length: 20 }, (_, i) => ({ source: 'claude', project: 'Demo', title: `Task ${i}`, state: 'running', since: new Date().toISOString() }));
    const snapshot = { version: 1, remaining: true, rows: rows.slice(0, count), updated: new Date().toISOString(), activities };
    await page.addInitScript(() => { (window as any).EventSource = class { close() {} }; });
    await page.route('**/snapshot*', route => route.fulfill({ json: snapshot }));
    await page.goto('/src/display/index.html');
    const card = page.locator('article').first();
    const sessions = card.locator('.activities');
    await expect(sessions).toContainText('Task 19');
    const dimensions = await page.evaluate(() => {
      const cards = document.querySelector('.cards')!.getBoundingClientRect();
      const card = document.querySelector('article')!.getBoundingClientRect();
      const list = document.querySelector('.activities')!;
      return { available: cards.height, card: card.height, client: list.clientHeight, scroll: list.scrollHeight, document: document.documentElement.scrollHeight, viewport: innerHeight };
    });
    expect(dimensions.card).toBeLessThanOrEqual(dimensions.available / 2 + 1);
    expect(dimensions.scroll).toBeGreaterThan(dimensions.client);
    if (count >= 2) expect(dimensions.client).toBeGreaterThan(40);
    expect(dimensions.document).toBeLessThanOrEqual(dimensions.viewport + 1);
    await sessions.evaluate(el => { el.scrollTop = el.scrollHeight; });
    expect(await sessions.evaluate(el => el.scrollTop)).toBeGreaterThan(0);
    await page.setViewportSize({ width: 844, height: 390 });
    await expect(sessions).toBeVisible();
    if (count === 2 || count === 4) expect(await sessions.evaluate(el => el.clientHeight)).toBeGreaterThan(70);
  });
}

test('carousel dots and wheel navigate while session scrolling stays local', async ({ page }) => {
  const activities = Array.from({ length: 20 }, (_, i) => ({ source: 'codex', project: 'Demo', title: `Task ${i}`, state: 'running', since: new Date().toISOString() }));
  await page.addInitScript(() => { (window as any).EventSource = class { close() {} }; });
  await page.route('**/snapshot*', route => route.fulfill({ json: { version: 1, remaining: true, rows, updated: new Date().toISOString(), activities } }));
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/src/display/index.html');
  const names = () => page.locator('article h2').allTextContents();
  await page.getByRole('button', { name: 'Show harnesses 2 and 3' }).click();
  await expect.poll(names).toEqual(['Codex', 'Gemini']);
  const sessions = page.locator('.activities').first();
  await sessions.hover();
  await page.mouse.wheel(0, 250);
  await expect.poll(async () => sessions.evaluate(el => el.scrollTop)).toBeGreaterThan(0);
  await expect.poll(names).toEqual(['Codex', 'Gemini']);
  await page.locator('article h2').first().hover();
  await page.mouse.wheel(0, 250);
  await expect.poll(names).toEqual(['Gemini', 'Antigravity']);
});

test('touch swipe scrolls sessions locally and swipes cards between harnesses', async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });
  const page = await context.newPage();
  const activities = Array.from({ length: 20 }, (_, i) => ({ source: 'codex', project: 'Demo', title: `Task ${i}`, state: 'running', since: new Date().toISOString() }));
  await page.addInitScript(() => { (window as any).EventSource = class { close() {} }; });
  await page.route('**/snapshot*', route => route.fulfill({ json: { version: 1, remaining: true, rows, updated: new Date().toISOString(), activities } }));
  await page.goto('/src/display/index.html');
  await page.getByRole('button', { name: 'Show harnesses 2 and 3' }).tap();
  const names = () => page.locator('article h2').allTextContents();
  await expect.poll(names).toEqual(['Codex', 'Gemini']);
  const cdp = await context.newCDPSession(page);
  const swipe = async (x: number, y: number) => {
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
    for (let i = 1; i <= 5; i++) await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x, y: y - 20 * i }] });
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  };
  const list = page.locator('.activities').first();
  const bounds = (await list.boundingBox())!;
  await swipe(bounds.x + bounds.width / 2, bounds.y + bounds.height - 10);
  await expect.poll(async () => list.evaluate(el => el.scrollTop)).toBeGreaterThan(0);
  await expect.poll(names).toEqual(['Codex', 'Gemini']);
  const heading = (await page.locator('article h2').first().boundingBox())!;
  await swipe(heading.x + heading.width / 2, heading.y + 10);
  await expect.poll(names).toEqual(['Gemini', 'Antigravity']);
  await context.close();
});

test('landscape carousel fills height and swipes horizontally', async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 844, height: 390 }, isMobile: true, hasTouch: true });
  const page = await context.newPage();
  const activities = Array.from({ length: 20 }, (_, i) => ({ source: 'codex', project: 'Demo', title: `Task ${i}`, state: 'running', since: new Date().toISOString() }));
  await page.addInitScript(() => { (window as any).EventSource = class { close() {} }; });
  await page.route('**/snapshot*', route => route.fulfill({ json: { version: 1, remaining: true, rows, updated: new Date().toISOString(), activities } }));
  await page.goto('/src/display/index.html');
  const cards = page.locator('article');
  const names = () => cards.locator('h2').allTextContents();
  await expect.poll(names).toEqual(['Claude', 'Codex']);
  const checkGeometry = async () => {
    const first = (await cards.nth(0).boundingBox())!;
    const second = (await cards.nth(1).boundingBox())!;
    const area = (await page.locator('.cards').boundingBox())!;
    expect(second.x).toBeGreaterThan(first.x);
    expect(first.y).toBeCloseTo(second.y, 0);
    expect(first.height).toBeGreaterThan(area.height * 0.9);
  };
  await checkGeometry();
  await page.getByRole('button', { name: 'Show harnesses 2 and 3' }).tap();
  await expect.poll(names).toEqual(['Codex', 'Gemini']);
  const list = page.locator('.activities').first();
  await expect.poll(() => list.evaluate(el => el.scrollHeight > el.clientHeight)).toBe(true);
  await list.evaluate(el => { el.scrollTop = el.scrollHeight; });
  expect(await list.evaluate(el => el.scrollTop)).toBeGreaterThan(0);
  const cdp = await context.newCDPSession(page);
  const box = (await cards.first().locator('h2').boundingBox())!;
  const x = box.x + box.width - 10, y = box.y + box.height / 2;
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
  for (let i = 1; i <= 5; i++) await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: x - i * 20, y }] });
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await expect.poll(names).toEqual(['Gemini', 'Antigravity']);
  await page.getByRole('button', { name: 'Show harnesses 1 and 2' }).tap();
  await expect.poll(names).toEqual(['Claude', 'Codex']);
  await page.setViewportSize({ width: 1180, height: 820 });
  await checkGeometry();
  await context.close();
});

const hashId = "abcdef" + "0".repeat(58);
const idActivity = { id: hashId, source: "codex", project: "Proj", title: "Label", state: "running", since: new Date().toISOString() };

test("activity row shows project, title and short id without copy button", async ({ page }) => {
  await page.addInitScript(() => { (window as any).EventSource = class { close() {} }; });
  await page.route("**/snapshot*", route => route.fulfill({ json: { version: 1, remaining: true, rows: rows.slice(0, 2), updated: new Date().toISOString(), activities: [idActivity] } }));
  await page.goto("/src/display/index.html");
  const row = page.locator(".activity");
  await expect(row.locator(".activity-copy strong")).toHaveText("Proj");
  await expect(row.locator(".activity-sub small").first()).toHaveText("Label");
  await expect(row.locator(".activity-id")).toHaveText("abcdef");
  await expect(row.getByRole("button")).toHaveCount(0);
  await expect(page.getByRole("button", { name: /copy/i })).toHaveCount(0);
});

test("branch replaces label and hash on the second row and truncates its start", async ({ page }) => {
  await page.addInitScript(() => { (window as any).EventSource = class { close() {} }; });
  const branch = "feature/" + "very-long-segment-".repeat(8) + "END";
  await page.route("**/snapshot*", route => route.fulfill({ json: { version: 1, remaining: true, rows: rows.slice(0, 2), updated: new Date().toISOString(), activities: [{ ...idActivity, branch }] } }));
  await page.setViewportSize({ width: 360, height: 700 });
  await page.goto("/src/display/index.html");
  const row = page.locator(".activity-row").first();
  const el = row.locator(".activity-branch");
  await expect(el).toHaveText(branch);
  await expect(row.locator(".activity-label")).toHaveCount(0);
  await expect(row.locator(".activity-id")).toHaveCount(0);
  const clipped = await el.evaluate(e => e.scrollWidth > e.clientWidth);
  expect(clipped).toBe(true);
  // rtl clipping keeps the end of the text in view
  expect(await el.evaluate(e => e.scrollLeft)).toBeLessThanOrEqual(0);
  const box = await el.evaluate(e => { const r = document.createRange(); r.selectNodeContents(e.querySelector("bdi")!); const t = r.getBoundingClientRect(), p = e.getBoundingClientRect(); return { tr: t.right, pr: p.right, tl: t.left, pl: p.left }; });
  expect(Math.round(box.tr)).toBeLessThanOrEqual(Math.round(box.pr) + 1);
  expect(box.tl).toBeLessThan(box.pl);
});

test("default session title hides duplicate hash and ids right-align with elapsed time", async ({ page }) => {
  await page.addInitScript(() => { (window as any).EventSource = class { close() {} }; });
  const activities = [{ ...idActivity, title: "Session " + hashId.slice(0, 6) }, { ...idActivity, id: "b".repeat(64), title: "Custom" }];
  await page.route("**/snapshot*", route => route.fulfill({ json: { version: 1, remaining: true, rows: rows.slice(0, 2), updated: new Date().toISOString(), activities } }));
  await page.goto("/src/display/index.html");
  const first = page.locator(".activity-row").first();
  await expect(first.locator(".activity-label")).toHaveText("Session");
  await expect(first.locator(".activity-id")).toHaveText(hashId.slice(0, 6));
  await expect(page.locator(".activity-row").nth(1).locator(".activity-label")).toHaveText("Custom");
  const right = async (selector: string) => first.locator(selector).evaluate(el => el.getBoundingClientRect().right);
  expect(await right(".activity-id")).toBeCloseTo(await right(".activity-elapsed"), 0);
  const left = async (selector: string) => first.locator(selector).evaluate(el => el.getBoundingClientRect().left);
  expect(await left(".activity-project")).toBeLessThan(await left(".activity-elapsed"));
  expect(await left(".activity-project")).toBeCloseTo(await left(".activity-label"), 0);
  expect(await left(".activity-state")).toBeCloseTo(await left(".activity-label"), 0);
});

test("activity icon is green when running, blue in background and amber when out of usage", async ({ page }) => {
  await page.addInitScript(() => { (window as any).EventSource = class { close() {} }; });
  const activities = [idActivity, { ...idActivity, id: "c".repeat(64), state: "out_of_usage" }, { ...idActivity, id: "d".repeat(64), state: "background" }];
  await page.route("**/snapshot*", route => route.fulfill({ json: { version: 1, remaining: true, rows: rows.slice(0, 2), updated: new Date().toISOString(), activities } }));
  await page.goto("/src/display/index.html");
  const color = (n: number) => page.locator(".activity-row").nth(n).locator(".activity-icon").evaluate(el => getComputedStyle(el).color);
  const token = (name: string) => page.evaluate(n => { const e = document.createElement("i"); e.style.color = `var(${n})`; document.body.append(e); const c = getComputedStyle(e).color; e.remove(); return c; }, name);
  expect(await color(0)).toBe(await token("--codex"));
  expect(await color(1)).toBe(await token("--warn"));
  expect(await color(2)).toBe(await token("--info"));
  expect(await page.locator(".activity-row").nth(2).locator(".activity-state").evaluate(el => getComputedStyle(el).color)).toBe(await token("--info"));
});

const holdSetup = async (page: Page, routeIgnore?: (body: any, header: string | undefined) => void) => {
  await page.addInitScript(() => { (window as any).EventSource = class { close() {} }; });
  await page.route("**/snapshot*", route => route.fulfill({ json: { version: 1, remaining: true, rows: rows.slice(0, 2), updated: new Date().toISOString(), activities: [idActivity] } }));
  await page.route("**/activities/ignore", route => { routeIgnore?.(route.request().postDataJSON(), route.request().headers()["x-display"]); return route.fulfill({ status: 204 }); });
  await page.goto("/src/display/index.html");
};

const holdMouse = async (page: Page, ms = 600) => {
  const box = (await page.locator(".activity-row").boundingBox())!;
  await page.mouse.move(box.x + 40, box.y + box.height / 2);
  await page.mouse.down();
  await page.waitForTimeout(ms);
  await page.mouse.up();
  await page.waitForTimeout(450);
};
const confirm = (page: Page) => page.getByRole("dialog", { name: "Ignore this session?" });

test("mouse hold opens ignore dialog, Ignore posts id and hides row", async ({ page }) => {
  let body: any;
  let header: string | undefined;
  await holdSetup(page, (b, h) => { body = b; header = h; });
  await holdMouse(page);
  await expect(confirm(page)).toBeVisible();
  await expect(confirm(page)).toContainText("Proj · abcdef");
  await confirm(page).getByRole("button", { name: "Ignore", exact: true }).click();
  await expect(confirm(page)).toBeHidden();
  await expect(page.locator(".activity")).toHaveCount(0);
  expect(body).toEqual({ id: hashId });
  expect(header).toBe("1");
});

test("touch hold opens ignore dialog, Ignore posts id and hides row", async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });
  const page = await context.newPage();
  let body: any;
  let header: string | undefined;
  await holdSetup(page, (b, h) => { body = b; header = h; });
  const cdp = await context.newCDPSession(page);
  const box = (await page.locator(".activity-row").boundingBox())!;
  const y = box.y + box.height / 2;
  await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: box.x + 40, y }] });
  await page.waitForTimeout(700);
  await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  await expect(confirm(page)).toBeVisible();
  await page.waitForTimeout(450);
  await confirm(page).getByRole("button", { name: "Ignore", exact: true }).tap();
  await expect(page.locator(".activity")).toHaveCount(0);
  expect(body).toEqual({ id: hashId });
  expect(header).toBe("1");
  await context.close();
});

test("Cancel and Escape close the ignore dialog without posting and refocus the row", async ({ page }) => {
  let posts = 0;
  await holdSetup(page, () => { posts++; });
  await holdMouse(page);
  await confirm(page).getByRole("button", { name: "Cancel" }).click();
  await expect(confirm(page)).toBeHidden();
  await expect(page.locator(".activity-row")).toBeFocused();
  await holdMouse(page);
  await expect(confirm(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(confirm(page)).toBeHidden();
  await expect(page.locator(".activity-row")).toBeFocused();
  await holdMouse(page);
  await page.mouse.click(2, 2);
  await expect(confirm(page)).toBeHidden();
  await expect(page.locator(".activity")).toHaveCount(1);
  expect(posts).toBe(0);
});

test("quick tap and hold-then-move do not open the ignore dialog", async ({ page }) => {
  await holdSetup(page);
  const box = (await page.locator(".activity-row").boundingBox())!;
  const x = box.x + 40, y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.waitForTimeout(100);
  await page.mouse.up();
  await page.waitForTimeout(600);
  await expect(confirm(page)).toBeHidden();
  await page.mouse.down();
  await page.mouse.move(x + 30, y, { steps: 3 });
  await page.waitForTimeout(700);
  await page.mouse.up();
  await expect(confirm(page)).toBeHidden();
});

test("web display text is not selectable but inputs are", async ({ page }) => {
  await holdSetup(page);
  await expect(page.locator(".activity-project")).toHaveCSS("user-select", "none");
  await expect(page.locator("body")).toHaveCSS("user-select", "none");
  const pairing = await page.evaluate(() => {
    const input = document.createElement("input");
    document.body.append(input);
    return getComputedStyle(input).userSelect;
  });
  expect(pairing).toBe("text");
});

for (const key of ["Enter", "Space", "ContextMenu"]) {
  test(`keyboard ${key} on focused row opens ignore dialog and Ignore posts`, async ({ page }) => {
    let body: any;
    await holdSetup(page, b => { body = b; });
    const row = page.locator(".activity-row");
    for (let i = 0; i < 30 && !(await row.evaluate(el => el === document.activeElement)); i++) await page.keyboard.press("Tab");
    await expect(row).toBeFocused();
    await page.keyboard.press(key);
    await expect(confirm(page)).toBeVisible();
    await confirm(page).getByRole("button", { name: "Ignore", exact: true }).click();
    await expect(page.locator(".activity")).toHaveCount(0);
    expect(body).toEqual({ id: hashId });
  });
}

test("failed ignore restores the row", async ({ page }) => {
  await page.addInitScript(() => { (window as any).EventSource = class { close() {} }; });
  await page.route("**/snapshot*", route => route.fulfill({ json: { version: 1, remaining: true, rows: rows.slice(0, 2), updated: new Date().toISOString(), activities: [idActivity] } }));
  await page.route("**/activities/ignore", route => route.fulfill({ status: 500 }));
  await page.goto("/src/display/index.html");
  await page.locator(".activity-row").focus();
  await page.keyboard.press("Enter");
  await confirm(page).getByRole("button", { name: "Ignore", exact: true }).click();
  await expect(page.locator(".activity")).toHaveCount(1);
});

test("row hold in landscape does not change cards", async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 844, height: 390 }, isMobile: true, hasTouch: true });
  const page = await context.newPage();
  await page.addInitScript(() => { (window as any).EventSource = class { close() {} }; });
  await page.route("**/snapshot*", route => route.fulfill({ json: { version: 1, remaining: true, rows, updated: new Date().toISOString(), activities: [idActivity] } }));
  await page.goto("/src/display/index.html");
  const names = () => page.locator("article h2").allTextContents();
  const before = await names();
  const cdp = await context.newCDPSession(page);
  const box = (await page.locator(".activity-row").first().boundingBox())!;
  const y = box.y + box.height / 2;
  await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: box.x + 30, y }] });
  await page.waitForTimeout(700);
  await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  await expect(confirm(page)).toBeVisible();
  expect(await names()).toEqual(before);
  await context.close();
});
