# Banner

Inline messages above content (`.banner`) and centred empty or error states (`.state`).

Hand-written from `src/app.css:342-361`. Warn banner copy is illustrative.

## Use
- `.banner`: padding 8px 12px, `radius-lg`, 10px bottom margin. `.warn` = `warn` on `warn-bg`; `.error` = `danger` on `danger-bg`.
- `.state`: 40px 16px padding, centred `muted` text, for loading and empty views ("Loading sessions…", "No sessions found. Add extra directories in Settings if your logs live elsewhere.").
- `.state.error` for a failed load: "Failed to load sessions: {error}".
