# Local patch

This is the crates.io `tray-icon` 0.25.1 source with the macOS popup fix from
[tauri-apps/tray-icon#318](https://github.com/tauri-apps/tray-icon/pull/318)
(commit `8cd6dce`) adapted to this release. It uses `popUpStatusItemMenu` and
retains the menu before the modal call so menu actions can replace it safely.

When both mouse buttons open the same menu, attach it to `NSStatusItem.menu`
and hide the event overlay. AppKit receives the original click on the display
where it occurred. Token Tracker listens for menu actions and does not use raw
tray mouse events, which the hidden overlay no longer emits. Reapply this
choice on menu replacement, click policy changes and status item recreation.
Keep the #318 popup path for single-button policies and programmatic opens.
