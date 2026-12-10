import { describe, expect, it } from "vitest";
import { cycleLength, cycleMonthKey, cycleRangeAt, cycleStartDay, cycleStartIn, resolveCycleRange } from "./billingCycle";

const d = (y: number, m: number, day: number) => new Date(y, m - 1, day, 12);

describe("billingCycle", () => {
  it("unset anchor = calendar month", () => {
    expect(cycleRangeAt(d(2026, 3, 15), "claude", {})).toEqual({ from: "2026-03-01", to: "2026-03-31", month: "2026-03" });
  });
  it("invalid anchor falls back to day 1", () => {
    expect(cycleStartDay({ claude: "x" }, "claude")).toBe(1);
    expect(cycleStartDay({ claude: "2026-13-05" }, "claude")).toBe(1);
    expect(cycleStartDay({}, "codex")).toBe(1);
  });
  it("start day opens a new cycle", () => {
    const c = { claude: "2026-10-09" };
    expect(cycleRangeAt(d(2026, 11, 8), "claude", c)).toEqual({ from: "2026-10-09", to: "2026-11-08", month: "2026-10" });
    expect(cycleRangeAt(d(2026, 11, 9), "claude", c)).toEqual({ from: "2026-11-09", to: "2026-12-08", month: "2026-11" });
  });
  it("works backwards", () => {
    expect(cycleRangeAt(d(2025, 3, 8), "claude", { claude: "2026-10-09" }).month).toBe("2025-02");
  });
  it("clamps day past month end", () => {
    expect(cycleStartIn(2026, 10, 31)).toBe("2026-11-30");
    expect(cycleStartIn(2026, 1, 31)).toBe("2026-02-28");
    expect(cycleStartIn(2028, 1, 31)).toBe("2028-02-29");
    expect(cycleRangeAt(d(2026, 2, 10), "claude", { claude: "2026-01-31" })).toEqual({ from: "2026-01-31", to: "2026-02-27", month: "2026-01" });
  });
  it("crosses year boundary", () => {
    expect(cycleRangeAt(d(2027, 1, 3), "claude", { claude: "2026-05-15" }).month).toBe("2026-12");
  });
  it("resolves offsets across January", () => {
    const now = d(2026, 1, 20);
    expect(resolveCycleRange("claude", {}, 0, now)).toEqual({ from: "2026-01-01", to: "2026-01-31", month: "2026-01" });
    expect(resolveCycleRange("claude", {}, -1, now)).toEqual({ from: "2025-12-01", to: "2025-12-31", month: "2025-12" });
    const c = { claude: "2026-01-15" };
    expect(resolveCycleRange("claude", c, -1, d(2026, 1, 10))).toEqual({ from: "2025-11-15", to: "2025-12-14", month: "2025-11" });
    expect(resolveCycleRange("claude", c, 1, d(2026, 1, 20))).toEqual({ from: "2026-02-15", to: "2026-03-14", month: "2026-02" });
  });
  it("lengths 28..31", () => {
    const len = (m: number, y = 2026) => cycleLength(cycleRangeAt(d(y, m, 10), "claude", {}));
    expect(len(2)).toBe(28);
    expect(len(2, 2028)).toBe(29);
    expect(len(4)).toBe(30);
    expect(len(3)).toBe(31);
  });
  it("cycleMonthKey uses local date of timestamps", () => {
    const c = { claude: "2026-10-09" };
    const local = (s: string) => {
      const x = new Date(s);
      return `${x.getFullYear()}-${String(x.getMonth() + 1).padStart(2, "0")}-${String(x.getDate()).padStart(2, "0")}`;
    };
    const iso = "2026-11-09T01:00:00Z";
    expect(cycleMonthKey(iso, "claude", c)).toBe(local(iso) >= "2026-11-09" ? "2026-11" : "2026-10");
    expect(cycleMonthKey("2026-11-08T12:00:00", "claude", c)).toBe("2026-10");
    expect(cycleMonthKey("2026-11-09T00:00:00", "claude", c)).toBe("2026-11");
    expect(cycleMonthKey("nope", "claude", c)).toBeNull();
    expect(cycleMonthKey(null, "claude", c)).toBeNull();
  });
});
