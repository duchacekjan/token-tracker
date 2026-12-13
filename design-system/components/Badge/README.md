# Badge

A small pill that labels a session's harness or state; `tag` is its square, outlined sibling for metadata.

Hand-written from `src/app.css:265-312`.

## Use
- `.badge.<harness>`: harness ink on its `-bg` fill (`claude` on `claude-bg`, …). Session-list badges show text labels only, never icons.
- `.badge.warn`: `warn` on `warn-bg`.
- `.badge.workers`: `accent` text, `surface-2` fill, 1px `border`.
- `.tag`: 11px `muted` text, 1px `border`, `radius-sm`, for model ids and secondary facts.
- Type: `badge` style (11px, 600); shape `radius-pill`.

## Note
In light theme, `claude` on `claude-bg` (≈3.9:1) and `gemini` on `gemini-bg` (≈4.2:1) miss 4.5:1. They are the app's values; do not use them for longer text.
