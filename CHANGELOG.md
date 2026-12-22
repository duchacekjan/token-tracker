# Changelog

## 1.10.2

### Changed

- Plugin files for Codex and Claude Code are static files in the repository and ship inside the app instead of being built at runtime. Both plugins show Reinstall needed once after updating.

### Fixed

- Codex Settings → Hooks shows a descriptive name for each Token Tracker hook instead of "Hook 1". Select Reinstall in Settings → Active session tracking after updating, then review hook trust in Codex.

## 1.10.1

### Fixed

- Installing, checking or removing the Codex activity plugin no longer fails with "codex CLI timed out" when Codex's remote plugin catalogue is slow to respond.

## 1.10.0

### Added

- Install Token Tracker activity plugins for Codex and Claude Code, with the app icon where supported.

### Changed

- Migrate existing Token Tracker hooks to plugins on Reinstall while preserving unrelated hooks.

### Fixed

- Prevent the macOS widget from jumping above the Dock while preserving screen-edge clamping.

## 1.9.0

### Added

- Rename paired Remote Display devices in desktop Settings. Names persist locally, and clearing a name restores the original label.
- Show active Codex and Claude sessions on Remote Display cards: project name, git branch (or session label and 6-character ID), state, and elapsed time. States are Running, Needs input, Background task and Out of usage.
- Ignore a session on Remote Display with a long press (or Enter, Space or ContextMenu on a focused row) and a confirmation dialog. Ignored sessions apply to all paired displays and can be restored in desktop Settings → Active session tracking.
- Add a harness carousel with vertical (portrait) and horizontal (landscape) navigation, position dots, wheel support and an autoscroll interval setting.
- Add native Codex and Claude activity hook installation, a Check hooks action and trust guides in desktop Settings. A blue dot on the Settings button and the Active session tracking item shows when hooks need reinstalling.
- Add `--info` and `--success` status colour tokens.

### Changed

- Align paired-device Revoke buttons to the right.
- Close Remote Display Settings by clicking or tapping outside the dialog.
- Open macOS tray menus on secondary fullscreen displays through the status item without changing activation policy during tracking.
- Hook rows in desktop Settings show Install when a hook is missing, and Reinstall plus a red trash button when it is installed.
- Show Remote Display harnesses in disabled colors after 5 minutes of desktop connection failure, zero Session and Weekly after 15 minutes, and show Offline usage after 60 minutes or immediate browser network loss.

### Fixed

- Resolve the session project name from the repository root, so it no longer changes when the agent works in a subfolder.
- Keep Active sessions visible with None when the display is stale or offline.

## 1.8.1

### Fixed

- Remote Display Table layout sizes rows to their contents instead of stretching to fill the screen.

## 1.8.0

### Added

- Share a read-only Remote Display on trusted Wi-Fi. Sharing is off by default. Pair by QR or one-time code, approve requests on desktop and revoke devices in Settings.
- Sharing pauses on unidentified networks and resumes only on a trusted router. Available on macOS and Windows.
- View live quotas, reset countdowns, token usage and estimated USD cost in Card, Table or Rings. Each display remembers its usage period, theme and harness order.
- Keep quota updates running while a display is connected, even when the desktop widget is hidden.
- Reload a paired display from **Reload from desktop** in its Settings, or let it reload automatically after a desktop or web update.

### Changed

- Remote Display uses unencrypted LAN HTTP by default and shows a warning about it. HTTPS is available only in source builds.
- On phones, quota cards are more compact and reset times sit beside quota percentages.
- Quota percentages turn dark yellow, orange or red by state in the display and the widget. New text colours stay readable in light and dark themes.
- The display footer shows the app version on the left and the update time on the right.
- Keep awake moved to display Settings.
- On compact screens, an amber reconnect icon replaces the offline dot.

### Fixed

- Quota cards no longer stretch to fill extra space.
- Remote Display pairs using only the trusted LAN IPv4 address and no longer advertises a local hostname.

## 1.7.0

### Added

- Add a dotted drag handle to the widget hover view.

### Changed

- Move the docked widget smoothly while dragging, then snap it to the nearest 5% mark on release.
- Limit dragging in the hover view to the handle.

### Fixed

