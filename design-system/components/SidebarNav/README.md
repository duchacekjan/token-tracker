# SidebarNav

The fixed 52px icon rail that switches between Dashboard, Data and Settings.

Hand-written from `src/app.css:113-150` and `src/App.svelte` (icons copied).

## Use
- Rail: `sidebar-width`, `surface`, 1px `border` on the right, `space-2` padding and gap.
- Order: Dashboard, Data at the top; Settings (and the update button when an update exists) in `.sidebar-bottom`, pushed to the bottom.
- Buttons: `nav-button-size` squares, 20px icons stroked at 1.8 in `currentColor`, `muted`; active: `surface-2` fill and `text`. Always set `title` and `aria-label`; mark the current view with `aria-current="page"`.

## Attention dot

An 8px (`space-2`) dot in `info` sits at the top-right of a nav button, or at the right end of a Settings navigation link, to signal a pending action (activity hooks need reinstalling). It is decorative (`aria-hidden`); the control's accessible name or visually hidden text carries the meaning.
