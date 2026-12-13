# SidebarNav

The fixed 52px icon rail that switches between Dashboard, Data and Settings.

Hand-written from `src/app.css:113-150` and `src/App.svelte` (icons copied).

## Use
- Rail: `sidebar-width`, `surface`, 1px `border` on the right, `space-2` padding and gap.
- Order: Dashboard, Data at the top; Settings (and the update button when an update exists) in `.sidebar-bottom`, pushed to the bottom.
- Buttons: `nav-button-size` squares, 20px icons stroked at 1.8 in `currentColor`, `muted`; active: `surface-2` fill and `text`. Always set `title` and `aria-label`; mark the current view with `aria-current="page"`.
