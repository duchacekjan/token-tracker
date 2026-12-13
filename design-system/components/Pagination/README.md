# Pagination

Page controls under a table: rows-per-page on the left, round page buttons centred, the range on the right.

Hand-written from `src/lib/components/Pagination.svelte`. Label copy is illustrative.

## Use
- Three-column grid, `muted` text, padding 12px 10px 0.
- Page buttons: 32px circles (`control-height`), transparent; current page `accent` / `accent-text`. Prev/next glyphs at 22px.

## Consumer provides
Page, page count, page size, total, change handlers.
