# Charts

The Dashboard's chart block: cumulative usage with forecast, a donut breakdown and the monthly harness summary. Rendered with ECharts 5.

Hand-written from `src/lib/components/ChartsView.svelte`, `EChart.svelte`, `src/lib/charts/theme.ts`; data is sample data.

## Use
- Controls row: Bucket (Day, Week, Month; hidden for billing-cycle presets), Metric (Tokens, USD), Pie by (Harness, Model, Project); labels in `muted`. A skipped-sessions note uses `warn`.
- Grid: two columns, 12px gap, one column under 900px. Each chart sits in a card (padding 10px 12px) with a 13px/600 title. Charts are 280px tall.
- Read every colour from tokens at draw time and redraw on theme change: axes and split lines `border`, labels and legend `muted`, tooltip `surface` / `border` / `text`.
- Usage over time: Tokens in `accent` on the left axis, Cost (USD) in `chart-3` on the right; actuals solid, forecasts dashed from the last actual point. Tooltip lists each series once. Billing-cycle presets label the axis Day 1..N.
- Donut: radius 40–70%, centred at 38%, no labels, 2px `surface` borders between slices. Harnesses use their tokens, "Other" `muted`, the rest `chart-1`…`chart-10`. Legend: vertical, right, "{name} {share}%". Token tooltips add "Cost: $…".
- Monthly summary: six months, newest first; months with sessions expand (▸/▾) to `muted` per-harness rows; empty months show `—`. Tokens as "8.4 MTok".
- Empty: "No sessions match the date range."
