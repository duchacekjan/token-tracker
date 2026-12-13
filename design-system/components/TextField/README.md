# TextField

Text, search inputs and native selects share one quiet field style.

Hand-written from `src/app.css:98-111`, `:165-189`, `src/lib/components/FilterBar.svelte`.

## Use
- `surface` fill, 1px `border`, `radius-md`, padding 5px 8px; text inherits `body`.
- Focus: 2px solid `accent` outline, 1px offset.
- In a `.dashboard-toolbar`, inputs, selects and buttons are `control-height` (32px) tall.
- Lay filters out in `.toolbar` (`space-2` gap, wraps); `.grow` lets search take the free width (min 160px).
- Show the match count in `muted` beside the controls: "{matched} of {total} sessions".

## Consumer provides
A placeholder that names what is searched, ending with `…`.
