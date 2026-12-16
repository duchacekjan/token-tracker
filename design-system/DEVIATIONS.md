# Design system deviations

Departures from the design system in `design-system/`. Add an entry to "Approved deviations" only after the user explicitly approves it, in the same commit as the change.

## Approved deviations

| Date | What | Where | Why | Approved by |
| --- | --- | --- | --- | --- |
| 2026-12-15 | New `--info` blue token (light `#0369a1`, dark `#38bdf8`) for the Background task state | `src/app.css`, `design-system/tokens.json`, `design-system/README.md`, `src/display/Display.svelte` | Background task needs a distinct blue; no info token existed | Jan Ducháček, in chat |
| 2026-12-15 | New `--success` green token (light `#0b7a5b`, dark `#5fd3ad`) for the Running activity icon, replacing brand token `--codex` | `src/app.css`, `design-system/tokens.json`, `design-system/README.md`, `src/display/Display.svelte` | Status colour must not borrow a harness brand colour | Jan Ducháček, in chat |

The 2026-12-14 label-colour deviation was replaced by the `quota-warning-text`, `quota-critical-text` and `quota-blocked-text` tokens (system change approved by Jan Ducháček, 2026-12-14).

## Known baseline gaps (not yet reviewed)

Found when the system was extracted from the app on 2026-12-13. They are not approved; review each and either fix it or move it to "Approved deviations" with the approver.

- `color-mix()` tints are not tokens: widget and collapsed tab at 94% `surface`, collapse pill `surface` + 12% white, date range fill 23% `accent`, collapsed-tab divider 60% `border` (`src/lib/components/Widget.svelte`, `CollapsedTab.svelte`, `DateRangeMonth.svelte`).
- Dialog backdrops `#0009` and `rgba(0, 0, 0, 0.45)` are not tokens (`src/App.svelte`, `src/lib/components/ExportModal.svelte`).
- Light-theme contrast below 4.5:1: `claude` on `claude-bg` (≈3.9:1), `gemini` on `gemini-bg` (≈4.2:1), `muted` on `surface-2` (≈4.4:1) (`src/app.css`).
- Collapsed tab numerals use `ui-monospace, SFMono-Regular, Menlo, monospace` (no Consolas) instead of the `mono` family (`src/lib/components/CollapsedTab.svelte`).
- Chart fallback for `--antigravity` is `#c026d3`, not the token's `#a21caf`; used only if the CSS variable is missing (`src/lib/charts/theme.ts`).
