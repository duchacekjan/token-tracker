# Button

Native `<button>` styled globally: a quiet surface button by default, `primary` for the one main action.

Hand-written from `src/app.css:69-96`, `:190-201`.

## Use
- Default: `surface` fill, 1px `border`, `radius-md`, padding 5px 12px; hover fills `surface-2`.
- `class="primary"`: `accent` fill, `accent-text` label; at most one per view or dialog ("Restart and install").
- `class="icon"`: a glyph button, 15px, line-height 1.
- `class="dashboard-icon-button"`: a 32px square (`control-height`) with a 16px SVG; give it a `title` ("Reload", "Export CSV").
- Disabled: `opacity-disabled`, default cursor.
- Focus: 2px solid `accent` outline, 1px offset.

## Consumer provides
Label text in sentence case, a `title` for icon-only buttons, the click handler.
