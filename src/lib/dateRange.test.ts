import { describe, expect, it } from "vitest";
import { parseDateRange, resolveDateRange, type DatePreset } from "./dateRange";

const now = new Date(2024, 2, 1, 12);
const resolve = (preset: DatePreset) => resolveDateRange({ preset, from: null, to: null }, now);
describe("date ranges", () => {
  it.each([
    ["today", "2024-03-01", "2024-03-01"],
    ["yesterday", "2024-02-29", "2024-02-29"],
    ["this-week", "2024-02-26", "2024-03-03"],
    ["last-week", "2024-02-19", "2024-02-25"],
    ["this-month", "2024-03-01", "2024-03-31"],
    ["last-month", "2024-02-01", "2024-02-29"],
  ] as const)("resolves %s across calendar boundaries", (preset, from, to) => {
    expect(resolve(preset)).toEqual({ preset, from, to });
  });
  it("recalculates saved presets and keeps custom dates", () => {
    expect(parseDateRange(JSON.stringify({ preset: "today", from: "2020-01-01", to: "2020-01-01" }), now)).toEqual(resolve("today"));
    const custom = { preset: "custom", from: "2023-12-01", to: null };
    expect(parseDateRange(JSON.stringify(custom), now)).toEqual(custom);
  });
  it("ignores malformed saved settings", () => {
    expect(parseDateRange(null, now)).toEqual(resolve("this-month"));
    expect(parseDateRange('{', now)).toEqual(resolve("this-month"));
    expect(parseDateRange(JSON.stringify({ preset: "custom", from: "2024-02-31", to: null }), now)).toEqual(resolve("this-month"));
    expect(parseDateRange(JSON.stringify({ preset: "all", from: null, to: null }), now)).toEqual({ preset: "all", from: null, to: null });
  });
});
