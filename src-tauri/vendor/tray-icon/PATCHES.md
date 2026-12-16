# Local patch

This is the crates.io `tray-icon` 0.25.1 source with the macOS popup fix from
[tauri-apps/tray-icon#318](https://github.com/tauri-apps/tray-icon/pull/318)
(commit `8cd6dce`) adapted to this release. It uses `popUpStatusItemMenu` and
retains the menu before the modal call so menu actions can replace it safely.

For [issue #251](https://github.com/tauri-apps/tray-icon/issues/251), the
overlay covers the button’s local bounds and sends Rust click events as usual.
On secondary displays, use `popUpStatusItemMenu` for either mouse button so
AppKit opens the menu in the clicked display’s active Space. Do not change
activation policy during menu tracking. On the primary display, forward the
original event to the native status button. Keep the #318 fallback for
programmatic opens.

Manual verification remains necessary. Leave the dashboard visible on the
primary display and put another app in fullscreen on the secondary display.
Reveal its menu bar, try both mouse buttons, and check that the menu is visible
and selectable on that display. Dismiss with Escape and check that the
dashboard and Dock icon remain available. Repeat with the dashboard closed in
background mode and verify the Dock icon stays hidden. A tracking notification
alone cannot verify visibility on the active Space.
