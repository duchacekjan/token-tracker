Token Tracker is a quiet, dense desktop utility: a session table, a dashboard of charts and a small floating quota widget. Neutral surfaces carry the data; colour is spent on one indigo accent and on the four harness hues. Build anything for it from the tokens below and the component cards.

## Content fundamentals

- Write in sentence case everywhere: buttons, headings, labels, presets ("This billing cycle", "Export CSV", "Restart and install"). Uppercase appears only through CSS on stat card labels.
- Address the reader plainly and briefly; no "we", no exclamation marks, no emoji.
- Name things by what they are: "sessions", "tokens", "cost", "harness". Harness names are proper nouns: Claude, Codex, Gemini, Antigravity. Group the rest as "Other".
- Progress copy ends with the ellipsis character `…`: "Loading sessions…", "Loading turns…".
- Empty and error copy says what happened and, when useful, what to do: "No sessions match the filters.", "No sessions found. Add extra directories in Settings if your logs live elsewhere.", "Failed to load sessions: {error}".
- Pairing dialogs show the code below the QR or above the manual URL, then present approval in place. Manual mode and the web pairing form use the stat value size in eight bordered, rounded character cells. Both views share a countdown and use danger text on expiry.
- Dialogs ask one question and label buttons with verbs: "Version {version} is ready. Restart and install the update now?" → Later · Restart and install.
- Counts read "{matched} of {total} sessions"; footers read "Total ({n} sessions)".

### Numbers

- Integers: en-US grouping, `1,209,600`.
- Compact figures: one decimal below 100 with a trailing `.0` dropped, none from 100 up: `1.2M`, `709M`, `950`.
- Token amounts on the Dashboard put a space before the unit: `950 Tok`, `1.2 KTok`, `709 MTok`, `3 BTok`.
- USD: `$` and two decimals; four decimals when the absolute value is above 0 and below 0.01 (`$0.0042`).
- Unknown or missing values show an em dash `—`, never `0` or "N/A". Unpriced cost shows `—` with the tooltip "No price for {models}" and counts as zero in totals.
- Set every column or card of figures in tabular numerals.

## Visual foundations

### Colour

- Ground: `bg` for windows, `surface` for every panel, card, table, input and button, `surface-2` for headers, footers, hover and active fills.
- Lines: 1px `border` around surfaces and between rows; dashed `border` for simple list dividers. Separate with borders, not shadows.
- Text: `text` for content, `muted` for labels, counts and secondary facts.
- `accent` (indigo) marks the one primary action, selection, focus and the token line of charts; put `accent-text` on it, never white by habit (dark theme uses dark text on its lighter accent).
- Harness colour is identity: `claude`, `codex`, `gemini`, `antigravity` for ink, chart series and widget sections; their `-bg` tokens only as badge fills under that ink. Never use a harness hue for anything else.
- Status: `success` (green, Running activity icon in the web display) and `info` (blue, Background task activity in the web display) on `surface`, `warn` on `warn-bg`, `danger` on `danger-bg`. Widget quota strokes switch from the harness colour to `quota-warning` (75%), `quota-critical` (90%) and `quota-blocked` (100%) by default; these three are fills only, never text. A quota percentage label uses `quota-warning-text`, `quota-critical-text` or `quota-blocked-text` at the same thresholds (darker variants that keep 4.5:1 contrast), and stays `text` below the warning threshold.
- Charts: harness series use the harness tokens; other categories use `chart-1` … `chart-10` in order, then repeat; "Other" uses `muted`. The cost line of the cumulative chart is `chart-3`.
- Both themes, Light and Dark, ship; the app follows the system by default. Every colour above has a value in each.
- Known contrast gaps kept from the app: `claude` on `claude-bg` (≈3.9:1) and `gemini` on `gemini-bg` (≈4.2:1) in Light; `muted` on `surface-2` in Light (≈4.4:1). Keep those pairs to short labels.

### Type

