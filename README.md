# Token Tracker

Token Tracker is a desktop app that reads session logs from Claude Code, OpenAI Codex CLI, Gemini CLI and Antigravity and shows token usage and estimated USD cost for each session.

It is built with Tauri v2 (Rust backend), Svelte 5 and TypeScript. The app reads log files. Parsed token data is kept in a local SQLite database.

## What it does

- **Data.** Lists sessions found in the log directories, with token totals and estimated cost. Claude Code worker transcripts are grouped under their parent session. Search, harness and date filters, reload and CSV export are available on this page.
- **Dashboard.** Shows charts and a monthly harness summary for its independent date range. Its billing cycle presets filter each harness by its own cycle. See [Charts](#charts).
- **Remote Display.** Open the read-only display on a phone or tablet. On narrow screens Card and Rings stack vertically, and Table places each harness and its usage above the Session and Weekly columns. Rotate the phone to use the extra width.
- **CSV export.** Writes the filtered sessions, transcripts or turns to a CSV file. See [CSV export](#csv-export).
- **Session detail.** Shows the token usage of one session, broken down by transcript.
- **Settings.** Dropdowns, text fields and date inputs share a 32px height. Adds extra log directories for Claude, Codex, Gemini or Antigravity, and sets an optional billing cycle start date per harness with a calendar date input. See **Billing cycle** under [Where logs are read from](#where-logs-are-read-from).
- **Pricing refresh.** Downloads current model prices and adds changes to the price history. See [Pricing](#pricing).

## Design system

The app's visual language lives in [`design-system/`](design-system/README.md): tokens (`tokens.json`, mirrored by the custom properties in `src/app.css`), usage rules, component guidelines with reference previews, and a clickable mockup of the whole app (`design-system/components/AppMockup/preview.html`). UI changes follow it strictly; approved deviations and known baseline gaps are recorded in [`design-system/DEVIATIONS.md`](design-system/DEVIATIONS.md).

## Remote Display

Remote Display serves a read-only web app from the desktop installer. Sharing starts off on first use and when upgrading from a version that did not save the switch. Use it only on a trusted private network. The desktop must stay running, but you can hide the widget and minimize to the tray. The display, its icons and its live connection work over the LAN without internet. Live provider requests still need desktop connectivity.

### Pair on a trusted LAN

**HTTP is unencrypted.** Anyone able to intercept the connection can read or alter display traffic or reuse a session cookie. Use only a trusted private network. Safari may label the address “Not Secure”.

1. In **Settings → Remote Display**, select the private Wi-Fi or Ethernet address and turn on **Enable sharing**. Check the network and router, then choose **Trust and share** on first use. Both QR and manual pairing use the selected IPv4 address, for example `http://192.168.1.5:8743`.
2. Choose **Pair a display**, scan the QR with iPad Camera and open the link in Safari. Allow local network access if prompted. The QR submits the invitation automatically. The iPad shows a waiting message. Verify the requesting IP and choose **Approve** or **Decline** in the same desktop dialog within one minute.
3. The code appears below the QR. In either view, the copy icon beside the code copies both groups including the dash. To see it above the address, choose **Pair manually**, open the displayed HTTP address and enter the code, for example `00AZ-12B3`. The eight boxes capitalize letters and advance as you type. Deleting moves back one box. Paste into any box to replace the entire code, with or without the dash. Select **Pair display** and approve on the desktop. For Home Screen use, install first and pair there if Safari and the installed app have separate storage.

If you previously paired through a local name or the old IP fallback, pair again with the displayed address and update any bookmarks or Home Screen shortcuts. To keep the address stable, reserve the desktop’s IP in the router’s DHCP settings.

The QR and code share one invitation and countdown. Switch views without resetting the timer. After expiration, choose **Regenerate** for a fresh invitation. Cancel or press Escape to invalidate it. It expires after one minute or five failed attempts. The first valid submission consumes both methods. Cancel, regenerate or decline to discard it. Never share the QR, code or invitation link. Verify the requesting IP and timing before approval. **Disconnect** removes this browser's session. **Revoke** on desktop removes a paired device and ends its stream. In desktop Settings, choose the pencil before a device label to rename it. Save or cancel the inline edit. Clearing the name restores the original IP and short ID label, which remains visible below a custom name. Revoke buttons stay right-aligned. Renames persist locally with the pairing. Clear custom names before downgrading to a build that predates device renaming, since older builds cannot read the renamed-device format. Turning off **Enable sharing** stops the server while retaining pairings. Token Tracker remembers the switch across restarts and resumes sharing only on a previously trusted network.

After a desktop update, a paired display automatically reloads on reconnect if the desktop version or bundled web interface changed. A suspended Home Screen app checks when it returns to the foreground. To fetch the current interface at any time, open **Settings → Reload from desktop**. If the desktop is unreachable, the current page stays open. Restarting the same build keeps the page open. Pairing and saved preferences stay intact at the same address. If the page was already open before automatic updates were introduced, close and reopen it once.

### Moving between networks

While sharing is enabled, the desktop checks network changes about every two seconds, even with Settings closed. Moving to an unfamiliar network pauses sharing. Approve each home or work network separately with **Trust and share**. Returning to a trusted network rebinds the listener to the current IP. A paired browser retries automatically at the same address. If the IP changes, open the new address and pair again. Pending invitations end on a network change.

Token Tracker stores the sharing switch and hashes of the router IPv4 and hardware address in `networks.json` in the display configuration directory. A DHCP change to your computer's IP does not affect trust. A router change can require approval again. Unidentified networks stay paused. Router identifiers can be spoofed, and networks sharing the same router identity are indistinguishable. Turn sharing off before joining an untrusted network. **Forget all and stop sharing** clears network approvals and keeps device pairings. Revoke devices separately.

### Display settings and privacy

In portrait, cards fit their contents up to half the available display height. In landscape, two cards sit side by side and can use the full available height. Active sessions stay inside their harness card, with Needs input first. Long lists scroll within the card. Each session row shows the project name as its main label. The status icon is green when running, blue (`--info`) with blue state text for a background task, and amber for needs input or out of usage. The session label sits on the left of the second row and a 6-character ID on the right. That ID is the first six characters of the hash that names the session's hook file, not the session ID, and it has no copy button. Press and hold a row for about half a second, with touch, pen or mouse and without moving more than about 10px, to open an **Ignore this session?** confirmation dialog naming the project and 6-character ID. Choose **Ignore** to hide it on all paired displays until restored in desktop Settings, or **Cancel**, Escape or a click outside to dismiss it. Rows are focusable, and Enter, Space or the ContextMenu key opens the same dialog. Rotation pauses while it is open. A short tap or any movement or scroll does nothing. The native long-press menu and text selection are suppressed. All display text is non-selectable except inputs, so pairing code entry and paste still work. The 6-character ID right-aligns with the elapsed time. With more than two harnesses, the carousel advances one card at a time and loops after the last pair. The dots on the right represent overlapping pairs, so four harnesses have three positions. Swipe vertically in portrait or horizontally in landscape, use the dots or navigate with the mouse wheel. Settings offers an autoscroll interval of 5s, 10s, 15s, 20s, 25s or 30s, defaulting to 10s. Rotation pauses during interaction and while Settings is open. On small screens, reset times appear beside the percentages. The dot beside Settings is green when connected with fresh data and amber when loading or showing stale data. When offline, the 20px amber reconnect arrows take the dot's place beside Settings. Screen readers announce the status. Home Screen and fullscreen modes leave extra room above the header for the system bar.

Open the gear to select Progress bar or Ring, theme, the **Usage period** select and harness order. Existing Table preferences migrate to Progress bar and Rings to Ring. The **Show active sessions** switch is on by default and is saved per browser. When no sessions are active, each fresh card shows **Active sessions · None**. The section is hidden only when the switch is off. When the display is stale or offline it stays visible with **None** and never lists stale sessions. The Autoscroll interval and Usage period selects share a width and match the action buttons’ height. **Refresh** reloads from the desktop without disconnecting, and **Disconnect** revokes the pairing. Both actions include icons. Click or tap outside Settings to close it. Clicks inside the dialog, including its empty spacing, keep it open. Drag a handle or use the arrow buttons. Preferences belong to this browser and origin. Quotas use the desktop widget's selection, thresholds and used/remaining mode. Quota percentages turn dark yellow, orange or red (dedicated text colours that stay readable in light and dark themes) at or above the warning, critical and blocked thresholds, matching their bar or ring and the desktop widget. Usage shows tokens consumed and known USD cost while values are available. Partial pricing is marked separately. An em dash means unavailable. Today, Monday–Sunday, calendar month and each harness's billing cycle use desktop local dates and session start times, independently of Dashboard filters. Billing defaults to calendar month and clamps the anchor to short months.

A connected stream keeps a shared desktop refresh running about once per minute. Updates include sanitized quota windows, reset times, refresh status, thresholds and per-harness aggregate usage with period bounds. The server excludes raw session records, paths, provider text, credentials, desktop commands and sign-in actions. Paired clients requesting activity data can also receive project basenames, session labels, hash IDs, states and start times. The desktop keeps device IP labels, optional custom names and hashed session tokens locally. The browser receives an HttpOnly, SameSite=Strict cookie valid for up to a year. Revocation cannot erase information already viewed or captured. Revoke devices before changing origins or retiring a desktop.

### Active session hooks

Remote Display shows active sessions under their harness card when supported hooks report them. Needs input appears first. Elapsed time uses compact days, hours and minutes such as `1d 2h 5m`. Claude's explicit rate-limit failure appears as **Out of usage**. On a live, fresh card, a Running session also appears as **Out of usage** when the harness's Session or Weekly quota reaches 100% used (or 0% remaining) and its reset is in the future or unknown. This is a harness-level inference. Transient rate limiting without a matching hook event or exhausted quota may go unreported. Running turns and reported subagents otherwise appear as Running or Background task. Background task remains after the foreground turn ends while a reported subagent is still active. Idle and completed sessions are hidden, and the list is replaced by **None** when the display becomes stale or offline. Only Codex and Claude Code hooks are supported. Sessions without hooks do not appear.

Open desktop **Settings → Active session tracking**. Select **Check plugins** to recheck installation, then **Install** for Codex or Claude Code. The matching client CLI must be available to the desktop app. The app creates a local marketplace under `~/.token-tracker/plugins/codex` or `~/.token-tracker/plugins/claude` and installs the plugin through that CLI. Codex plugin commands run with the remote plugin catalogue disabled for that call only, so a slow catalogue does not block installation, and your Codex config is not changed. The plugin includes the activity hooks and app icon metadata for Codex. Claude Code ignores the manifest icon at runtime. Plugin manifests, marketplace files and `hooks.json` are static files in `src-tauri/plugins/codex` and `src-tauri/plugins/claude`, embedded in the app at build time. Install and Reinstall write them under `~/.token-tracker/plugins/<client>` and fill in only `{{TOKEN_TRACKER_HELPER}}` with the helper's absolute path. The plugin icon is `src-tauri/icons/128x128.png`.

Existing direct Token Tracker hooks show **Reinstall needed**. Select **Reinstall** to migrate them after the plugin installs. Other hooks and settings are preserved. Installed plugins offer **Reinstall** and a red trash button to uninstall. Uninstall leaves the local marketplace and shared helper in place. A blue dot on Settings and its Active session tracking link indicates an outdated installation. The app checks at launch and every 30 seconds. After updating from an older version, both plugins show **Reinstall needed** until you select **Reinstall**.

Expand **Set hooks as trusted** for each harness. In Codex Desktop, open **Settings → Hooks** and review the Token Tracker plugin entries. Legacy entries appear under **From Config → User config**. Verify the executable is `token-tracker-hook` (or `token-tracker-hook.exe`) with argument `codex` before trusting and enabling it. In Codex CLI, use `/hooks` to review and trust matching entries. Each Codex plugin hook has a `Token Tracker: ...` status message, which Codex shows as the entry title with its number, for example **1 - Token Tracker: tool started**, and while the hook runs. After updating the plugin, Codex users should Reinstall and review hook trust again.

Claude Code does not require separate approval for each hook. In Desktop, start a local session in the Code tab and accept workspace trust only for folders you trust. In the CLI, use `/hooks` to inspect the executable with argument `claude`. Claude plugin hooks have no status message on purpose, so Claude Code does not show spinner text on every tool call.

Installed checks the plugin and helper. Trust and live execution require separate verification. Start a new turn and check the paired display for activity. Symbolic links in configuration paths are rejected.

For manual setup, merge the relevant example into your existing configuration.

- Codex uses `$CODEX_HOME/hooks.json`, defaulting to `~/.codex/hooks.json`. See the [Codex example](scripts/activity-hook-examples/codex.json) and [Codex hooks reference](https://developers.openai.com/codex/hooks/).
- Claude Code uses `~/.claude/settings.json` for user-level settings. See the [Claude example](scripts/activity-hook-examples/claude.json) and [Claude hooks reference](https://code.claude.com/docs/en/hooks).

Replace the placeholder with the absolute path to the native `token-tracker-hook` executable in `~/.token-tracker/bin` (`token-tracker-hook.exe` on Windows). The app installs this helper when you select Install. For development, `cargo build --manifest-path src-tauri/activity-hook/Cargo.toml` also builds a helper under `src-tauri/activity-hook/target/debug`. Review each event and preserve existing hooks when merging. The helper is bundled with the app and needs no Node.js runtime.

The bridge writes small state files under `~/.token-tracker/activity`. It does not store prompts or tool arguments. By default, the label is `Session`. Older state files with a `Session <hash>` label also display as `Session`. Set `TOKEN_TRACKER_ACTIVITY_TITLE` in the harness environment to supply a label. The project name is the folder name of the project root, so it does not change when the agent `cd`s into a subfolder. The bridge uses `CLAUDE_PROJECT_DIR` when set to an absolute path, otherwise the nearest ancestor of the working directory containing `.git` (a linked git worktree resolves to its main repository), otherwise the working directory basename. It also reads the current branch from the checkout's `HEAD` file (the linked worktree's own `HEAD` inside a worktree) and stores it as `branch`; a detached `HEAD` stores none. It reads the filesystem only, runs no git command and stores only the project name and branch. The web display shows the branch alone on the second row in place of the label and hash ID, truncating the start of a long branch so its end stays visible, and falls back to the label and hash ID when there is no branch. The Running icon uses the `--success` green token. Existing session files refresh on the next hook event. The bridge attempts to identify the host process from parent process metadata. If detection fails, set `TOKEN_TRACKER_ACTIVITY_PID` to the live host process ID in the harness environment. A process ID may change after restarting the harness. Multiple sessions can share a host process, so a live PID alone cannot confirm that a session is still active. A missed Stop or denied hook can leave a state visible until the next lifecycle hook or host exit. State files from dead processes are ignored. Hook coverage varies by client and version, so some waiting and background states may be unavailable. Background reporting tracks explicit SubagentStart and SubagentStop events. Other background jobs are not tracked.

**Ignored sessions:** Each activity in the snapshot includes a stable `id`, the SHA-256 hash that names its hook file. It is never the raw session ID. A paired client hides a session by confirming **Ignore** in the dialog opened by a long press (or Enter, Space or ContextMenu) on its row. The request is `POST /activities/ignore` with body `{"id":"<64 hex>"}`. It uses the same pairing and same-origin rules as `/snapshot`. It returns 204 on success, 400 for a malformed ID, and 401 or 403 otherwise. Ignored sessions are stored on the desktop in `<app_config_dir>/ignored-activities.json`, so they apply to all paired displays. The desktop omits them from snapshots and events and removes an ID once its hook file disappears. To show them again, open desktop **Settings → Active session tracking** and select **Restore ignored sessions**. The section shows the number of ignored sessions and disables the button when none are ignored.

**Privacy:** Project names, custom labels, states and start times are available to any paired client requesting `activities=1`, even if that client's UI switch is off. The switch stops that browser from requesting activity data. Default LAN HTTP is unencrypted. Use a trusted network and avoid sensitive labels. Remove the merged hooks to stop reporting and remove the local activity files after stopping the harness if desired.

### Optional HTTPS build

To use HTTPS, set `USE_HTTPS` to `true` in `src-tauri/src/remote.rs` and rebuild. There is no transport selector or automatic downgrade. HTTP and HTTPS keep separate pairings. Pair again after switching protocols and replace old bookmarks. If retiring an HTTPS build, remove its trusted profile from the iPad.

In HTTPS builds only, expand **Certificate setup**. Transfer only `TokenTracker.cer` over a trusted channel, verify its full SHA-256 fingerprint, install the profile in **Settings → General → VPN & Device Management** and enable trust in **General → About → Certificate Trust Settings**. Never bypass certificate warnings. Use the HTTPS URL for pairing. The HTTPS cookie also has the Secure flag.

The desktop creates a local root per origin, discards its signing key and stores the server private key in the origin's private app configuration directory. Keep that directory private and protect backups. Never transfer `identity.json`. On enable after 350 days the desktop generates a new identity before certificate expiry. Remove the old trust and repeat verification and installation. To remove trust, disable it in **Certificate Trust Settings**, then delete the profile in **VPN & Device Management**. Remove the Home Screen app and clear Safari site data to erase local preferences.

### Connection troubleshooting

- Allow inbound TCP 8743 on the desktop firewall for the trusted subnet only. Never forward the port. Both devices must be on the same subnet. Guest Wi-Fi, client isolation and VPNs can prevent connectivity. Allow local network access on macOS and permit the app on trusted private networks in Windows Firewall. Switching origins requires pairing again.
- If no verified router appears, check the selected adapter and IPv4 gateway. For HTTPS trust issues, check device clocks, IP address and fingerprint.
- The footer shows the desktop app version on the left and the snapshot time (`Updated …`) on the right, without quota labels. Choose whether percentages show remaining or used quota on desktop under **Settings → Widget → Show remaining instead of used**.
- After the first failed desktop connection, the display keeps the last snapshot across retries. At 5 minutes, harness text and quota indicators use disabled colors. At 15 minutes, Session and Weekly show 0% while reset countdowns and usage values remain visible. At 60 minutes, usage values show **Offline** and countdowns disappear. Browser network loss immediately shows this final state. A valid snapshot restores normal values. Revocation still clears private data immediately.
- After a connection failure, the display retries every two seconds while visible and every 30 seconds in the background. Returning to the page triggers a refresh. Tap the amber circular arrows beside the connection status to reconnect immediately. The gear opens display settings. **Keep awake** is always shown as a switch and requests Screen Wake Lock when available. The switch is disabled on insecure LAN HTTP origins or browsers without Wake Lock support, with an explanation below it. HTTPS or localhost is required for a secure context. If wake lock is unavailable, check Low Power Mode or adjust **Display & Brightness → Auto-Lock** temporarily and restore it afterward.

### Validation on a physical iPad

**Physical iPad:** Safari showed a blank page marked “Not Secure” with the previous HTTPS setup. HTTP pairing on iPad remains unverified. Automated tests cover HTTP, local TLS with a generated trust root, competing invitations, access checks, SSE revocation and Chromium layouts. They cannot establish Safari cookie sharing or iPadOS trust behavior.

For a reproducible test, run `TOKEN_TRACKER_DISPLAY_FIXTURE=1 npm run tauri dev` on a desktop with the development prerequisites. The debug display uses separate trust and pairing files and sends synthetic Claude data every five seconds. Follow the setup above. Record iPad model, iPadOS version, permission prompts and results for each step.

- Test QR in Safari, install, relaunch and check authentication. Separately install first, pair by code without Camera, and reopen both Safari and the installed app. Check portrait, landscape, larger text, screen coverage, wake lock and Auto-Lock.
- Disconnect internet while keeping Wi-Fi active. Test Wi-Fi loss, host sleep, resume, revocation, restart, pairing at a new IP after a DHCP change, an untrusted LAN and a return to a trusted LAN. For HTTPS builds, remove fixture trust afterward.
- Restart without the fixture flag and repeat pairing for live data. Compare every visible window against the expanded widget for two refreshes, hide the widget, minimize to tray and confirm two further updates. Upgrade the desktop while the display stays open. Verify automatic refresh at the same address, saved preferences and pairing. Repeat with the Home Screen app suspended and then resume it.

`npm run build` builds both frontends. `npm run build:display` regenerates only the standalone bundle under `dist/remote`. Tauri embeds it when compiling Rust. After changing display code during development, run `npm run build:display`. The Tauri dev watcher monitors `dist/remote` and rebuilds the desktop app to serve the new bundle. A session started before the watcher was configured needs a one-time restart to watch that folder.

## Harness icons

Settings has a collapsible “Harness” group in its navigation with Claude, Codex, Gemini and Antigravity icons. Bundled marks also appear in session detail and floating widget headings. Session-list badges, including expanded transcript rows, keep text labels only. Claude uses Anthropic's Clay Claude Spark from its [press kit](https://www.anthropic.com/press-kit). Codex uses a filled version of OpenAI's [Codex terminal-cloud mark](https://github.com/openai/mcp-extensions/blob/main/plugins/bits-and-bolts/assets/keycap-legends/codex.svg). Gemini CLI uses its [official brand-kit icon](https://geminicli.com/brand-kit/), and Antigravity uses its [official press-kit icon](https://antigravity.google/press/).

Settings content is capped at 720px wide (`--settings-content-max-width`), so switches stay near their labels in wide windows.

## Prerequisites

- Rust stable, installed with [rustup](https://rustup.rs/).
- Node.js 20 or newer, with npm.
- Tauri v2 system dependencies for your OS. See https://v2.tauri.app/start/prerequisites/.

On Linux, the Tauri v2 prerequisites include these packages (Debian/Ubuntu names):

```sh
sudo apt install libwebkit2gtk-4.1-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev \
  librsvg2-dev build-essential libssl-dev pkg-config
```

## Development

```sh
npm install

npm run tauri dev     # run the desktop app in development mode
npm run dev           # browser preview with mock data (no Tauri backend)
npm run check         # svelte-check type checks
npm test              # vitest unit tests (filters, charts, CSV export)
cd src-tauri && cargo test

npm run tauri build   # build a release bundle for your platform
```

`npm run dev` starts Vite only. When the page is not running inside Tauri, the frontend uses mock data from `src/lib/mock.ts`.

### Testing signed updates locally

The checked-in updater public key is empty, so local builds cannot verify and install updates by default. To test updates, copy the value of the `TAURI_SIGNING_PUBLIC_KEY` GitHub repository variable and pass it as a Tauri configuration override. For example, in a POSIX shell, replace `<public-key>` below with the complete variable value:

```sh
npm run tauri dev -- --config '{"plugins":{"updater":{"pubkey":"<public-key>"}}}'
```

Use the same `--config` override with `npm run tauri build --` for a local bundle. The public key must match the private key used to sign the published update. A signed release must exist before an update can be installed. The release workflow injects the public key from `TAURI_SIGNING_PUBLIC_KEY` and requires the `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` repository secrets.

## Where logs are read from

**Claude Code**

- If `CLAUDE_CONFIG_DIR` is set and not empty, it can hold several comma-separated directories. For each one, the app reads `<dir>/projects`.
- Otherwise, the app reads `~/.config/claude/projects` and `~/.claude/projects`. On Windows these are `%USERPROFILE%\.config\claude\projects` and `%USERPROFILE%\.claude\projects`.
- Token data comes from Claude Code session files, so token usage logs need Claude Code on every OS. A Claude Desktop-only install has no such folder until Claude Code is run. Quota uses a separate credential lookup, described under **Claude sign-in** in the widget section.

**Codex CLI**

- If `CODEX_HOME` is set and not empty, the app reads `$CODEX_HOME/sessions` and `$CODEX_HOME/archived_sessions`.
- Otherwise, the app reads `~/.codex/sessions` and `~/.codex/archived_sessions`.
- Both plain `.jsonl` and zstd-compressed `.jsonl.zst` rollout files are read.

**Gemini CLI**

- If `GEMINI_CLI_HOME` is set and not empty, the app reads `$GEMINI_CLI_HOME/.gemini/tmp`. Otherwise, it reads `~/.gemini/tmp`.
- Session files are named `session-*.jsonl`, or legacy `session-*.json`, anywhere under that directory. No `chats` folder is required.

**Antigravity**

- The app reads `~/.gemini/antigravity` and `~/.gemini/antigravity-acp`.
- Only `brain/<id>/.system_generated/logs/transcript.jsonl` is read. The model comes from the `steps` table of `conversations/<id>.db` in the same root, opened read-only, so a model switch in the middle of a session is attributed per turn. The project comes from `conversations/<id>.meta`. Google does not document the database, so an Antigravity update may break it. The model then falls back to the `.meta` file.
- The trailing reasoning-effort suffix (`-minimal`, `-low`, `-medium`, `-high`) is dropped from the displayed model name, so `gemini-3.8-flash-medium` shows as `gemini-3.8-flash`.

**Widget visibility**

When **Keep running app in background** is on, a selected harness (Claude or Codex) appears in the floating widget whenever the app finds its credentials. If its quota is unavailable, the widget shows a **Refresh** button that retries the quota lookup. In Claude Desktop-only mode (see **Claude sign-in**), it shows **Sign in to Claude Desktop** instead.

The expanded widget and its hover view show the app version to the left of the dashboard button. Debug builds (`tauri dev`, `cargo build`) append `-dev` (for example `v1.8.1-dev`); release builds show the plain version. The same label appears in the dashboard window title (set natively and in the page head) and in the Remote Display footer, which reads it from a `display-version` meta tag the desktop injects into the served page and falls back to the bundled version without it. The widget window cannot be resized by dragging its edges; its size follows the content. The version sits in a top band, centred between the top edge and the first harness heading.

On startup, the widget shows a moving bar or ring segment matching its visualization setting until quota data loads. During refresh, it keeps showing the previous usage values and visuals until new data arrives. The startup loading animation continues even when reduced motion is enabled.

The tray's **Open Dashboard** command opens the Dashboard session list, even if Settings or session detail was last open.

The tray's **Settings…** command opens Settings directly. The app menu's **Settings…** command does too. The app menu (not the tray) also has **Check for Updates…**, which opens the dashboard and checks for an update right away. If the update manifest has no release for the current platform, the app reports that no update is available. Other update check failures are shown as errors.

After an in-app update on macOS, a detached helper waits for the old app process to exit before opening the updated app bundle, preventing a second Dock icon. It waits up to 60 seconds and skips the automatic relaunch if the old process is still running. Other platforms use the standard Tauri restart.

On macOS, the dashboard's display and position are saved while it is visible. They are restored after an in-app update and when reopening the dashboard from the widget or tray. If the saved display is unavailable, the system's current window placement is used.

When a harness has both session and weekly quotas, the widget shows them as two halves of one ring with a visible gap between them. A single quota uses a complete ring.

**Collapsed widget**

The collapse pill sits on the widget's left edge, half outside it. Click it to collapse the widget to a slim tab docked to the right edge of the screen, at the nearest mark to the widget's vertical position. Drag the tab up or down along the edge to move it. The tab moves continuously while dragging, then snaps on release to the nearest mark, spaced every 5% and counted from the bottom. On macOS, docked placement uses the screen bottom even when the Dock reserves space there. The tab stays clamped to the screen. On other platforms, marks use the work area height. The mark is stored as a share of that height, so the tab keeps the same mark when it follows the pointer to another screen. The widget window keeps a transparent strip of about 10 px on its left for the pill.

The tab stacks one segment per visible harness, separated by a thin divider. Settings sets the look under **Widget**:

- **Collapsed style.** **Ring** (default), **Bar** or **Percentage**.
- **Orientation.** Shown for **Percentage** only. **Top to bottom** and **Bottom to top** rotate the whole tab, so the icon sits below the number when it is flipped. **Upright** shows the number without a % sign.
- **Collapsed value.** **Session** (default) or **Weekly**. A harness with one window shows that window. A harness with several windows of the same kind shows the one with the highest usage. Values follow **Show remaining instead of used** and the threshold colours. A harness without data shows a muted icon and a dash.

Hover the tab and, after about 150 ms, the widget peeks out flush with the screen edge. It hides about 400 ms after the pointer leaves. While it peeks, the expand pill shows on its left edge, pointing away from the screen edge: click it (or focus it and press Enter or Space) to restore the widget to where it was. The header shows the app version on the left and dashboard button on the right, with a wide, two-row seven-dot drag handle between them, almost flush with the top edge. Only this handle starts a drag from the peeking widget; on macOS, its first press starts dragging even when the widget is inactive, and hovering over it shows an open-hand cursor before clicking. Other controls keep their normal cursors. Its existing spacing stays the same. Drag the tab or handle up or down to move the widget along the edge. Click the tab to expand it too.

The collapsed state and the tab position are remembered across restarts. The tray's **Toggle widget** command only shows or hides the widget and keeps its collapsed state.

**Follow active screen** is on by default. When it is on, the widget, expanded or collapsed, moves to the screen under the mouse pointer at the same relative spot. Turn it off in Settings to keep the widget on its current screen.

On macOS, the widget joins regular Spaces. On macOS 13 and later, it can also join other apps' fullscreen Spaces when eligible. On earlier macOS versions, it can accompany Token Tracker's own fullscreen window, but does not join other apps' fullscreen Spaces. The collapsed tab, peek and expanded widget share one window. On secondary displays with another app in a fullscreen Space, reveal the menu bar and click either button on the Token Tracker icon. The local backport of [tray-icon PR #318](https://github.com/tauri-apps/tray-icon/pull/318) opens the menu through the status item, without changing activation policy while it tracks. The Dock icon remains visible while the dashboard is open. With background mode enabled, the Dock icon is hidden when the dashboard is closed. Primary-display clicks continue to use the native status button, and the #318 fallback remains available for programmatic menu opens.

**Claude sign-in (macOS and Windows)**

The app looks up Claude's OAuth token in this order and uses the first one it finds:

1. The `CLAUDE_CODE_OAUTH_TOKEN` environment variable.
2. On macOS, the Keychain item `Claude Code-credentials`.
3. `~/.claude/.credentials.json` (`%USERPROFILE%\.claude\.credentials.json` on Windows), field `claudeAiOauth.accessToken`.
4. On macOS and Windows, as a last resort, Claude Desktop's token. The app reads the keys `oauth:tokenCacheV2` and then `oauth:tokenCache` from the Desktop `config.json`: `~/Library/Application Support/Claude/config.json` on macOS, or `%APPDATA%\Claude\config.json` on Windows. On macOS, it decrypts them with the Keychain item `Claude Safe Storage`. The first time, macOS asks you to allow Token Tracker to access that item. On Windows, it decrypts them with the key in `%APPDATA%\Claude\Local State` (`os_crypt.encrypted_key`, DPAPI for the current user, AES-256-GCM). Either way, it takes the first `accessToken` or `access_token` in the result. Claude Desktop's format is undocumented and may change with a Desktop update. If it does, this fallback finds nothing and Claude quota is not shown. This step runs only when no earlier step supplied a token. On Windows, it tries `%APPDATA%\Claude` first, then Microsoft Store or MSIX installs (`%LOCALAPPDATA%\Packages\<package with "claude" in its name>\LocalCache\Roaming\Claude`), until one yields a token. It prefers a token that has not expired and has the `user:profile` or `user:inference` scope; if all are expired it uses the newest. Newer Claude Desktop builds that use Chromium app-bound encryption (`v20` values, `os_crypt.app_bound_encrypted_key`) cannot be decrypted by other apps, so this step finds nothing for them.

If a token source is rejected with HTTP 401, the app tries the next source (Claude Desktop last, read only then) and shows the sign-in prompt only when all sources fail. Short, non-secret diagnostic lines (for example `desktop: ... prefix=v20 unsupported` or `usage: source=desktop status=401`) go to `claude-quota.log` in the app's local data folder (`%LOCALAPPDATA%\com.duchacekjan.tokentracker\logs\` on Windows, `~/Library/Application Support/com.duchacekjan.tokentracker/logs/` on macOS). The log never contains tokens, keys or passwords, repeats each line at most once per app run and is truncated above 256 KB.

On macOS and Windows, a Desktop-only install can show Claude quota through step 4. Token usage from session logs still needs Claude Code (see [Where logs are read from](#where-logs-are-read-from)).

When Claude's OAuth token needs authentication, the widget shows a **Refresh** button under Claude. It opens a terminal to run `claude auth login` (Terminal on macOS, Command Prompt on Windows). If Claude quota is unavailable for another reason, **Refresh** retries the quota lookup instead. The Desktop token (step 4) comes from Claude Desktop's own cache, and `claude auth login` does not update that cache. If it has expired, open Claude Desktop or sign in with Claude Code to refresh it.

**Claude Desktop only.** The app uses this mode when Claude Desktop is installed but the `claude` CLI cannot be run from a terminal. Claude Desktop is detected from `/Applications/Claude.app`, `~/Applications/Claude.app` or `~/Library/Application Support/Claude/config.json` on macOS, and from `%LOCALAPPDATA%\AnthropicClaude` or `%APPDATA%\Claude\config.json` or the Store/MSIX equivalent under `%LOCALAPPDATA%\Packages` on Windows. Linux does not detect Claude Desktop, so this mode does not apply there. The CLI is looked up on the `PATH` and common install paths: on macOS and Linux, `~/.local/bin/claude`, `~/.claude/local/claude`, `/opt/homebrew/bin/claude`, `/usr/local/bin/claude`, `~/.npm-global/bin/claude`, and a login shell's `command -v claude`. On Windows, `%USERPROFILE%\.local\bin\claude.exe` and `%APPDATA%\npm\claude.cmd`. The result is cached for about 5 minutes.

In this mode, the widget hides the **Refresh** button, because it runs `claude auth login`, which needs the CLI. It shows **Sign in to Claude Desktop** instead. Settings shows a note: Claude Desktop only, Claude Code CLI not found; quotas use the Claude Desktop sign-in; usage logs need Claude Code.

**Optional Antigravity quota widget**

With Antigravity CLI 1.1.11 or newer installed and signed in, click **Refresh** next to Antigravity in the widget. Token Tracker runs `agy -p "/usage" --output-format json` on demand. It runs only when clicked and does not start an agent turn. The running app caches the result for 15 minutes. Headless mode uses the CLI's cached sign-in, so sign in once with an interactive `agy` session first. See Google's [headless mode documentation](https://antigravity.google/docs/cli/headless/).

As an alternative quota source, Antigravity CLI can pass quota state to a custom status-line command. Configure `statusLine.command` in `~/.gemini/antigravity-cli/settings.json` to call the included Python 3 script. The CLI passes JSON on standard input when its state changes. The script writes a sanitized snapshot to `~/.gemini/antigravity-cli/token-tracker-quota.json` and does not read credentials. This quota snapshot is separate from the session logs described above.

Use the absolute script path, quoted so paths containing spaces work. Antigravity invokes this command and supplies its JSON payload on standard input:

```sh
python3 "/path with spaces/token-tracker/scripts/antigravity-quota-statusline.py"
```

Merge this `statusLine` object into `~/.gemini/antigravity-cli/settings.json`, replacing the example path with the quoted absolute path to your checkout:

```json
{
  "statusLine": {
    "type": "command",
    "command": "python3 \"/path with spaces/token-tracker/scripts/antigravity-quota-statusline.py\"",
    "stack_with_default": true
  }
}
```

If you already have a customized `statusLine`, integrate this invocation into its current command or a wrapper, retaining the existing output and behavior. Antigravity accepts one command and invokes it on CLI state updates. The bridge accepts percentage buckets with recognized session or weekly IDs, including optional reset times. Amount-only and unknown buckets are ignored. Snapshots older than 15 minutes are treated as unavailable. See Google's [status-line configuration and payload fields](https://antigravity.google/docs/cli/statusline/).

Only directories that exist are used. Each one is scanned recursively for files ending in `.jsonl` (case-insensitive), and Gemini CLI also takes `.json` files. Symbolic links are not followed. Claude Code worker transcripts are found by the same scan. See [Sessions and worker transcripts](#sessions-and-worker-transcripts).

**Extra directories**

Each harness has its own section in Settings, titled with the harness name. Under its **Directories** part, Settings lets you add more directories for Claude Code, Codex CLI, Gemini CLI or Antigravity. Extra directories are added to the default directories above. Each one is scanned as given, recursively. The app does not append `projects`, `sessions` or `chats`, so add the directory that contains the `.jsonl` files itself, for example:

- Claude Code: `/path/to/.claude/projects`
- Codex CLI: `/path/to/.codex/sessions`
- Gemini CLI: `/path/to/.gemini/tmp`
- Antigravity: `/path/to/.gemini/antigravity`

For any provider, enter a folder path manually or use **Browse** to select a folder and fill the path field. Click **Add** to save it.

Duplicate and missing paths are ignored.

Extra directories are stored in `settings.json` in the app config directory:

```json
{
  "extraClaudeDirs": ["/mnt/backup/claude/projects"],
  "extraCodexDirs": [],
  "extraGeminiDirs": [],
  "extraAntigravityDirs": []
}
```

If `settings.json` is missing or invalid, the app uses no extra directories.

**Billing cycle**

Each harness section in Settings starts with a **Billing cycle** part, above a divider and the **Directories** part. It has an optional start date for that harness. The cycle repeats monthly on that day of the month, forwards and backwards. A day past the end of a month becomes the last day of that month. An anchor of 31 gives 30 November, and 28 or 29 February. Unset means the calendar month.

A cycle is named after the month its start date falls in. With an anchor of the 9th, 9 October to 8 November is October, and 9 November starts November. The start day opens the new cycle.

The dates are stored in `settings.json` as `billingCycleStarts`, using `YYYY-MM-DD` strings. Invalid entries are dropped when the file is loaded:

```json
{
  "billingCycleStarts": { "claude": "2026-03-09", "codex": "2026-01-31" }
}
```

In Settings under **Widget**, you can show remaining quota instead of used quota, choose which harnesses appear, and choose **Bar** or **Donut** from the joined visualization buttons with previews. You can also set the collapsed tab's style, orientation, value and **Follow active screen** (see [Collapsed widget](#collapsed-widget)). Turn on **Keep running app in background** to use the floating widget. Turning it off hides the widget and disables the tray's **Toggle widget** command. Enabling it shows the widget. Use the dashboard button in the widget or its hover view to open the dashboard.

In Settings under **General**, choose a light, dark, or system theme, set the update check interval and check for updates manually. The dashboard opens when the app starts. In-page links jump to General, Widget, a harness section or Pricing.

**Reload and local database**

Reload runs the same scan as on load. It finds the log files, syncs them into the database, then builds the session list from the database.

The database is the file `token-tracker.sqlite` in the app data directory. It stores:

- per transcript file: path, source, session ID, project, worker label and agent type, file size, modification time, parser version, and whether the file was on disk at the last scan;
- per turn: timestamp, model, token counts and deduplication key.

It does not store costs. Costs are computed at read time from the price timeline (see [Pricing](#pricing)), so a price refresh also applies to sessions parsed earlier.

A file is parsed again only when its size or modification time differs from the stored values, or when the stored parser version differs from `PARSER_VERSION` in `src-tauri/src/db.rs`. For a transcript in a `subagents` folder, the sibling `.meta.json` size and modification time are compared too. Otherwise its stored turns are used. A path that is not valid UTF-8 cannot be stored, so it is skipped and counted as failed. If parsing fails, the stored data for that file is kept and the file is retried on the next scan.

When a stored file is no longer on disk, for example because Claude Code deleted an old transcript, its data is kept and marked deleted. Its session shows a `log deleted` badge. If the file comes back, it is marked present again. A file that is still on disk but no longer in the scan, for example after its extra directory is removed in Settings, is kept and stays listed.

Session detail uses the groups from the last scan. If the session is not among them, the app runs a scan and looks again.

If the database file cannot be opened, the app handles the failure by its cause.

- **Schema from a newer app version.** The database `user_version` is higher than this build supports. The file is left untouched. The app uses a temporary in-memory database, so nothing is saved, and a warning tells the user to update the app.
- **Other open failures**, for example `file is not a database` or a migration error. The app renames the file to `token-tracker.sqlite.broken-<YYYYMMDD-HHMMSS>` in the same folder. Its `-wal` and `-shm` siblings are renamed the same way. Nothing is deleted. The app then creates a new database, refills it from the logs, and shows a warning banner that explains this. History of logs that were already deleted remains only in the renamed file. If the old file cannot be renamed, or no new database can be created, the app uses an in-memory database and the banner says that persistence is off. Data in that database is lost on exit.

No integrity check runs at startup, so damage deeper in the file surfaces later as a load error in the UI.

## How tokens are counted

**Claude Code** (`src-tauri/src/parsers/claude.rs`)

- Reads `assistant` entries that have `message.usage` and `message.model`. Entries with the model `<synthetic>` are skipped.
- Counts `input_tokens`, `output_tokens`, `cache_creation_input_tokens` and `cache_read_input_tokens`.
- Entries that repeat the same response are merged. The key is `message.id` plus `requestId`. Within one file, the last entry's usage is kept, at the position of the first entry.
- Across Claude Code transcripts, main and worker, a turn whose key already appeared in an earlier transcript is dropped, so the copy in the oldest transcript is kept. Transcripts are ordered by their first turn timestamp, oldest first. Transcripts with no timestamp come first, and ties are ordered by file path. Turns without a key are kept. Transcripts left with no turns are removed.
- Turn-level deduplication across sessions applies to Claude Code only. Codex CLI and Gemini CLI keep one transcript per session ID (see below).
- The session ID is the first `sessionId` in the file, or the file name if there is none. The project is the first `cwd`. Claude worker transcripts are grouped with their parent by session ID (see below).

**Codex CLI** (`src-tauri/src/parsers/codex.rs`)

- Reads `token_count` events. Uses `last_token_usage` when present. Otherwise, uses the difference from the previous `total_token_usage`. Repeated identical totals are skipped.
- OpenAI's `input_tokens` includes cached input. The app counts `input` as input minus cached input, and counts the cached part as cache read.
- `output_tokens` already includes reasoning tokens. Reasoning is reported separately and is not added again to output or cost.
- The model comes from the latest `turn_context`, then from `session_meta`, then is `unknown`.
- The session ID comes from `session_meta`. If that is missing, it comes from the UUID at the end of the file name, or else the file name.
- Codex moves rollouts from `sessions/` to `archived_sessions/`, so one session ID can have two copies. One transcript is kept per session ID. The order is: the file still on disk over a log-deleted one, then more turns, then a later last turn, then the smaller file path. The other copy is dropped.
- Codex subagents are detected from `source.subagent.thread_spawn` or `thread_source: "subagent"`. Their `parent_thread_id` links them to the session that invoked them, and `agent_role` supplies the worker label and type. Nested workers stay under the top-level invoking session, while each worker retains its direct parent link. If a parent log is missing, its workers remain visible in a group keyed by that parent ID.

**Gemini CLI** (`src-tauri/src/parsers/gemini.rs`)

- Reads the `gemini` messages that have a `tokens` object. Lines are applied in file order. A line with an `id` replaces the message with that ID, or is added if the ID is new. `$set` replaces the message list or metadata. `$patch` with `removeIds` removes messages. `$rewindTo` drops the messages from that ID on. An unknown ID clears all messages. Lines that are not valid JSON are skipped.
- Legacy `.json` files hold one object with a `messages` array. They are read the same way. A `.json` and a `.jsonl` file with the same session ID are counted once, as for Codex.
- Input is `input` minus `cached`, plus `tool`. Cache read is `cached`. Output is `output` plus `thoughts`, and `thoughts` is also reported as reasoning.
- The session ID is `sessionId`, or the file name without its extension if that is empty. The project is the text of `.project_root` in the `<project>` folder above `chats/`, or else `projectHash`.

**Antigravity** (`src-tauri/src/parsers/antigravity.rs`)

- Reads `PLANNER_RESPONSE` lines. Input is `input_tokens`, cache read is `cache_read_tokens`, and output is `output_tokens`. Cache creation and reasoning are zero.
- Lines with the same `step_index` are merged. The last line's usage is kept, at the position of the first line. A later line with no token fields keeps the earlier usage. Lines without a step index are each kept.
- The session ID is the `<id>` folder name. The model is read per step from the `steps` table of `conversations/<id>.db` (SQLite, read-only). If that fails, it is `model_id` from the `.meta` file, or `unknown`. Changes to `.meta`, `.db` or `.db-wal` trigger a reparse. The project is `cwd` from the `.meta` file, or else the first tool call's `Cwd` argument. A JSON-quoted `Cwd` is unquoted.

## Sessions and worker transcripts

Claude Code runs subagents as separate transcripts. They are stored as `agent-<id>.jsonl` in a `subagents` folder under a folder named after the session ID, with a sibling `agent-<id>.meta.json`.

- **Worker detection.** A transcript is a worker when it lives in a `subagents` directory, or when its entries have `agentId` and the first entry with an `isSidechain` field has `isSidechain` set to `true`. Inline sidechain turns in a main transcript do not make it a worker; they stay in the main transcript. The label and agent type come from the sibling `.meta.json` fields `description` and `agentType`. A missing or invalid meta file leaves both empty.
- **Grouping.** Claude transcripts with the same source and session ID form one session. Within it, the main transcript comes first, then workers by first turn timestamp (no timestamp last), then by file path. Codex groups subagent transcripts under their top-level invoking session using parent IDs. A session can consist of worker transcripts only. Its file path is that of its first transcript.
- **Session list.** One row per session. Tokens, turns and cost are summed over its transcripts. Models are the union. Start is the earliest turn and end is the latest. A `+N workers` badge shows the worker count. The chevron expands one row per transcript, with its label, agent type, models, time range, tokens and cost. Search matches the label, agent ID and agent type of worker transcripts. The `Main` label is not searched. A session shows `log deleted` only when all its transcripts are deleted. Each transcript row shows its own badge. The dashboard window title includes the app version, with `-dev` in debug builds. Hover or focus the Total row to see each harness's share, token total and cost. The full-width pagination bar shows the visible row range, lets you choose rows per page, and provides first, previous, numbered, next and last page controls. On narrow screens, the controls fit on one row.
- **Session detail.** The Transcripts table lists each transcript with its turns, tokens, cost and share of the session cost. The File card shows the main transcript path and the worker count. The Turns table has a Transcript column. When the session has more than one transcript, a filter shows the turns of one transcript. Turns are sorted by time, with turns that have no timestamp last.

## Filters

The Data page has search, harness and date filters, plus reload and CSV export controls. The Dashboard has its own date range picker. Its date selection is remembered independently from the Data page filters.

- **Source.** All sources, or only Claude, Codex, Gemini or Antigravity.
- **Search.** Matches the project, session ID, model, and the label, agent ID and agent type of worker transcripts. See [Sessions and worker transcripts](#sessions-and-worker-transcripts).
- **Date range.** Open the date-range input to show a preset sidebar and two month calendars. Choose a preset to apply it immediately. Choose **Custom** to enable the calendars, select a start and end date, then click **Apply**. **Cancel** leaves the previous range unchanged. **All dates** clears the range. Weeks run Monday through Sunday. Dates use local time and both ends are inclusive. A session is kept when its start time falls on a day within the range; sessions without a start time are excluded when a range is active. The selection is remembered when the app is reopened, and relative ranges move with the calendar.
- **Billing cycle presets.** The Dashboard also offers **This billing cycle** and **Last billing cycle**. Each harness is filtered by its own cycle (see **Billing cycle** under [Where logs are read from](#where-logs-are-read-from)). The picker highlights the span from the earliest start to the latest end across harnesses. The Dashboard defaults to **This billing cycle** when no range is stored, and does not use the Data page range. The Data page offers calendar presets only.

On Data, the count next to the **Reload** and **Export CSV** icon buttons shows how many sessions match, out of the total. Reload runs the scan again. Export CSV opens the export dialog. See [CSV export](#csv-export).

## Charts

The Dashboard draws sessions within its selected date range. With a billing cycle preset, each harness is filtered by its own cycle. Sessions with no start time are not drawn, and the controls note how many were skipped.

The controls are:

- **Bucket.** Day, week or month. Weeks start on Monday. The chart keeps a point at the actual-to-forecast split, even when it falls inside a week or month. The month bucket groups by billing cycle month when cycles are set, and by calendar month otherwise. The control is hidden for billing cycle presets, which always show daily points.
- **Metric.** Tokens or USD. Tokens is input + output + cache creation + cache read. Reasoning is not added, because Codex reports it inside output tokens. USD is the estimated cost from [Pricing](#pricing). Sessions without a price count as zero.
- **Pie by.** Harness, model or project.
- **Main chart.** Shows cumulative tokens and estimated USD across harnesses. Solid lines show actuals, and dashed lines show forecasts. With a billing cycle preset, the x-axis is **Day 1** to **Day N**, where N is the longest cycle among harnesses that have sessions.

The chart grid places the main timeline across both columns. The breakdown pie and monthly summary appear side by side below it. The grid uses one column on screens narrower than 900px.

The cards are:

- **Cumulative usage.** The chart starts at the selected range's first day. **All dates** starts at the earliest logged session and runs through today, or the latest future-dated session. Selected date ranges include both endpoints. The chart plots two running totals across harnesses: tokens and estimated USD, on separate axes. Solid lines show actual totals. Dashed lines show forecasts. Forecasts average up to four previous matching weekdays, using earlier predictions as samples for later estimates. When no matching weekdays are available, they use available daily history from the prior 28 days. Choose day, week or month to control displayed points. With **This billing cycle** or **Last billing cycle**, each harness accumulates from the start of its own cycle, and its forecast runs to the end of that cycle, using the same rule per harness. Shorter cycles keep their last value. Points stay actual until a harness's day is after today, and these presets always show daily points.
- **Breakdown.** A donut of the selected metric, split by the chosen dimension. Legend entries show each slice's percentage share. When showing tokens, a slice tooltip also includes its known USD cost. When showing USD, the slice value is already the cost. The donut card stays at its natural height instead of stretching to match the monthly table.
- **Monthly harness summary.** Shows total and expandable per-harness actual tokens and cost for the current calendar month and previous five months, newest first. It uses all loaded sessions regardless of the Dashboard date range. Each session is placed in its harness's billing cycle month, which is the calendar month when no cycle is set. The newest row can be empty for a harness whose current cycle began in the previous calendar month. Compact token values have a space before `Tok`, `KTok`, `MTok` or `BTok`, for example `709 MTok`. Unpriced cost counts as zero. Months with no sessions show `—` placeholders.

Breakdowns by model need the turns of each session. When selected, the app loads the turns of shown sessions in batches of 100. The card shows `Loading turns…` until this finishes, or the error if it fails.

## Versioning and releases

The app follows Semantic Versioning. Increment the major version for incompatible changes, the minor version for backward-compatible features, and the patch version for backward-compatible fixes. Keep the app version synchronized in `package.json`, `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`, along with any applicable lockfile entries.

Before opening a pull request, the contributor should recommend a version bump with its reason and proposed version, then ask the user to choose that bump or skip it. Wait for the choice. If approved, update all app version locations and applicable lockfile entries, then commit the version change before opening the pull request. If the user explicitly skips the bump, continue with the current version.

The GitHub Actions Release workflow runs on pushes to `main` and manual dispatch. It uses the Tauri app version for the `v<version>` tag. Normal runs build only when no GitHub release exists for that tag. Published and draft releases both count, so an existing release skips the build. Releases triggered by a push to `main` are published. Manual runs retain the **Create the GitHub release as a draft** option, enabled by default for new releases. The manual **Force** option bypasses the existing-release check and builds for that version. When the workflow finds an existing release, it uploads the build assets to that release.

New releases use the `CHANGELOG.md` section whose heading matches the app version (`## <version>`) as their release notes, without the heading. If that section is missing or empty, the workflow fails before building. Forced uploads to an existing release leave its notes on GitHub unchanged.

After a new release is published, a `prune` job keeps the 3 newest published, non-prerelease releases and deletes older ones. The release marked as latest is never deleted, even when it falls outside the 3 newest, because the updater reads its `latest.json`. Git tags are kept, and drafts and prereleases are neither counted nor deleted. Builds skipped by the version guard do not prune.

## CSV export

Export CSV opens a dialog. It starts with the current filter bar values. Changing them in the dialog does not change the main view.

**Sessions**

- **Sources, From, To and Search.** Same meaning as in the filter bar.
- **Models and Projects.** Keep all (the default) or only the ticked values. A project with no `cwd` is listed as `(unknown)`.
- **Include workers.** Off keeps only main transcripts. Session totals are then summed from the main transcripts only.
- **Only priced.** Keeps rows that have a cost.
- **Min cost USD.** Keeps rows with a cost at or above this value. A comma or a point is accepted as the decimal separator. Rows without a cost are left out. An invalid value disables Export.

**Level**

- **Session.** One row per session.
- **Transcript.** One row per transcript, main and worker.
- **Turn.** One row per turn. Before writing, the app loads the turns of the selected sessions. The count shown is an estimate from the session summaries, so it does not apply the model, only-priced or min cost filters.

**Fields**

Each level has its own fields. The Defaults, All and None buttons change the selection. Field names are the CSV column headers.

- **Session.** Default: `source`, `session_id`, `project`, `models`, `started_at`, `ended_at`, `worker_count`, `turn_count`, `input`, `output`, `cache_creation`, `cache_read`, `reasoning`, `total_tokens`, `cost_usd`, `cost_status`. Optional: `project_name`, `duration_sec`, `transcript_count`, `unpriced_models`, `log_deleted`, `file_path`.
- **Transcript.** Default: `source`, `session_id`, `project`, `role`, `agent_label`, `agent_type`, `models`, `started_at`, `ended_at`, `turn_count`, `input`, `output`, `cache_creation`, `cache_read`, `reasoning`, `total_tokens`, `cost_usd`. Optional: `transcript_index`, `agent_id`, `duration_sec`, `cost_status`, `unpriced_models`, `log_deleted`, `file_path`.
- **Turn.** Default: `source`, `session_id`, `project`, `role`, `agent_label`, `timestamp`, `model`, `input`, `output`, `cache_creation`, `cache_read`, `reasoning`, `total_tokens`, `cost_usd`. Optional: `transcript_index`, `priced`.

`role` is `main` or `worker`. `cost_status` is `priced`, `partial` or `unpriced`, as in the session list.

**Format**

- **Delimiter.** Comma (default) or semicolon.
- **Decimal.** `.` or `,`. By default it follows the delimiter: `.` with a comma, `,` with a semicolon. If the decimal separator equals the delimiter, numbers with decimals are quoted, and the dialog shows a warning.
- **UTF-8 BOM.** Off by default with a comma, on by default with a semicolon. The BOM can be switched either way.

**File contents**

- The first line is the header. Every line, including the last, ends with CRLF.
- Quoting follows RFC 4180. A cell that contains the delimiter, a double quote, CR or LF is wrapped in double quotes, and each double quote inside it is doubled.
- Timestamps are ISO 8601 in UTC, for example `2026-11-26T09:30:00.000Z`.
- A missing value is an empty cell. Whole numbers are written as they are. Other numbers keep up to 10 decimal places, without trailing zeros.
- Text cells that start with `=`, `+`, `-`, `@`, tab or CR get a leading apostrophe, so a spreadsheet does not run them as formulas. The header and numeric cells are not changed.

**Saving**

- The app opens a native save dialog from Rust. The default name is `token-tracker-<level>-<YYYYMMDD>.csv`, and the dialog offers CSV files.
- If the chosen name does not end in `.csv`, `.csv` is appended. For example, `report.txt` is saved as `report.txt.csv`.
- The file is written to a temporary file in the same folder and then renamed over the target.
- Cancelling the save dialog writes nothing, and the export dialog stays open. The export dialog closes after a successful save.
- In browser preview (`npm run dev`), there is no native dialog. The browser downloads the file under the default name.

## Pricing

Each turn, including Gemini CLI and Antigravity turns, is priced at the LiteLLM rate that was valid at the turn's timestamp. Rates come from LiteLLM's [`model_prices_and_context_window.json`](https://github.com/BerriAI/litellm), using the same bundled history and Refresh prices flow for every supported harness.

**Price timeline**

Each model has a timeline of price entries. An entry has a `from` date and is valid until the next entry starts.

- The bundled timeline is `src-tauri/resources/price_history.json`. It is built from the git history of LiteLLM's price file. A `from` date is the date of the LiteLLM commit that first had that price. This can lag the vendor's actual price change or model release.
- Refresh prices adds entries to a local timeline. At startup, the local timeline is merged with the bundled one.
- When merging, consecutive entries with the same price are collapsed into one.
- Only these model families are kept: `claude-`, `gpt-5`, `gpt-4.1`, `gpt-4o`, `o1`, `o3`, `o4-mini`, `codex-`, `gpt-6`, `gemini-`. LiteLLM keys that contain `/` are skipped.
- Entries without both an input and an output price are ignored. A missing cache-write or cache-read price uses the input price.

**Which price a turn gets**

- The latest entry whose `from` is on or before the turn's timestamp.
- A turn before the model's first entry uses the first entry.
- A turn with no timestamp uses the latest entry.

**Model name matching** is case-insensitive. The app tries these names in order and uses the first one that has a timeline:

1. The exact name.
2. The name without trailing tags such as `[1m]`.
3. The name without a trailing `-YYYYMMDD` date.
4. The name without a trailing effort suffix (`-minimal`, `-low`, `-medium` or `-high`), tried after the date is removed. Only for `gemini-` models.

There is no other matching. A model that matches none of these is unpriced and shows `—`. Gemini models receive prices when their model names match a bundled or refreshed `gemini-` entry. Unknown or unmatched model names remain unpriced.

**Refresh prices**

- Downloads the current LiteLLM price file from GitHub (20-second timeout). Startup does not download anything.
- For each tracked model that is new, or whose price differs from its latest entry, adds one entry dated with the refresh time.
- Saves the result to `price_history_local.json` in the app cache directory, using a temp file and a rename, and uses it right away. If the save fails, the new prices are still used and the error is reported in the pricing status.
- A corrupt `price_history_local.json` is replaced on refresh. At startup, a corrupt file is ignored, the bundled timeline is used, and the error is reported.
- The pricing status is `online` after a refresh, `cache` when the local file was loaded at startup, and `bundled` otherwise.

**Caveats**

- **Refresh dates.** A price added by Refresh prices gets `from` set to the refresh time, not the date the vendor changed the price. Turns between an actual price change and the next refresh are priced at the old rate. The same applies until an app release regenerates the bundled history.
- **Corrupt local file.** A corrupt `price_history_local.json` is ignored at startup. The bundled timeline is used and the error is shown in the pricing status. The next refresh replaces the file, so earlier local entries are lost.
- **Weekly sampling.** The bundled timeline samples LiteLLM weekly and bisects changes to the exact commit. A price that changes and reverts within one week can be missed.

**Regenerate the bundled timeline** (maintainers)

1. Make a blobless clone of LiteLLM. The clone keeps the full commit history and fetches file contents as needed:

   ```sh
   git clone --filter=blob:none https://github.com/BerriAI/litellm /path/to/litellm
   ```

2. From the project root, run:

   ```sh
   npm run prices:history -- --repo /path/to/litellm --out src-tauri/resources/price_history.json
   ```

   The script follows the price file through its past paths (`git log --follow`), samples one commit per week, and bisects where tracked prices change. Each `from` is therefore the first commit with the new price.

3. Rebuild the app. The file is compiled in with `include_str!`.

**Cost formula**

```
cost = input × input price
     + output × output price
     + cache creation × cache-write price
     + cache read × cache-read price
```

Each turn is priced separately, using the price for its timestamp. Prices are flat per token. Tiered long-context prices are not applied, including for Gemini models.

**Session and total costs**

- A session's cost is the sum of its priced turns across all its transcripts. If no turn has a price, the cost shows `—` and the session is fully unpriced.
- If some turns have a price, the cost is shown with a `partial` badge. The badge tooltip names the unpriced models.
- The footer total sums the sessions that match the current filters (source, search and dates). Fully unpriced sessions are excluded. Partially priced sessions add only their priced turns.
- The footer shows a badge such as `+2 unpriced, 1 partial` when any session is unpriced or partial. Its tooltip explains both counts.

**Costs are estimates.** They use API list prices. Subscription plans are not billed per token, so the totals will not match a subscription bill. Models without a price show `—`.

## Project layout

```
.
├── design-system/                design system: tokens, usage rules, component guidelines and previews, deviations
├── LICENSE
├── package.json
├── scripts/
│   └── build-price-history.mjs   rebuilds the bundled price timeline
├── src/                          Svelte 5 frontend
│   ├── App.svelte                page navigation, filter state, export dialog
│   └── lib/
│       ├── api.ts                Tauri calls, with browser fallbacks
│       ├── filters.ts            search and local-time date range
│       ├── charts/               time buckets, forecasts, monthly summaries, ECharts theme
│       ├── components/           tabs, filter bar, export dialog, session detail, floating widget (Widget.svelte, CollapsedTab.svelte), settings
│       ├── widgetQuota.ts        widget quota amount, colour and collapsed window selection
│       └── export/               CSV fields, row builder, quoting
└── src-tauri/
    ├── Cargo.toml
    ├── tauri.conf.json
    ├── resources/
    │   └── price_history.json     bundled price timeline
    └── src/
        ├── lib.rs                app setup and command registration
        ├── commands.rs           Tauri commands called by the frontend
        ├── aggregate.rs          cross-session deduplication, worker grouping, summaries and detail
        ├── db.rs                 SQLite store of parsed transcripts (tokens only)
        ├── discovery.rs          log directories, JSONL scan, settings
        ├── model.rs              shared data types
        ├── pricing.rs            price timeline, lookup and cost
        ├── startup.rs            database open and recovery
        ├── widget_state.rs       widget visibility, position, collapsed dock and screen following
        └── parsers/
            ├── antigravity.rs    Antigravity transcript parser
            ├── claude.rs         Claude Code log parser
            ├── codex.rs          Codex CLI log parser
            └── gemini.rs         Gemini CLI log parser
```

## License

BSD 3-Clause. See [LICENSE](LICENSE).

### Browser end-to-end tests

The Playwright suite runs against the browser preview and its mock data; it does not exercise the native Tauri backend. Install the browser once with `npx playwright install chromium`, then run `npm run test:e2e`. The suite starts its own Vite server on port 4173. To use an existing Chromium installation, set `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH` to its executable path before running the suite.
