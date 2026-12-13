use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use tauri::Manager;

use crate::{discovery, model::Source};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaWindow {
    pub(crate) harness: Source,
    pub(crate) label: String,
    pub(crate) detail: Option<String>,
    pub(crate) used_percent: f64,
    pub(crate) resets_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaResponse {
    pub(crate) windows: Vec<QuotaWindow>,
    pub(crate) auth_required: Vec<Source>,
    pub(crate) refreshable_auth: Vec<Source>,
    pub(crate) credentials_found: Vec<Source>,
    pub(crate) antigravity_cli_available: bool,
    pub(crate) claude_desktop_only: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum QuotaFailure {
    AuthRequired,
    Unavailable,
}

#[derive(Default)]
pub struct AntigravityQuotaState {
    snapshot: Mutex<Option<(DateTime<Utc>, Vec<QuotaWindow>)>>,
}

fn antigravity_executable() -> Option<PathBuf> {
    let mut directories = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect::<Vec<_>>())
        .unwrap_or_default();
    if let Some(home) = dirs::home_dir() {
        directories.push(home.join(".local/bin"));
    }
    directories.extend([
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ]);
    directories
        .into_iter()
        .flat_map(|directory| {
            antigravity_binary_names()
                .iter()
                .map(|name| directory.join(name))
                .collect::<Vec<_>>()
        })
        .find(|path| is_executable(path))
}

fn antigravity_binary_names() -> &'static [&'static str] {
    #[cfg(windows)]
    {
        &["agy", "agy.exe", "agy.cmd"]
    }
    #[cfg(not(windows))]
    {
        &["agy"]
    }
}

fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        metadata.is_file()
    }
}

