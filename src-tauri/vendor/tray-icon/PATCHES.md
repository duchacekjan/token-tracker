# Local patch

This is the crates.io `tray-icon` 0.25.1 source with the macOS popup fix from
[tauri-apps/tray-icon#318](https://github.com/tauri-apps/tray-icon/pull/318)
(commit `8cd6dce`) adapted to this release. It uses `popUpStatusItemMenu` and
retains the menu before the modal call so menu actions can replace it safely.

For [issue #251](https://github.com/tauri-apps/tray-icon/issues/251), the
overlay covers the button’s local bounds and sends Rust click events as usual.
For enabled menu clicks, temporarily attach the menu to the status item and
forward the original mouseDown: or rightMouseDown: event to the parent
NSStatusBarButton. The overlay's superclass is NSView, so calling super
would rely on responder-chain forwarding. Let AppKit handle placement.
Keep the #318 fallback for programmatic opens.
