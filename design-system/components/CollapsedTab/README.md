# CollapsedTab

The widget docked to the right screen edge as a slim tab, one segment per harness.

Hand-written from `src/lib/components/CollapsedTab.svelte`; segment internals approximated.

## Use
- Tab: 1px `border` with no right border, left corners `radius-lg`, `surface` at 94%.
- Styles: Ring (default, 30px wide, 15px left radius), Bar (18px, 4×20px tracks), Percentage (16px, 9px bold mono numerals).
- Segments are separated by a thin divider (`border` at 60%).
- Orientation: Top to bottom, Bottom to top, Upright (22px wide).
- Hover the tab for about 150ms to peek the widget; it hides about 400ms after the pointer leaves.
- Dragging moves it continuously; release snaps to the nearest 5% of the work-area height.
