# Local patch

This is the crates.io `tray-icon` 0.25.1 source with the macOS popup fix from
[tauri-apps/tray-icon#318](https://github.com/tauri-apps/tray-icon/pull/318)
(commit `8cd6dce`) adapted to this release. It uses `popUpStatusItemMenu` and
retains the menu before the modal call so menu actions can replace it safely.
