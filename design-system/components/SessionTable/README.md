# SessionTable

The Data page's session list: sticky header and footer, sortable columns, expandable transcript sub-rows.

Hand-written from `src/app.css:203-263`, `src/lib/components/SessionList.svelte`.

## Use
- Wrap in `.table-wrap` (`surface`, 1px `border`, `radius-lg`, scrolls).
- Cells: padding 5px 10px, 1px `border` bottom, no wrapping, tabular numerals.
- Header: sticky, `surface-2`, `table-head` style; `th.sortable` turns `accent` on hover.
- Rows that open detail: `tr.clickable`, hover `row-hover`.
- Transcript rows: `tr.sub` (`surface-2`, 12px) with `td.sub-label` indented 36px; toggle with `button.chevron`.
- Footer: sticky `tfoot` in `surface-2`, 600; label "Total (N sessions)" sums the filtered sessions.
- Unpriced cost: `—` with `title="No price for <models>"`; count it as zero in totals.

## Consumer provides
Sessions, sort state, the open handler. Empty: `.state` "No sessions match the filters."
