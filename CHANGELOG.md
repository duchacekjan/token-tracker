# Changelog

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