- Report no update available when the update manifest has no release for the current platform.
- Fix the macOS tray menu opening on an external display with a fullscreen Space.

## 1.6.0

### Added

- Collapsed widget tab sticks to marks every 5% of the work area height, counted from the bottom. While dragging, the tab jumps from mark to mark, and the mark where it stops is kept.
- The collapsed tab keeps the same mark when it follows the pointer to another screen.

### Changed

- The version in the widget sits in a top band, centred between the top edge and the first harness heading.
- The floating widget can no longer be resized by dragging its edges. The peeked widget uses a grab cursor instead of a resize cursor.

## 1.5.0

### Added

- Show the app version to the left of the dashboard button in the expanded widget and the hover view.
- Add a Data page with the session table, search, harness and date filters, reload and CSV export.
- Add a Dashboard date filter. Selected ranges include both endpoints.
- Add a monthly harness summary with its own date range. It shows six calendar months including the current one, newest first, from all loaded sessions regardless of the Dashboard filter, with dash placeholders for empty months. Month totals expand to per-harness actuals and known USD cost (unpriced cost counts as zero).
- Show percent share in the donut legend and known USD cost in token-slice tooltips.
- Forecast cumulative token and estimated USD lines across harnesses: solid actuals, dashed forecasts based on up to four previous matching weekdays, rolling estimates forward.
- Add an optional per-harness billing cycle start date in Settings. It repeats monthly and clamps to the end of shorter months. When unset, the calendar month applies.
- Group the Dashboard monthly summary and the month bucket by billing-cycle month, named after the month the cycle starts in.
- Add Dashboard presets "This billing cycle" and "Last billing cycle". Each harness is filtered by its own cycle.
- In cycle presets, show the cumulative chart on a Day 1..N axis with a per-harness forecast to each cycle end. The Bucket selector is hidden there.
- Pick the billing cycle start date from a calendar date picker that matches the Dashboard date range calendar.

### Changed

- The Dashboard now defaults to "This billing cycle".
- Compact token values use a space before the unit (`Tok`, `KTok`, `MTok`, `BTok`).
- Rename the "Harnesses folders" Settings navigation group to "Harness". Each harness section shows its billing cycle at the top and its directories below a divider. The separate Billing cycles section is removed.
- Cap Settings content at 720px wide.
- Merge Appearance and Updates into a General section, placed first in the Settings navigation. The "Check for updates" button sits alone in its row.

### Fixed

- Handle future-dated sessions in charts.
- Validate billing cycle dates strictly in Settings.

## 1.4.0

### Added

- Detect Claude Desktop-only installs (Desktop app present, `claude` CLI not callable). The widget replaces the Refresh sign-in button with "Sign in to Claude Desktop" and Settings shows a Desktop-only note.
- On macOS, read Claude quotas from the Claude Desktop sign-in as a last-resort token source (Keychain "Claude Safe Storage"; one-time macOS access prompt). The token is cached so the prompt does not repeat on every refresh.
- On Windows, also read the Claude Desktop sign-in from Microsoft Store/MSIX data directories, accept more token shapes, and prefer non-expired tokens.
- Write a diagnostic log, `claude-quota.log` (no secrets), explaining why the Claude token could not be read.

### Changed

- On HTTP 401, Claude quota falls back to the next token source instead of stopping.

### Fixed

- The CLI lookup via the login shell is time-bounded and can no longer hang on shell daemons.

## 1.3.1

### Fixed

- Show the collapsed widget over fullscreen apps on macOS.
- Open Terminal for Claude sign-in when authentication needs refreshing on macOS.
- Restore the dashboard to its previous display after an update or when reopened from the widget or tray on macOS.

## 1.3.0

### Added

- Choose a system, light, or dark theme and check for updates from Settings.
- Open the dashboard from the widget and its hover view.

### Changed

- Show the dashboard on startup and show the widget when background mode is enabled.

## 1.2.0

### Added

- On Windows, use Claude Desktop's own sign-in for Claude quota as a last resort when no Claude Code credentials (`CLAUDE_CODE_OAUTH_TOKEN`, `%USERPROFILE%\.claude\.credentials.json`) are found. Reads and decrypts the token cache in `%APPDATA%\Claude\config.json` (DPAPI + AES-256-GCM). Microsoft Store installs are not covered.

