# StatCard

A labelled figure in a bordered card; cards sit in an auto-fill grid.

Hand-written from `src/app.css:363-397`.

## Use
- Wrap cards in `.cards` (grid, min 150px columns, `space-2-5` gap).
- `.card`: `surface`, 1px `border`, `radius-lg`, padding 8px 12px.
- `.label`: `label` style in `muted`, uppercased by CSS; write the copy in sentence case ("Total tokens").
- `.value`: `stat-value` (17px, 600, tabular numerals). `.value.small` for long text (13px, 500).
- `.wide` spans two columns, `.full` the whole row.

## Consumer provides
Label and a value already formatted (`1.2 MTok`, `$18.42`, `—` when unknown).