fn cached_manual_antigravity(
    state: &AntigravityQuotaState,
    now: DateTime<Utc>,
) -> Vec<QuotaWindow> {
    let snapshot = state
        .snapshot
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    snapshot
        .as_ref()
        .filter(|(observed, _)| {
            *observed <= now + chrono::Duration::minutes(1) && now - *observed <= MAX_SNAPSHOT_AGE
        })
        .map(|(_, windows)| {
            windows
                .iter()
                .filter(|window| window.resets_at.is_none_or(|reset| reset > now))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

fn response_status(status: reqwest::StatusCode) -> Result<(), QuotaFailure> {
    if status.is_success() {
        Ok(())
    } else if status == reqwest::StatusCode::UNAUTHORIZED {
        Err(QuotaFailure::AuthRequired)
    } else {
        Err(QuotaFailure::Unavailable)
    }
}

fn quota_response(
    mut codex: Vec<QuotaWindow>,
    codex_error: Option<QuotaFailure>,
    claude: Result<Vec<QuotaWindow>, QuotaFailure>,
    claude_desktop_only: bool,
) -> QuotaResponse {
    let mut auth_required = Vec::new();
    if codex.is_empty() && codex_error == Some(QuotaFailure::AuthRequired) {
        auth_required.push(Source::Codex);
    }
    match claude {
        Ok(windows) => codex.extend(windows),
        Err(QuotaFailure::AuthRequired) => auth_required.push(Source::Claude),
        Err(QuotaFailure::Unavailable) => {}
    }
    QuotaResponse {
        windows: codex,
        auth_required,
        antigravity_cli_available: antigravity_executable().is_some(),
        credentials_found: Vec::new(),
        refreshable_auth: refreshable_auth(claude_desktop_only),
        claude_desktop_only,
    }
}

/// Claude sign-in runs `claude auth login`, impossible with Claude Desktop only.
fn refreshable_auth(claude_desktop_only: bool) -> Vec<Source> {
    if cfg!(any(target_os = "macos", windows)) && !claude_desktop_only {
        vec![Source::Claude]
    } else {
        Vec::new()
    }
}

fn window_label(minutes: u64, secondary: bool) -> String {
    if minutes >= 7 * 24 * 60 || (minutes == 0 && secondary) {
        "Weekly".to_string()
    } else {
        "Session".to_string()
    }
}

fn is_weekly_label(label: &str) -> bool {
    let label = label.to_ascii_lowercase();
    label.contains("weekly") || label == "seven_day" || label == "7d"
}

fn duration_label(minutes: u64) -> String {
    if minutes > 0 && minutes % 1440 == 0 {
        format!("{} day", minutes / 1440)
    } else if minutes > 0 && minutes % 60 == 0 {
        format!("{} hour", minutes / 60)
    } else if minutes > 0 {
        format!("{minutes} min")
    } else {
        "Usage".to_string()
    }
}

const MAX_SNAPSHOT_AGE: chrono::Duration = chrono::Duration::minutes(15);

fn codex_windows(limits: &Value, timestamp: DateTime<Utc>, now: DateTime<Utc>) -> Vec<QuotaWindow> {
    if timestamp > now + chrono::Duration::minutes(1) || now - timestamp > MAX_SNAPSHOT_AGE {
        return Vec::new();
    }
    let name = limits["limit_name"]
        .as_str()
        .filter(|name| !name.is_empty())
        .or_else(|| {
            limits["limit_id"]
                .as_str()
                .filter(|id| !id.is_empty() && *id != "codex")
        });
    if ["primary", "secondary"].iter().any(|key| {
        limits[*key]["resets_at"]
            .as_i64()
            .and_then(|n| DateTime::from_timestamp(n, 0))
            .is_some_and(|date| date <= now)
    }) {
        return Vec::new();
    }
    ["primary", "secondary"]
        .into_iter()
        .filter_map(|key| {
            let window = &limits[key];
            let used = window["used_percent"].as_f64()?;
            let reset = window["resets_at"]
                .as_i64()
                .and_then(|n| DateTime::from_timestamp(n, 0));
            Some(QuotaWindow {
                harness: Source::Codex,
                label: window_label(
                    window["window_minutes"].as_u64().unwrap_or(0),
                    key == "secondary",
                ),
                detail: Some(format!(
                    "{}{} · cached {}",
                    name.map(|name| format!("{name} · ")).unwrap_or_default(),
                    duration_label(window["window_minutes"].as_u64().unwrap_or(0)),
                    timestamp.format("%Y-%m-%d %H:%M UTC")
                )),
                used_percent: used.clamp(0.0, 100.0),
                resets_at: reset,
            })
        })
        .collect()
}

fn codex_bucket_key(limits: &Value) -> String {
    limits["limit_id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .or_else(|| {
            limits["limit_name"]
                .as_str()
                .filter(|name| !name.is_empty())
        })
        .unwrap_or("codex")
        .to_string()
}

fn local_codex(dirs: &[PathBuf]) -> (BTreeMap<String, Vec<QuotaWindow>>, bool) {
    let mut files: Vec<_> = discovery::find_jsonl(dirs)
        .into_iter()
        .filter_map(|path| {
            let modified = path.metadata().ok()?.modified().ok()?;
            Some((modified, path))
        })
        .collect();
    files.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    let mut latest: BTreeMap<String, (DateTime<Utc>, Value)> = BTreeMap::new();
    for (_, path) in files.into_iter().take(32) {
        let Ok(mut file) = std::fs::File::open(path) else {
            continue;
        };
        let Ok(size) = file.metadata().map(|m| m.len()) else {
            continue;
        };
        let offset = size.saturating_sub(1_048_576);
        if file.seek(SeekFrom::Start(offset)).is_err() {
            continue;
        }
        let mut reader = BufReader::new(file);
        if offset > 0 {
            let mut partial = Vec::new();
            let _ = reader.read_until(b'\n', &mut partial);
        }
        for line in reader.lines().map_while(Result::ok) {
            if !line.contains("rate_limits") {
                continue;
            }
            let Ok(event) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if event["type"] != "event_msg" || event["payload"]["type"] != "token_count" {
                continue;
            }
            let Some(timestamp) = event["timestamp"]
                .as_str()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|d| d.with_timezone(&Utc))
            else {
                continue;
            };
            let limits = &event["payload"]["rate_limits"];
            if !limits.is_object() {
                continue;
            }
            let key = codex_bucket_key(limits);
            if latest
                .get(&key)
                .is_none_or(|(previous, _)| timestamp > *previous)
            {
                latest.insert(key, (timestamp, limits.clone()));
            }
        }
    }
    let mut buckets = BTreeMap::new();
    let mut needs_live = latest.is_empty();
    let now = Utc::now();
    for (key, (timestamp, limits)) in latest {
        let windows = codex_windows(&limits, timestamp, now);
        if windows.is_empty() {
            needs_live = true;
        } else {
            buckets.insert(key, windows);
        }
    }
    (buckets, needs_live)
}

const MAX_ANTIGRAVITY_SNAPSHOT_BYTES: u64 = 65_536;

fn antigravity_windows(snapshot: &Value, now: DateTime<Utc>) -> Vec<QuotaWindow> {
    let Some(observed_at) = snapshot["observedAt"]
        .as_str()
        .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
        .map(|value| value.with_timezone(&Utc))
    else {
        return Vec::new();
    };
    if observed_at > now + chrono::Duration::minutes(1) || now - observed_at > MAX_SNAPSHOT_AGE {
        return Vec::new();
    }
    let Some(buckets) = snapshot["quota"].as_object() else {
        return Vec::new();
    };
    buckets
        .iter()
        .filter_map(|(id, bucket)| {
            if id.is_empty() || bucket["disabled"].as_bool().unwrap_or(false) {
                return None;
            }
            let remaining = bucket["remaining_fraction"].as_f64()?;
            if !(0.0..=1.0).contains(&remaining) {
                return None;
            }
            let reset =
                match bucket.get("reset_time") {
                    Some(Value::String(value)) => Some(
                        DateTime::parse_from_rfc3339(value)
                            .ok()?
                            .with_timezone(&Utc),
                    ),
                    Some(Value::Null) | None => match bucket.get("reset_in_seconds") {
                        Some(Value::Number(value)) => {
                            let seconds = value
                                .as_f64()
                                .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)?;
                            let millis = (seconds * 1000.0).ceil();
                            if millis > i64::MAX as f64 {
                                return None;
                            }
                            Some(observed_at.checked_add_signed(
                                chrono::Duration::try_milliseconds(millis as i64)?,
                            )?)
                        }
                        Some(Value::Null) | None => None,
                        _ => return None,
                    },
                    _ => return None,
                };
            if reset.is_some_and(|reset| reset <= now) {
                return None;
            }
            let id_lower = id.to_ascii_lowercase();
            let label = if id_lower.contains("weekly") {
                "Weekly".to_string()
            } else if id_lower.contains("session")
                || id_lower.contains("5h")
                || id_lower.contains("five-hour")
                || id_lower.contains("five_hour")
            {
                "Session".to_string()
            } else {
                return None;
            };
            Some(QuotaWindow {
                harness: Source::Antigravity,
                label,
                detail: Some(format!(
                    "{} · cached {}",
                    id,
                    observed_at.format("%Y-%m-%d %H:%M UTC")
                )),
                used_percent: (1.0 - remaining) * 100.0,
                resets_at: reset,
            })
        })
        .collect()
}

fn local_antigravity(path: &Path) -> Vec<QuotaWindow> {
    let Ok(file) = std::fs::File::open(path) else {
        return Vec::new();
    };
    let mut contents = Vec::new();
    if file
        .take(MAX_ANTIGRAVITY_SNAPSHOT_BYTES + 1)
        .read_to_end(&mut contents)
        .is_err()
        || contents.len() > MAX_ANTIGRAVITY_SNAPSHOT_BYTES as usize
    {
        return Vec::new();
    }
    serde_json::from_slice::<Value>(&contents)
        .ok()
        .map(|snapshot| antigravity_windows(&snapshot, Utc::now()))
        .unwrap_or_default()
}

fn credential_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

struct ClaudeCred {
    source: &'static str,
    token: String,
}

