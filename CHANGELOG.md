# Changelog

## 0.10.0

### Added

- Check for Updates item in the tray menu.
- Settings menu item and Dock visibility option.
- Widget loading indicator.
- App version shown in update settings.

### Changed

- Update check results open a dialog that closes with OK, Escape or a click outside, replacing the toast.
- Removed the update status panel.

### Fixed

- Widget progress bars aligned.
- Widget position restored on Retina displays.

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
