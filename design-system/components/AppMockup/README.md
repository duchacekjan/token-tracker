# AppMockup

A clickable mockup of the whole desktop app, built only from this system's tokens and component styles, with sample data.

Hand-written; composes SidebarNav, TextField, DateRange, SessionTable, Pagination, HarnessTooltip, SessionDetail, ExportModal, Charts, SettingsPanel, Dialog, Widget and CollapsedTab. All sessions, prices and quotas are invented.

## Try
- Sidebar: Dashboard, Data, Settings.
- Dashboard: date presets (billing-cycle presets switch the axis to Day 1..N), metric and pie dimension, expandable monthly rows, forecast drawn dashed.
- Data: source filter, live search, date presets, sortable headers, ▸ to show worker transcripts, row click opens detail (← Back returns), hover the footer total for the per-harness tooltip, pagination, Reload, Export CSV (counts update; a `;` delimiter flips decimal and BOM; invalid min cost disables Export).
- Settings: Theme switches Light/Dark live; widget switches and segmented controls change the floating widget; "Check for updates" opens the update dialog.
- Widget: drag the dotted handle (snaps to 5% steps on release), › collapses it to the edge tab, hover the tab ~150ms to peek, click it to expand.

## Use
Treat it as a reference for composition and copy, not production code.