/// Cheap token sources in priority order (env, macOS Keychain CLI creds, `.credentials.json`).
/// Claude Desktop is never read here (Keychain prompt); `claude_usage` reads it lazily, cached.
fn claude_tokens() -> Vec<ClaudeCred> {
    let mut creds = Vec::new();
    if let Ok(token) = std::env::var("CLAUDE_CODE_OAUTH_TOKEN") {
        if !token.is_empty() {
            creds.push(ClaudeCred {
                source: "env",
                token,
            });
        }
    }
    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("security")
            .args([
                "find-generic-password",
                "-s",
                "Claude Code-credentials",
                "-w",
            ])
            .output()
            .ok();
        if let Some(output) = output.filter(|o| o.status.success()) {
            if let Ok(value) = serde_json::from_slice::<Value>(&output.stdout) {
                if let Some(token) = value["claudeAiOauth"]["accessToken"]
                    .as_str()
                    .filter(|t| !t.is_empty())
                {
                    creds.push(ClaudeCred {
                        source: "keychain",
                        token: token.to_string(),
                    });
                }
            }
        }
    }
    let from_file = dirs::home_dir().and_then(|home| {
        credential_json(&home.join(".claude/.credentials.json"))?["claudeAiOauth"]["accessToken"]
            .as_str()
            .filter(|t| !t.is_empty())
            .map(str::to_string)
    });
    if let Some(token) = from_file {
        creds.push(ClaudeCred {
            source: "credentials_file",
            token,
        });
    }
    let sources: Vec<&str> = creds.iter().map(|c| c.source).collect();
    crate::desktop_token::diag(&format!("token sources={sources:?}"));
    creds
}

fn desktop_cred() -> Option<ClaudeCred> {
    crate::desktop_token::cached_desktop_token().map(|token| ClaudeCred {
        source: "desktop",
        token,
    })
}

fn claude_windows(value: &Value) -> Vec<QuotaWindow> {
    if let Some(limits) = value["limits"].as_array().filter(|v| !v.is_empty()) {
        return limits
            .iter()
            .filter_map(|item| {
                let percent = item["percent"].as_f64()?;
                let group = item["group"]
                    .as_str()
                    .or_else(|| item["kind"].as_str())
                    .unwrap_or("Usage");
                let model = item["scope"]["model"]["display_name"]
                    .as_str()
                    .or_else(|| item["scope"].as_str())
                    .or_else(|| {
                        item["kind"]
                            .as_str()
                            .and_then(|s| s.strip_prefix("weekly_"))
                            .filter(|s| *s != "all" && *s != "scoped")
                    });
                let reset = item["resets_at"]
                    .as_str()
                    .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                    .map(|d| d.with_timezone(&Utc));
                if model.is_some()
                    && reset.is_none()
                    && percent == 0.0
                    && !item["is_active"].as_bool().unwrap_or(false)
                {
                    return None;
                }
                Some(QuotaWindow {
                    harness: Source::Claude,
                    label: if is_weekly_label(group)
                        || item["kind"].as_str().is_some_and(is_weekly_label)
                    {
                        "Weekly".to_string()
                    } else {
                        "Session".to_string()
                    },
                    detail: Some(
                        model
                            .map(|m| format!("{group} {m}"))
                            .unwrap_or_else(|| group.to_string()),
                    ),
                    used_percent: percent.clamp(0.0, 100.0),
                    resets_at: reset,
                })
            })
            .collect();
    }
    [("five_hour", "5 hour"), ("seven_day", "7 day")]
        .into_iter()
        .filter_map(|(key, label)| {
            let item = &value[key];
            Some(QuotaWindow {
                harness: Source::Claude,
                label: if key == "five_hour" {
                    "Session"
                } else {
                    "Weekly"
                }
                .to_string(),
                detail: Some(label.to_string()),
                used_percent: item["utilization"].as_f64()?.clamp(0.0, 100.0),
                resets_at: item["resets_at"]
                    .as_str()
                    .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                    .map(|d| d.with_timezone(&Utc)),
            })
        })
        .collect()
}

async fn claude_usage(
    client: &reqwest::Client,
    creds: Vec<ClaudeCred>,
) -> Result<Vec<QuotaWindow>, QuotaFailure> {
    let desktop = async {
        tokio::task::spawn_blocking(desktop_cred)
            .await
            .ok()
            .flatten()
    };
    first_authorized(creds, desktop, |token| claude_usage_call(client, token)).await
}

/// Try each credential until one is not rejected with 401. Claude Desktop (`desktop`, lazy) is tried
/// last unless already in `creds`. Only reports `AuthRequired` when every source got a 401 or none exist.
async fn first_authorized<Fut>(
    mut creds: Vec<ClaudeCred>,
    desktop: impl std::future::Future<Output = Option<ClaudeCred>>,
    mut call: impl FnMut(String) -> Fut,
) -> Result<Vec<QuotaWindow>, QuotaFailure>
where
    Fut: std::future::Future<Output = Result<Vec<QuotaWindow>, QuotaFailure>>,
{
    let mut tried: Vec<String> = Vec::new();
    let mut desktop = Some(desktop);
    loop {
        let cred = if creds.is_empty() {
            match desktop.take() {
                Some(fetch) => match fetch.await {
                    Some(cred) => cred,
                    None => break,
                },
                None => break,
            }
        } else {
            creds.remove(0)
        };
        if cred.token.is_empty() || tried.contains(&cred.token) {
            continue;
        }
        tried.push(cred.token.clone());
        match call(cred.token.clone()).await {
            Ok(windows) => return Ok(windows),
            Err(QuotaFailure::AuthRequired) => {
                if cred.source == "desktop" {
                    crate::desktop_token::reject_desktop_token(&cred.token);
                }
                crate::desktop_token::diag(&format!("usage: source={} status=401", cred.source));
            }
            Err(QuotaFailure::Unavailable) => {
                crate::desktop_token::diag(&format!(
                    "usage: source={} status=unavailable",
                    cred.source
                ));
                return Err(QuotaFailure::Unavailable);
            }
        }
    }
    Err(QuotaFailure::AuthRequired)
}

async fn claude_usage_call(
    client: &reqwest::Client,
    token: String,
) -> Result<Vec<QuotaWindow>, QuotaFailure> {
    let response = client
        .get("https://api.anthropic.com/api/oauth/usage")
        .bearer_auth(token)
        .header("anthropic-beta", "oauth-2025-04-20")
        .header("user-agent", "claude-code/2.1.183")
        .send()
        .await
        .map_err(|_| QuotaFailure::Unavailable)?;
    response_status(response.status())?;
    let value = response
        .json::<Value>()
        .await
        .map_err(|_| QuotaFailure::Unavailable)?;
    Ok(claude_windows(&value))
}

