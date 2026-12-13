# SegmentedControl

Joined radio buttons for a small exclusive choice, each with a tiny preview.

Hand-written from `src/lib/components/SettingsPanel.svelte`.

## Use
- One outer 1px `border`, `radius-md`; segments divided by `border`.
- Checked segment: `surface-2` fill and an inset 1px `accent` ring.
- Previews: `progress-preview` (40×6px bar) and `donut-preview` (22px ring, `accent` arc on `surface-2`).

## Consumer provides
Options (two or three), the bound value.
