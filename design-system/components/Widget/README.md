# Widget

The floating quota widget: a 194px translucent panel with one section per harness.

Hand-written from `src/lib/components/Widget.svelte`; section and row layout approximated.

## Use
- Panel: `widget-width`, `surface` at 94% over transparent, 1px `border`, `radius-xl`, padding 0 11px 10px. Hover view (`.peek`) squares the right corners to dock.
- Header band, 22px: version (`micro`, `muted`) on the left of the dashboard button.
- Drag handle: 72×14px `surface-2` pill holding two rows of seven 2px `muted` dots, almost flush with the top edge. It is the only drag spot: grab cursor, grabbing while pressed.
- Collapse pill: 16×44px on the left edge, half outside; grows to 18×56px and turns `accent` on hover or focus (120ms, none under reduced motion).
- Each harness section sets `--harness` to its token; bars and rings fill with it until a threshold: `quota-warning` (75%), `quota-critical` (90%), `quota-blocked` (100%). At or above the warning threshold the percentage label uses the matching text token (`quota-warning-text`, `quota-critical-text`, `quota-blocked-text`); below it the label stays `text`.
- Rings: 22px, stroke 5. Two quotas share one ring as two halves with a gap; a single quota uses a full ring.
- A harness without data shows a muted icon and `—`.