fn codex_auth() -> Option<Value> {
    let home = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|p| p.join(".codex")))?;
    credential_json(&home.join("auth.json"))
}

async fn codex_usage(
    client: &reqwest::Client,
) -> Result<BTreeMap<String, Vec<QuotaWindow>>, QuotaFailure> {
    let auth = codex_auth().ok_or(QuotaFailure::AuthRequired)?;
    let token = auth["tokens"]["access_token"]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or(QuotaFailure::AuthRequired)?;
    let account = auth["tokens"]["account_id"]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or(QuotaFailure::AuthRequired)?;
    let response = client
        .get("https://chatgpt.com/backend-api/wham/usage")
        .bearer_auth(token)
        .header("chatgpt-account-id", account)
        .header("originator", "codex_cli_rs")
        .header("user-agent", "codex_cli_rs/0.21.0")
        .send()
        .await
        .map_err(|_| QuotaFailure::Unavailable)?;
    response_status(response.status())?;
    let value = response
        .json::<Value>()
        .await
        .map_err(|_| QuotaFailure::Unavailable)?;
    Ok(codex_live_buckets(&value))
}

fn codex_live_buckets(value: &Value) -> BTreeMap<String, Vec<QuotaWindow>> {
    let mut buckets = BTreeMap::new();
    let default = codex_live_windows(&value["rate_limit"], None);
    if !default.is_empty() {
        buckets.insert("codex".to_string(), default);
    }
    if let Some(additional) = value["additional_rate_limits"].as_array() {
        for entry in additional {
            let name = entry["limit_name"]
                .as_str()
                .filter(|name| !name.is_empty())
                .or_else(|| entry["limit_id"].as_str().filter(|id| !id.is_empty()));
            let windows = codex_live_windows(&entry["rate_limit"], name);
            if !windows.is_empty() {
                buckets.insert(codex_bucket_key(entry), windows);
            }
        }
    }
    buckets
}

fn codex_live_windows(limits: &Value, name: Option<&str>) -> Vec<QuotaWindow> {
    ["primary_window", "secondary_window"]
        .into_iter()
        .filter_map(|key| {
            let item = &limits[key];
            let used = item["used_percent"].as_f64()?;
            let seconds = item["limit_window_seconds"].as_u64().unwrap_or(0);
            let unstarted = seconds > 0
                && item["reset_after_seconds"]
                    .as_u64()
                    .is_some_and(|n| n >= seconds);
            Some(QuotaWindow {
                harness: Source::Codex,
                label: window_label(seconds / 60, key == "secondary_window"),
                detail: Some(format!(
                    "{}{}",
                    name.map(|name| format!("{name} · ")).unwrap_or_default(),
                    duration_label(seconds / 60)
                )),
                used_percent: if unstarted {
                    0.0
                } else {
                    used.clamp(0.0, 100.0)
                },
                resets_at: if unstarted {
                    None
                } else {
                    item["reset_at"]
                        .as_i64()
                        .and_then(|n| DateTime::from_timestamp(n, 0))
                },
            })
        })
        .collect()
}

const AGY_OUTPUT_LIMIT: u64 = 512 * 1024;
const AGY_TIMEOUT: Duration = Duration::from_secs(20);

fn supported_agy_version(output: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(output) else {
        return false;
    };
    let mut parts = text.trim().split('.');
    let (Some(major), Some(minor), Some(patch), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    if [major, minor, patch]
        .iter()
        .any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return false;
    }
    let (Ok(major), Ok(minor), Ok(patch)) = (
        major.parse::<u64>(),
        minor.parse::<u64>(),
        patch.parse::<u64>(),
    ) else {
        return false;
    };
    major == 1 && (minor, patch) >= (1, 11)
}

fn run_agy(executable: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    use std::time::Instant;

    let mut child = Command::new(executable)
        .args(args)
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| "Could not start Antigravity CLI".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Could not read Antigravity CLI output".to_string())?;
    let (sender, receiver) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = stdout
            .take(AGY_OUTPUT_LIMIT + 1)
            .read_to_end(&mut bytes)
            .map(|_| bytes);
        let _ = sender.send(result);
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < AGY_TIMEOUT => {
                std::thread::sleep(Duration::from_millis(50))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Antigravity CLI did not complete".to_string());
            }
        }
    };
    if !status.success() {
        return Err("Antigravity CLI could not retrieve usage".to_string());
    }
    let bytes = receiver
        .recv_timeout(Duration::from_secs(1))
        .ok()
        .and_then(Result::ok)
        .ok_or_else(|| "Could not read Antigravity CLI output".to_string())?;
    if bytes.len() as u64 > AGY_OUTPUT_LIMIT {
        return Err("Antigravity CLI output is too large".to_string());
    }
    Ok(bytes)
}

fn parse_agy_usage(data: &[u8], now: DateTime<Utc>) -> Result<Vec<QuotaWindow>, String> {
    let value: Value = serde_json::from_slice(data)
        .map_err(|_| "Antigravity CLI returned invalid usage data".to_string())?;
    if value["status"] != "SUCCESS"
        || value["num_turns"] != 0
        || value["conversation_id"] != ""
        || value["command"]["name"] != "usage"
    {
        return Err("Antigravity CLI did not return builtin usage data".to_string());
    }
    let groups = value["command"]["data"]["groups"]
        .as_array()
        .ok_or_else(|| "Antigravity CLI returned invalid usage data".to_string())?;
    let mut windows = Vec::new();
    for group in groups {
        let Some(buckets) = group["buckets"].as_array() else {
            continue;
        };
        let group_name = group["name"].as_str().unwrap_or("");
        for bucket in buckets {
            let Some(id) = bucket["id"].as_str().filter(|id| !id.is_empty()) else {
                continue;
            };
            let window = bucket["window"].as_str().unwrap_or("").to_ascii_lowercase();
            let identity = if window.contains("week") || window == "7d" {
                "weekly".to_string()
            } else if window.contains("session")
                || window.contains("5h")
                || window.contains("five-hour")
                || window.contains("five_hour")
            {
                "session".to_string()
            } else {
                id.to_string()
            };
            let snapshot =
                serde_json::json!({"observedAt": now.to_rfc3339(), "quota": {identity: bucket}});
            for mut parsed in antigravity_windows(&snapshot, now) {
                parsed.detail = Some(if group_name.is_empty() {
                    id.to_string()
                } else {
                    format!("{group_name} · {id}")
                });
                windows.push(parsed);
            }
        }
    }
    if windows.is_empty() {
        return Err("Antigravity CLI returned no supported quota windows".to_string());
    }
    Ok(windows)
}

