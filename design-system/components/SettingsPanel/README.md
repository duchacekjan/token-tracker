# SettingsPanel

The Settings page: a sticky section nav on the left, preference sections on the right.

Hand-written from `src/lib/components/SettingsPanel.svelte` (icons and copy copied; one harness panel shown, the others repeat it).

## Use
- Layout: 190px nav and content in a grid with a 24px gap; content up to `settings-content-max-width`. Below 700px the nav wraps above the content.
- Nav links: 16px icons, `muted`, padding 6px 8px, `radius-md`; hover or focus fills `surface-2` with `text`. The "Harness" group is a disclosure (▸/▾) listing each harness with its mark.
- Each section is `.section.preferences`: rows (`.preference`) with the label left and the control right, divided by 1px `border`.
- Selects, text fields and billing cycle date triggers share the 32px `control-height`.
- Toggles are `Switch`; exclusive choices are `SegmentedControl`; numeric thresholds are 64px text inputs with an "Apply" button and the error "Enter whole numbers from 0 to 100 in increasing order."
- Harness panels: "Billing cycle" with a `DateInput` (placeholder "Not set") and "Clear", then "Directories" as `dirlist`s and an `addrow` (path input, Browse, `primary` Add).
- Pricing: a `kv` list with the source as a badge (`codex` colours when online, `warn` otherwise) and a `primary` "Refresh prices".
- Theme select applies at once: System follows the OS, Light, Dark.
