# DateRange

A trigger button that opens a popup of presets beside a month calendar; used on Data and Dashboard.

Hand-written from `src/lib/components/DateRange.svelte`, `DateRangeMonth.svelte`. Footer button labels are illustrative.

## Use
- Trigger: a default button, min 154px, shows the preset name or the range.
- Popup: `surface`, 1px `border`, `radius-popup`, `shadow-popover`, padding 12px, max 720px wide.
- Presets in order: All dates, Today, Yesterday, This week, Last week, This month, Last month, This billing cycle, Last billing cycle, Custom. Active preset: `accent` / `accent-text`.
- Days: 30px buttons in 32px cells, `radius-md`; endpoints `accent` fill, the span between a 23% `accent` tint. Both endpoints are included.
- Billing-cycle presets highlight from the earliest start to the latest end across harnesses.

## Consumer provides
The range, the change handler, billing cycles per harness when set.
