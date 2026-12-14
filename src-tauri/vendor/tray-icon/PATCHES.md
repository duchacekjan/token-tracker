# Local patch

This is the crates.io `tray-icon` 0.25.1 source with the macOS popup fix from
[tauri-apps/tray-icon#318](https://github.com/tauri-apps/tray-icon/pull/318)
(commit `8cd6dce`) adapted to this release. It uses `popUpStatusItemMenu` and
retains the menu before the modal call so menu actions can replace it safely.

For [issue #251](https://github.com/tauri-apps/tray-icon/issues/251), the
overlay covers the button’s local bounds and sends Rust click events as usual.
On secondary displays, anchor the popup below the clicked status item.
Switch a regular app to accessory mode during menu tracking, then restore
its original policy. A revealed menu bar can have the same visible frame
on a desktop and a fullscreen Space, so both use this path. On the primary
display forward the original event to the native status button.
Keep the #318 fallback for programmatic opens.

To verify, leave the dashboard visible on the primary display and put another
app in fullscreen on the secondary display. Reveal its menu bar, try both
mouse buttons and check that the menu is visible and selectable on that
display. Dismiss with Escape and check that the dashboard and Dock icon
remain available. Repeat with the dashboard closed in background mode.
A tracking notification alone cannot verify visibility on the active Space.
