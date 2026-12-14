# Agent instructions

- Use Dirigent and Caveman.
- Commit each meaningful unit of work using Caveman Commit.
- Ask the user when requirements or design choices are unclear. Use Grilling for unresolved product decisions.
- For GitHub work, use the GitHub connector or MCP first for repository lookup, branch status and PR checks.
- For explicit PR creation, use the connector or MCP only when its create operation is known to complete headlessly. If it offers or returns an interactive form, treat that create path as unavailable in this harness. Check for an existing PR with the same head and base. If none exists, use authenticated `gh pr create` and verify the real PR URL. Finish only after a PR URL is verified. Do not leave a form for the user to submit.
- Use RustRover MCP when it is available.
- Run all browser tests in headless mode with Playwright. Before using Playwright MCP browser tools, verify that its browser is configured headless. If that cannot be verified, launch Playwright directly in headless mode.
- When addressing pull request findings, resolve all relevant unresolved conversations. For an irrelevant conversation, explain why in a reply and leave it unresolved. After fixing a finding, reply with how it was fixed, then mark its conversation resolved.
- Never bypass pull request rules unless the user specifically asks.
- Keep all documentation up to date, including README and AGENTS.md, whenever code, behavior, setup, or instructions change.
- The expanded widget and hover view show the app version to the left of the dashboard button. Keep this behavior documented in README.
- In hover view, the wide handle between the version and dashboard button has two rows of seven dots, sits almost flush with the top edge, and is the only drag spot on the widget. On macOS, hovering over it shows an open-hand cursor before a click, and its first press starts dragging even when the widget is inactive; other controls keep normal cursors. Preserve existing spacing and document this behavior in README.
- The docked widget moves continuously while dragged and snaps to the nearest 5% mark on release. Keep this drag behavior documented in README.
- On macOS, the tray menu opens when clicked on a secondary display with a fullscreen Space active there. This uses a local backport of [tray-icon PR #318](https://github.com/tauri-apps/tray-icon/pull/318); keep the compatibility documented in README.
- Dashboard shows charts and a monthly harness summary with its own date range. The summary shows six calendar months including current, newest first, from all loaded sessions regardless of Dashboard filter, with dash placeholders for empty months. Each harness uses its own optional billing cycle (Settings) for the **This billing cycle** and **Last billing cycle** presets, the summary's month rows and cycle-preset charts (Day 1..N, daily points, Bucket hidden). Month totals expand to per-harness actuals, compact token values with a space before `Tok`, `KTok`, `MTok` or `BTok`, and known USD cost, treating unpriced cost as zero. The donut legend shows percent share, and token-slice tooltips include known USD cost. Its cumulative token and estimated USD lines aggregate harnesses, with solid actuals and dashed forecasts based on up to four previous matching weekdays, rolling estimates forward. Selected date ranges include both endpoints. Data holds the session table and search, harness and date filters, reload and CSV export controls. Keep forecast and filter behavior documented in README.
- Bundle harness marks as SVGs in `src/lib/assets/harnesses/`, render them through `src/lib/components/HarnessIcon.svelte`, and record their sources in README.
- Keep Remote Display usable on phones in portrait and landscape. Cover touch pairing, settings and all three layouts in headless Playwright tests in `e2e/display.spec.ts`.

- Keep Remote Display off by default. Use the Settings switch for sharing and show QR and manual codes together for each invitation. Manual codes use two groups of four A–Z or 0–9 characters separated by a dash. On hostname lookup failure or timeout, show the selected IP fallback and its separate certificate and pairing requirements. Reject mismatched addresses. Only embed the standalone bundle from `dist/remote` in the LAN server. Keep its browser entry free of Tauri imports and external assets. Preserve the snapshot allowlist, same-origin pairing, desktop approval and revocation tests. Run `npm run build` before testing embedded assets. Record physical iPad results separately from Chromium checks in README.

## Design system

- `design-system/` is the source of truth for all UI: tokens in `design-system/tokens.json`, usage rules in `design-system/README.md`, component guidelines and reference previews in `design-system/components/<Component>/`, and the clickable reference `design-system/components/AppMockup/preview.html`. The published copy is https://claude.ai/artifact/EDMeAjJapZMJvX37drQtR5.
- Keep Settings selects, text fields and date triggers at the same `control-height`. Preserve switch and radio sizing.
- Strictly follow the design system for every UI change: use only its colour, type, spacing, radius, shadow and z-index tokens (as CSS custom properties from `src/app.css`), its component patterns, and its copy and number-formatting rules. Never add a hardcoded colour, size, radius or shadow that has no token.
- Any deviation needs the user's explicit approval before it is made. Record each approved deviation under "Approved deviations" in `design-system/DEVIATIONS.md` (date, what, where, why, who approved) in the same commit as the change. Unapproved deviations are not allowed.
- When an approved change alters the system itself (a new or changed token, component or rule), update `design-system/` in the same commit: `tokens.json`, `README.md`, and the affected component's `README.md` and `preview.html`. Keep `src/app.css` custom properties and `design-system/tokens.json` in sync.

## App versioning and pull requests

- Apply Semantic Versioning to the app version. Use major for incompatible changes, minor for backward-compatible features, and patch for backward-compatible fixes.
- Keep the version synchronized across `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and applicable lockfile entries.
- Write a changelog entry in the same commit as each version bump, describing the changes included in that version.
- The Release workflow runs on pushes to `main` and manual dispatch. Its version guard counts published and draft releases. Manual `force` bypasses the guard and reuses an existing release for uploads when found. The manual draft option applies to newly created releases. After a published release, the `prune` job keeps the 3 newest published, non-prerelease releases and deletes older ones, but never deletes the release GitHub marks as latest (it serves the updater's `latest.json`); git tags stay, and drafts and prereleases are never counted or deleted.
- A manual update check reports no update available when `latest.json` has no release for the current platform. Other update check failures remain visible as errors.
- Before opening a pull request, recommend the appropriate version bump, explain why, state the current and proposed versions, and ask the user to approve the bump or skip it. Wait for the user's choice. An explicit choice already given in the current task is sufficient.
- When approved, update all app version locations and applicable lockfile entries, then commit the version change before opening the pull request. When the user skips, continue with the current version.
