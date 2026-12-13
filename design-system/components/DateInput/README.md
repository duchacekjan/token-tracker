# DateInput

A single-date field that opens a one-month calendar popover; used for each harness's billing-cycle start.

Hand-written from `src/lib/components/DateInput.svelte`, `DateRangeMonth.svelte`.

## Use
- Field: a default button, min 154px, the date as "Dec 3, 2026" (locale short month) and a 16px calendar icon on the right. Empty: the placeholder in `muted` ("Select date" by default; Settings uses "Not set").
- Popover: 260px, `surface`, 1px `border`, `radius-popup`, `shadow-popover`, `z-popover` so it opens above a popup. Month heading 32px with 28px prev/next buttons.
- Days follow DateRange: 30px buttons, `accent` fill when selected.
- Escape or a click outside closes it and returns focus to the field.
- Pair it with a "Clear" button when the value is optional.

## Consumer provides
`value` (ISO date), `onchange`, `label` (used for the aria labels), optional `min`, `max`, `placeholder`, `disabled`.
