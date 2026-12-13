# Switch

An on/off toggle for a setting, built on a native checkbox.

Hand-written from `src/lib/components/SettingsPanel.svelte`.

## Use
- 36×20px, `radius-pill`. Off: `muted` track and border. On: `accent`. Knob: 14px `surface` disc, slides 16px.
- 0.15s transitions, none under `prefers-reduced-motion`.
- Put the label to the right; it states the setting, not the action ("Follow active screen").

## Consumer provides
The label and bound checked state.