## 1.1.2

### Fixed

- Wait for the previous macOS app process to exit before relaunching after an update, and skip relaunch after 60 seconds if it remains running.

## 1.1.1

### Fixed

- Restore Windows builds by making window geometry imports available on all platforms.

## 1.1.0

### Added

- Add a collapsible widget: an inset pill on the widget's left edge collapses it to a slim tab docked on the right screen edge at the same height.
- Show one stacked segment per harness in the collapsed tab, separated by dividers, in Ring (default), Bar, or Percentage style with Top to bottom, Bottom to top, or Upright orientation.
- Choose the collapsed value: Session (default) or Weekly, using the highest usage for multi-model harnesses and a muted icon with a dash when there is no data.
- Peek at the full widget by hovering the tab, flush to the screen edge, and use its pill to expand.
- Drag the tab or the peek along the screen edge; the collapsed state and position are remembered.
- Add a Follow active screen setting, on by default, that moves the widget to the screen under the mouse pointer at the same relative spot, with mixed-DPI handling on macOS.
- Restore Check for Updates… in the app menu.

### Fixed

- Keep a single Dock icon after an in-app update restart on macOS by removing tauri-plugin-process.
- Send the widget-shown event to the widget window only.

## 1.0.0

### Added

- Add token chip artwork for the app and tray icons.
- Show harness brand icons in the widget, session details, and grouped Settings navigation.

### Changed

- Let users select widget Bar and Donut visualizations with joined preview buttons.
- Keep existing quota values visible while the widget refreshes after startup.

## 0.11.0

### Added

- Add a date range picker with presets and two calendars, plus numbered session pagination.
- Add Settings section navigation, toggle switches, and native folder selection.
- Show a harness breakdown when hovering or focusing the Total row.

### Changed

- Move the app version to the window title and use consistent short harness names.
- Refine dashboard filter controls and add a Settings command to the tray menu.
- Require background mode for the floating widget and restore its previous visibility when re-enabled.

### Fixed

- Clarify the split between quota rings and animate widget loading and refresh indicators.
- Open the Dashboard view from the tray even when Settings or session details were previously shown.

## 0.10.0

### Added

- Read zstd-compressed Codex `.jsonl.zst` session files.
- Show widget harnesses that have credentials, with a Refresh button when quota is unavailable.
- Add a Claude sign-in Refresh button to the widget on Windows.

### Fixed

- Remove the rectangular window shadow behind the widget on Windows.
- Stop Vite's file watcher from crashing on rebuilt Tauri binaries.

## 0.9.0

### Added

- Add periodic update checks.

## 0.8.0

### Added

- Show the app version below the usage chart.

## 0.7.0

### Added

- Add signed automatic updates.
- Add sidebar navigation.

## 0.6.0

### Added

- Add a quota widget.
- Add menu bar mode.

## 0.5.1

## 0.5.0

### Added

- Add harness breakdown.
- Remember selected date ranges.

## 0.4.0

### Changed

- Improve charts and session details.

## 0.3.0

### Added

- Track Gemini CLI sessions from JSONL and legacy JSON logs, including model pricing, source filtering and configurable log directories.
- Track Antigravity transcripts, including per-step model attribution, pricing, source filtering and configurable log directories.
- Group Codex subagent sessions under their invoking session, including nested workers.
- Paginate the session table with selectable page sizes and persistent filtered totals.

### Changed

- Widen the time-series chart and remove the separate type chart.
- Simplify session table columns and display start times in 24-hour format.
- Normalize Antigravity model names by removing reasoning-effort suffixes.

### Fixed

- Skip malformed Gemini log lines, resolve project roots and deduplicate legacy and JSONL session copies.
- Deduplicate Antigravity steps, resolve quoted working directories and reparse when conversation database WAL files change.
- Show transcript badges using the session source and align the session table footer and paginator.

## 0.2.0

### Added

- Add dashboard foundation.
- Add Charts tab.
- Add shared filters.
- Add CSV export.

## 0.1.1

### Added

- Add app icon.
- Add macOS installer.

### Fixed

- Fix pricing for openai.* models.

## 0.1.0

### Added

- Add a Tauri app that tracks Claude Code and Codex token usage and cost.