#[tauri::command]
pub async fn refresh_antigravity_quota(app: tauri::AppHandle) -> Result<Vec<QuotaWindow>, String> {
    let executable =
        antigravity_executable().ok_or_else(|| "Antigravity CLI was not found".to_string())?;
    let windows = tokio::task::spawn_blocking(move || {
        let version = run_agy(&executable, &["--version"])?;
        if !supported_agy_version(&version) {
            return Err("Antigravity CLI version is not supported".to_string());
        }
        let data = run_agy(&executable, &["-p", "/usage", "--output-format", "json"])?;
        parse_agy_usage(&data, Utc::now())
    })
    .await
    .map_err(|_| "Could not retrieve Antigravity usage".to_string())??;
    let state = app.state::<AntigravityQuotaState>();
    *state
        .snapshot
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = Some((Utc::now(), windows.clone()));
    Ok(windows)
}

const CLAUDE_LOGIN_SCRIPT: &str = "#!/bin/sh\n\
    /bin/rm -f -- \"$0\"\n\
    /bin/rmdir -- \"${0%/*}\"\n\
    exec \"${SHELL:-/bin/zsh}\" -ilc 'claude auth login'\n";

fn auth_launch_script(harness: Source) -> Result<&'static str, String> {
    match harness {
        Source::Claude => Ok(CLAUDE_LOGIN_SCRIPT),
        _ => Err("Authentication refresh is unavailable for this harness".to_string()),
    }
}

#[tauri::command]
pub async fn refresh_quota_auth(harness: Source) -> Result<(), String> {
    let script = auth_launch_script(harness)?;
    #[cfg(target_os = "macos")]
    {
        tokio::task::spawn_blocking(move || {
            use std::os::unix::fs::PermissionsExt;

            let directory = tempfile::Builder::new()
                .prefix("token-tracker-claude-")
                .tempdir()
                .map_err(|error| format!("Could not prepare Claude sign-in: {error}"))?;
            let path = directory.path().join("Claude sign-in.command");
            std::fs::write(&path, script)
                .and_then(|_| {
                    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700))
                })
                .map_err(|error| format!("Could not prepare Claude sign-in: {error}"))?;
            let output = std::process::Command::new("/usr/bin/open")
                .args(["-a", "Terminal"])
                .arg(&path)
                .output()
                .map_err(|error| format!("Could not open Terminal for Claude sign-in: {error}"))?;
            if !output.status.success() {
                return Err(format!(
                    "Could not open Terminal for Claude sign-in: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ));
            }
            // Terminal removes the private directory once it starts the command.
            let _ = directory.keep();
            Ok(())
        })
        .await
        .map_err(|_| "Could not open Terminal for Claude sign-in".to_string())?
    }
    #[cfg(windows)]
    {
        let _ = script;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", "cmd", "/K", "claude auth login"])
            .spawn()
            .map(|_| ())
            .map_err(|_| "Could not open Terminal for Claude sign-in".to_string())
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = script;
        Err("Claude sign-in is available on macOS and Windows only".to_string())
    }
}

#[tauri::command]
pub async fn get_quota_windows(app: tauri::AppHandle) -> QuotaResponse {
    shared_windows(&app).await.1
}

pub(crate) async fn shared_windows(app: &tauri::AppHandle) -> (DateTime<Utc>, QuotaResponse) {
    app.state::<Refresh>().get(fetch_windows(app.clone())).await
}

#[derive(Default)]
pub struct Refresh {
    slot: tokio::sync::Mutex<Option<(std::time::Instant, DateTime<Utc>, QuotaResponse)>>,
    pub(crate) active: std::sync::atomic::AtomicBool,
}

impl Refresh {
    async fn get(
        &self,
        fetch: impl std::future::Future<Output = QuotaResponse>,
    ) -> (DateTime<Utc>, QuotaResponse) {
        let requested = std::time::Instant::now();
        let mut slot = self.slot.lock().await;
        if let Some((finished, observed, response)) = slot.as_ref() {
            // Requests already waiting on this fetch share it even without a display.
            if *finished >= requested
                || (self.active.load(std::sync::atomic::Ordering::Relaxed)
                    && finished.elapsed().as_secs() < 55)
            {
                return (*observed, response.clone());
            }
        }
        let response = fetch.await;
        let observed = Utc::now();
        *slot = Some((std::time::Instant::now(), observed, response.clone()));
        (observed, response)
    }
}