- One family, the platform's system UI stack (`sans`); `mono` for ids, paths and model names. No web fonts are bundled.
- Base is `body`: 13px/1.4. Most UI stays at 11–13px; the largest text in the app is a 17px stat value.
- Hierarchy by weight and size, not colour: `section-title` 14px bold, `body-strong` 13px 600 for chart titles, `table-head` 12px 600, `badge` 11px 600, `label` 11px tracked 0.04em and uppercased, `micro` 10px for the widget version.

### Space, size and shape

- Spacing steps are small and exact: `space-1` 4, `space-2` 8, `space-2-5` 10, `space-3` 12, `space-3-5` 14, `space-4` 16 px. Content padding is 14px top, 16px sides and bottom.
- Controls are compact: 5px 12px button padding, 5px 8px input padding; Settings fields, selects and Dashboard toolbar controls are `control-height` 32px.
- Radii by role: `radius-md` 6px for controls, `radius-lg` 8px for cards, tables and sections, `radius-popup` 9px, `radius-dialog` 10px, `radius-xl` 12px for the widget and small dialogs, `radius-pill` for badges and switches, `radius-sm` 4px for tags.
- Fixed chrome: `sidebar-width` 52px with `nav-button-size` 36px buttons; `widget-width` 194px; Settings content up to `settings-content-max-width` 720px.

### Elevation

- Flat by default. Shadows appear only on things that float: `shadow-tooltip`, `shadow-popover` (date popups), `shadow-toast`, `shadow-dialog`. Dialog backdrops are `#0009`.
- Stacking: `z-tooltip` 10, `z-popup` 100, `z-popover` 200.

### States and motion

- Hover: `surface-2` fill on buttons and nav, `row-hover` on clickable rows, `accent` text on sortable headers and chevrons.
- Focus: a 2px solid `accent` outline with 1px offset on every input, select and button.
- Disabled: `opacity-disabled` (0.55), default cursor.
- Selected: `accent` fill with `accent-text` (preset, day, current page); in a segmented control, `surface-2` with an inset 1px `accent` ring.
- Motion is short and functional: 120ms ease on the widget collapse pill, 0.15s on switches. Under `prefers-reduced-motion` all transitions are off.

### Data visualisation

- Charts are flat: axes and split lines in `border`, labels and legends in `muted`, tooltips on `surface` with a `border`.
- Actual values are solid lines; forecasts continue them dashed in the same colour.
- Donut legends show each slice's percent share; token-slice tooltips add the known USD cost.
- Default chart height 280px.

### The widget

- Translucent (`surface` at 94%), 1px `border`, `radius-xl`. The version sits left of the dashboard button in a 22px top band.
- The drag handle, two rows of seven dots on a `surface-2` pill almost flush with the top edge, is the only drag spot.
- Collapsed, it docks to the right edge as a tab (Ring, Bar or Percentage) and snaps to 5% steps of the work-area height on release.

## Iconography

- Harness marks are bundled SVGs from each maker's own press or brand kit (Assets › Harnesses). Show them at 14–15px beside the harness name in headings, the widget and Settings. Session-list badges keep text labels only.
- The Codex mark is single-ink white: invert it on light grounds (`filter: invert(1)`), show it as is on dark.
- The tray template glyph doubles as the widget's dashboard button at 15px; invert it in dark theme.
- Other UI icons are simple 2px-stroke line glyphs at 16px (toolbar) or 20px (sidebar) in `currentColor`. No emoji.

## Composition

- The `AppMockup` card is a clickable reference of the whole app (Dashboard, Data, session detail, CSV export, Settings, the floating widget) built only from these tokens and components. Copy its composition and copy, not its sample data.

## Not synced

- Fonts: none to copy; the app uses system stacks.
- Values not tokenised: `color-mix()` tints (widget 94% surface, collapse pill +12% white, 23% accent range fill, 60% border divider) and the two dialog backdrops stay in `components/bundle.css`.
- Components are hand-written HTML renditions styled by `components/bundle.css` (the app is Svelte, so there is no reusable bundle). Charts and AppMockup load ECharts 5.5.1 from jsDelivr. Widget, CollapsedTab and HarnessTooltip inner layouts are approximated; ExportModal field names are illustrative.
- Not carried: `icon.icns` and `icon.ico` (formats the asset store does not take).