async fn fetch_windows(app: tauri::AppHandle) -> QuotaResponse {
    let desktop_only = tokio::task::spawn_blocking(crate::claude_install::detect_cached)
        .await
        .is_ok_and(|install| install.desktop_only);
    let manual_antigravity = if antigravity_executable().is_some() {
        refresh_antigravity_quota(app.clone())
            .await
            .unwrap_or_else(|_| {
                cached_manual_antigravity(&app.state::<AntigravityQuotaState>(), Utc::now())
            })
    } else {
        Vec::new()
    };
    let settings = app
        .path()
        .app_config_dir()
        .ok()
        .map(|p| discovery::load_settings(&p))
        .unwrap_or_default();
    let (_, dirs, _, _) = discovery::effective_dirs(&settings);
    let Ok(((mut codex, needs_live), creds, antigravity, codex_credentials, desktop_present)) =
        tokio::task::spawn_blocking(move || {
            let antigravity = dirs::home_dir()
                .map(|home| {
                    local_antigravity(
                        &home.join(".gemini/antigravity-cli/token-tracker-quota.json"),
                    )
                })
                .unwrap_or_default();
            let codex_credentials = codex_auth().is_some_and(|auth| {
                auth["tokens"]["access_token"]
                    .as_str()
                    .is_some_and(|t| !t.is_empty())
            });
            (
                local_codex(&dirs),
                claude_tokens(),
                antigravity,
                codex_credentials,
                crate::desktop_token::desktop_config_present(),
            )
        })
        .await
    else {
        return quota_response(
            Vec::new(),
            None,
            Err(QuotaFailure::Unavailable),
            desktop_only,
        );
    };
    let antigravity = if manual_antigravity.is_empty() {
        antigravity
    } else {
        manual_antigravity
    };
    let credentials_found: Vec<Source> = [
        (Source::Claude, !creds.is_empty() || desktop_present),
        (Source::Codex, codex_credentials),
    ]
    .into_iter()
    .filter_map(|(source, found)| found.then_some(source))
    .collect();
    let Ok(client) = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(8))
        .build()
    else {
        let mut response = quota_response(
            codex.into_values().flatten().collect(),
            None,
            Err(QuotaFailure::Unavailable),
            desktop_only,
        );
        response.windows.extend(antigravity);
        response.credentials_found = credentials_found;
        return response;
    };
    let claude = claude_usage(&client, creds).await;
    let mut codex_error = None;
    if needs_live {
        match codex_usage(&client).await {
            Ok(buckets) => codex.extend(buckets),
            Err(error) => codex_error = Some(error),
        }
    }
    let mut response = quota_response(
        codex.into_values().flatten().collect(),
        codex_error,
        claude,
        desktop_only,
    );
    response.windows.extend(antigravity);
    response.credentials_found = credentials_found;
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn antigravity_binary_names_match_platform() {
        let names = antigravity_binary_names();
        assert!(names.contains(&"agy"));
        #[cfg(windows)]
        {
            assert!(names.contains(&"agy.exe"));
            assert!(names.contains(&"agy.cmd"));
        }
        #[cfg(not(windows))]
        assert_eq!(names, &["agy"]);
    }

    #[test]
    fn expires_snapshot_if_any_window_has_reset() {
        let now = DateTime::from_timestamp(1_000_000, 0).unwrap();
        let value = json!({"primary": {"used_percent": 20, "window_minutes": 300, "resets_at": 999999}, "secondary": {"used_percent": 75, "window_minutes": 10080, "resets_at": 1001000}});
        let windows = codex_windows(&value, now, now);
        assert!(windows.is_empty());
    }

    #[test]
    fn parses_claude_limits_and_scalar_fallback() {
        let limits = json!({"limits": [{"group":"weekly", "scope":{"model":{"display_name":"Opus"}}, "percent": 25.0, "resets_at":"2030-01-01T00:00:00Z"}]});
        let windows = claude_windows(&limits);
        assert_eq!(windows[0].label, "Weekly");
        assert_eq!(windows[0].detail.as_deref(), Some("weekly Opus"));
        let fallback = json!({"five_hour":{"utilization": 40.0}});
        assert_eq!(claude_windows(&fallback)[0].used_percent, 40.0);
    }
    #[test]
    fn stale_snapshot_without_reset_is_rejected() {
        let now = DateTime::from_timestamp(1_000_000, 0).unwrap();
        let value =
            json!({"primary": {"used_percent": 20, "window_minutes": 300, "resets_at": null}});
        assert!(codex_windows(&value, now - chrono::Duration::minutes(16), now).is_empty());
        assert_eq!(codex_windows(&value, now, now).len(), 1);
    }

    #[test]
    fn local_reports_keep_distinct_buckets_and_latest_per_bucket() {
        let dir = tempfile::tempdir().unwrap();
        let now = Utc::now();
        let event = |time: DateTime<Utc>, id: &str, percent: f64| {
            json!({"type":"event_msg", "timestamp":time.to_rfc3339(), "payload":{"type":"token_count", "rate_limits":{"limit_id":id, "primary":{"used_percent":percent, "window_minutes":300, "resets_at":null}}}}).to_string()
        };
        let events = [
            event(now - chrono::Duration::minutes(2), "codex", 10.0),
            event(now - chrono::Duration::minutes(1), "model-x", 30.0),
            event(now, "codex", 20.0),
        ]
        .join("\n");
        std::fs::write(dir.path().join("session.jsonl"), events).unwrap();
        let (buckets, needs_live) = local_codex(&[dir.path().to_path_buf()]);
        assert!(!needs_live);
        assert_eq!(buckets.len(), 2);
        assert_eq!(buckets["codex"][0].used_percent, 20.0);
        assert_eq!(buckets["model-x"][0].used_percent, 30.0);
        assert_eq!(buckets["model-x"][0].label, "Session");
        assert!(buckets["model-x"][0]
            .detail
            .as_deref()
            .unwrap()
            .starts_with("model-x"));
    }

    #[test]
    fn live_response_includes_additional_buckets() {
        let response = json!({"rate_limit":{"primary_window":{"used_percent":10,"limit_window_seconds":18000}}, "additional_rate_limits":[{"limit_id":"model-x", "limit_name":"Model X", "rate_limit":{"primary_window":{"used_percent":30,"limit_window_seconds":18000}}}]});
        let buckets = codex_live_buckets(&response);
        assert_eq!(buckets.len(), 2);
        assert_eq!(buckets["model-x"][0].used_percent, 30.0);
        assert_eq!(buckets["model-x"][0].label, "Session");
        assert!(buckets["model-x"][0]
            .detail
            .as_deref()
            .unwrap()
            .starts_with("Model X"));
    }

    #[test]
    fn normalizes_codex_window_labels_and_preserves_details() {
        let now = DateTime::from_timestamp(1_000_000, 0).unwrap();
        let limits = json!({"limit_name":"Model X", "primary":{"used_percent":20,"window_minutes":300}, "secondary":{"used_percent":70,"window_minutes":10080}});
        let windows = codex_windows(&limits, now, now);
        assert_eq!(
            windows.iter().map(|w| w.label.as_str()).collect::<Vec<_>>(),
            ["Session", "Weekly"]
        );
        assert!(windows[0].detail.as_deref().unwrap().contains("cached"));
        let live = json!({"primary_window":{"used_percent":20,"limit_window_seconds":18000},"secondary_window":{"used_percent":70,"limit_window_seconds":604800}});
        let windows = codex_live_windows(&live, Some("Model X"));
        assert_eq!(
            windows.iter().map(|w| w.label.as_str()).collect::<Vec<_>>(),
            ["Session", "Weekly"]
        );
        assert_eq!(windows[1].detail.as_deref(), Some("Model X · 7 day"));
    }
    #[test]
    fn auth_failure_only_marks_sources_without_usable_windows() {
        let cached = codex_windows(
            &json!({"primary":{"used_percent":10,"window_minutes":300}}),
            Utc::now(),
            Utc::now(),
        );
        let response = quota_response(
            cached,
            Some(QuotaFailure::AuthRequired),
            Err(QuotaFailure::AuthRequired),
            false,
        );
        assert_eq!(response.auth_required, vec![Source::Claude]);
        assert_eq!(response.windows.len(), 1);
        let response = quota_response(
            Vec::new(),
            Some(QuotaFailure::AuthRequired),
            Err(QuotaFailure::Unavailable),
            false,
        );
        assert_eq!(response.auth_required, vec![Source::Codex]);
        let response = quota_response(
            Vec::new(),
            Some(QuotaFailure::Unavailable),
            Ok(Vec::new()),
            false,
        );
        assert!(response.auth_required.is_empty());
        let json = serde_json::to_value(response).unwrap();
        assert_eq!(json["authRequired"], json!([]));
        assert_eq!(json["windows"], json!([]));
    }

    #[test]
    fn only_unauthorized_http_status_requests_authentication() {
        assert_eq!(
            response_status(reqwest::StatusCode::UNAUTHORIZED),
            Err(QuotaFailure::AuthRequired)
        );
        for status in [
            reqwest::StatusCode::FORBIDDEN,
            reqwest::StatusCode::TOO_MANY_REQUESTS,
            reqwest::StatusCode::INTERNAL_SERVER_ERROR,
        ] {
            assert_eq!(response_status(status), Err(QuotaFailure::Unavailable));
        }
        assert_eq!(response_status(reqwest::StatusCode::OK), Ok(()));
    }
    #[test]
    fn authentication_handoff_is_fixed_and_claude_only() {
        assert_eq!(
            auth_launch_script(Source::Claude).unwrap(),
            "#!/bin/sh\n/bin/rm -f -- \"$0\"\n/bin/rmdir -- \"${0%/*}\"\nexec \"${SHELL:-/bin/zsh}\" -ilc 'claude auth login'\n"
        );
        assert!(auth_launch_script(Source::Codex).is_err());
        assert!(auth_launch_script(Source::Gemini).is_err());
        assert!(auth_launch_script(Source::Antigravity).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn claude_login_script_cleans_up_and_uses_interactive_login_shell() {
        use std::os::unix::fs::PermissionsExt;

        let parent = tempfile::tempdir().unwrap();
        let directory = parent.path().join("launch directory");
        std::fs::create_dir(&directory).unwrap();
        let script = directory.join("Claude sign-in.command");
        std::fs::write(&script, CLAUDE_LOGIN_SCRIPT).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let output = std::process::Command::new(&script)
            .env("SHELL", "/bin/echo")
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, b"-ilc claude auth login\n");
        assert!(!directory.exists());
    }

    #[test]
    fn desktop_only_removes_claude_from_refreshable_auth() {
        let response = quota_response(Vec::new(), None, Err(QuotaFailure::AuthRequired), true);
        assert!(response.refreshable_auth.is_empty());
        assert_eq!(response.auth_required, vec![Source::Claude]);
        let json = serde_json::to_value(response).unwrap();
        assert_eq!(json["claudeDesktopOnly"], json!(true));
        assert_eq!(json["refreshableAuth"], json!([]));
    }

    #[test]
    fn refreshable_auth_is_available_independently_of_quota_status() {
        let response = quota_response(Vec::new(), None, Ok(Vec::new()), false);
        let json = serde_json::to_value(response).unwrap();
        assert_eq!(json["claudeDesktopOnly"], json!(false));
        let expected = if cfg!(any(target_os = "macos", windows)) {
            json!(["claude"])
        } else {
            json!([])
        };
        assert_eq!(json["refreshableAuth"], expected);
    }
    #[test]
    fn antigravity_parses_independent_windows_and_reset_precedence() {
        let now = DateTime::parse_from_rfc3339("2026-07-01T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let snapshot = json!({"observedAt":"2026-07-01T12:00:00Z", "quota": {
            "gemini-weekly":{"remaining_fraction":0.75,"reset_time":"2026-07-06T07:50:32Z","reset_in_seconds":1},
            "gemini-session":{"remaining_fraction":0.2,"reset_in_seconds":3600.125},
            "gemini-other":{"remaining_fraction":1.0}
        }});
        let windows = antigravity_windows(&snapshot, now);
        assert_eq!(windows.len(), 2);
        let weekly = windows.iter().find(|w| w.label == "Weekly").unwrap();
        assert_eq!(weekly.used_percent, 25.0);
        assert_eq!(
            weekly.resets_at.unwrap().to_rfc3339(),
            "2026-07-06T07:50:32+00:00"
        );
        let session = windows.iter().find(|w| w.label == "Session").unwrap();
        assert_eq!(session.used_percent, 80.0);
        assert_eq!(
            session.resets_at.unwrap(),
            now + chrono::Duration::milliseconds(3_600_125)
        );
        assert!(weekly.detail.as_deref().unwrap().contains("gemini-weekly"));
        assert!(windows.iter().all(|w| w.harness == Source::Antigravity));
    }

    #[test]
    fn antigravity_rejects_stale_disabled_invalid_and_amount_only() {
        let now = DateTime::parse_from_rfc3339("2026-07-01T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let invalid = json!({"observedAt":now.to_rfc3339(), "quota": {
            "disabled":{"remaining_fraction":0.5,"disabled":true},
            "amount":{"remaining_amount":100},
            "negative":{"remaining_fraction":-0.1},
            "high":{"remaining_fraction":1.1},
            "expired":{"remaining_fraction":0.5,"reset_in_seconds":0},
            "bad-time":{"remaining_fraction":0.5,"reset_time":"invalid"}
        }});
        assert!(antigravity_windows(&invalid, now).is_empty());
        let stale = json!({"observedAt":(now-chrono::Duration::minutes(16)).to_rfc3339(), "quota":{"gemini-weekly":{"remaining_fraction":0.8}}});
        assert!(antigravity_windows(&stale, now).is_empty());
        let future = json!({"observedAt":(now+chrono::Duration::minutes(2)).to_rfc3339(), "quota":{"gemini-weekly":{"remaining_fraction":0.8}}});
        assert!(antigravity_windows(&future, now).is_empty());
    }

    #[test]
    fn antigravity_snapshot_read_is_bounded_and_missing_is_safe() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("snapshot.json");
        assert!(local_antigravity(&file).is_empty());
        std::fs::write(
            &file,
            vec![b' '; MAX_ANTIGRAVITY_SNAPSHOT_BYTES as usize + 1],
        )
        .unwrap();
        assert!(local_antigravity(&file).is_empty());
    }
    #[test]
    fn agy_version_guard_accepts_only_supported_stable_versions() {
        for version in ["1.1.11", "1.5.24\n", "1.20.0"] {
            assert!(supported_agy_version(version.as_bytes()));
        }
        for version in [
            "1.1.10",
            "2.0.0",
            "1.5.24-beta",
            "agy 1.5.24",
            "1.2",
            "1.2.3.4",
        ] {
            assert!(!supported_agy_version(version.as_bytes()));
        }
    }

    #[test]
    fn agy_builtin_report_parses_grouped_windows_and_rejects_agent_output() {
        let now = DateTime::parse_from_rfc3339("2026-07-01T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let mut report = json!({"status":"SUCCESS", "num_turns":0, "conversation_id":"", "command":{"name":"usage", "data":{"groups":[{"name":"Gemini", "buckets":[{"id":"gemini-a", "window":"5h", "remaining_fraction":0.75}, {"id":"gemini-b", "window":"weekly", "remaining_fraction":0.4}]}]}}});
        let windows = parse_agy_usage(&serde_json::to_vec(&report).unwrap(), now).unwrap();
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0].label, "Session");
        assert_eq!(windows[0].used_percent, 25.0);
        assert_eq!(windows[0].detail.as_deref(), Some("Gemini · gemini-a"));
        assert_eq!(windows[1].label, "Weekly");
        report["num_turns"] = json!(1);
        assert!(parse_agy_usage(&serde_json::to_vec(&report).unwrap(), now).is_err());
        report["num_turns"] = json!(0);
        report["command"]["name"] = json!("answer");
        assert!(parse_agy_usage(&serde_json::to_vec(&report).unwrap(), now).is_err());
    }

    #[test]
    fn manual_quota_cache_expires_and_excludes_expired_windows() {
        let now = Utc::now();
        let state = AntigravityQuotaState::default();
        let windows = antigravity_windows(
            &json!({"observedAt":now.to_rfc3339(), "quota":{"gemini-weekly":{"remaining_fraction":0.75}}}),
            now,
        );
        *state.snapshot.lock().unwrap() = Some((now, windows));
        assert_eq!(cached_manual_antigravity(&state, now).len(), 1);
        assert!(cached_manual_antigravity(&state, now + chrono::Duration::minutes(16)).is_empty());
    }
    #[cfg(unix)]
    #[test]
    fn agy_process_reads_only_bounded_stdout_from_fixed_arguments() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let executable = dir.path().join("agy-fixture");
        std::fs::write(&executable, "#!/bin/sh\nprintf '%s\\n' \"$@\"\n").unwrap();
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(
            run_agy(&executable, &["-p", "/usage", "--output-format", "json"]).unwrap(),
            b"-p\n/usage\n--output-format\njson\n"
        );
    }

    fn cred(source: &'static str, token: &str) -> ClaudeCred {
        ClaudeCred {
            source,
            token: token.to_string(),
        }
    }

    fn run_sources(
        creds: Vec<ClaudeCred>,
        desktop: Option<ClaudeCred>,
        ok_token: &str,
    ) -> (Result<Vec<QuotaWindow>, QuotaFailure>, Vec<String>) {
        let calls = std::cell::RefCell::new(Vec::new());
        let result = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(first_authorized(creds, async { desktop }, |token| {
                calls.borrow_mut().push(token.clone());
                let ok = token == ok_token;
                async move {
                    if ok {
                        Ok(Vec::new())
                    } else if token == "net" {
                        Err(QuotaFailure::Unavailable)
                    } else {
                        Err(QuotaFailure::AuthRequired)
                    }
                }
            }));
        (result, calls.into_inner())
    }

    #[test]
    fn first_token_works_no_fallback() {
        let (r, calls) = run_sources(vec![cred("env", "a")], Some(cred("desktop", "d")), "a");
        assert!(r.is_ok());
        assert_eq!(calls, ["a"]);
    }

    #[test]
    fn falls_back_on_401_to_next_then_desktop() {
        let (r, calls) = run_sources(
            vec![cred("env", "a"), cred("file", "b")],
            Some(cred("desktop", "d")),
            "d",
        );
        assert!(r.is_ok());
        assert_eq!(calls, ["a", "b", "d"]);
    }

    #[test]
    fn all_401_is_auth_required_and_dupes_skipped() {
        let (r, calls) = run_sources(
            vec![cred("env", "a"), cred("file", "a")],
            Some(cred("desktop", "a")),
            "zzz",
        );
        assert!(matches!(r, Err(QuotaFailure::AuthRequired)));
        assert_eq!(calls, ["a"]);
        let (r, calls) = run_sources(Vec::new(), None, "x");
        assert!(matches!(r, Err(QuotaFailure::AuthRequired)));
        assert!(calls.is_empty());
    }

    #[test]
    fn network_error_stops_fallback() {
        let (r, calls) = run_sources(vec![cred("env", "net")], Some(cred("desktop", "d")), "d");
        assert!(matches!(r, Err(QuotaFailure::Unavailable)));
        assert_eq!(calls, ["net"]);
    }

    #[tokio::test]
    async fn concurrent_readers_share_work_only_while_needed() {
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let fetch = || async {
            calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            tokio::task::yield_now().await;
            quota_response(vec![], None, Ok(vec![]), false)
        };
        let cache = Refresh::default();
        let (a, b) = tokio::join!(cache.get(fetch()), cache.get(fetch()));
        assert_eq!(a.0, b.0);
        cache
            .active
            .store(true, std::sync::atomic::Ordering::Relaxed);
        cache.get(fetch()).await;
        assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 1);
        cache
            .active
            .store(false, std::sync::atomic::Ordering::Relaxed);
        cache.get(fetch()).await;
        assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 2);
    }
}
