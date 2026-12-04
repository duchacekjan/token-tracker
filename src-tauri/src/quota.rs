use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use tauri::Manager;

use crate::{discovery, model::Source};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaWindow {
    harness: Source,
    label: String,
    used_percent: f64,
    resets_at: Option<DateTime<Utc>>,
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

fn codex_windows(limits: &Value, timestamp: DateTime<Utc>, now: DateTime<Utc>) -> Vec<QuotaWindow> {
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
                label: format!(
                    "{} · cached {}",
                    duration_label(window["window_minutes"].as_u64().unwrap_or(0)),
                    timestamp.format("%Y-%m-%d %H:%M UTC")
                ),
                used_percent: used.clamp(0.0, 100.0),
                resets_at: reset,
            })
        })
        .collect()
}

fn local_codex(dirs: &[PathBuf]) -> Vec<QuotaWindow> {
    let mut files: Vec<_> = discovery::find_jsonl(dirs)
        .into_iter()
        .filter_map(|path| {
            let modified = path.metadata().ok()?.modified().ok()?;
            Some((modified, path))
        })
        .collect();
    files.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    let mut latest: Option<(DateTime<Utc>, Vec<QuotaWindow>)> = None;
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
            if latest
                .as_ref()
                .is_some_and(|(previous, _)| timestamp <= *previous)
            {
                continue;
            }
            let windows = codex_windows(&event["payload"]["rate_limits"], timestamp, Utc::now());
            if event["payload"]["rate_limits"].is_object() {
                latest = Some((timestamp, windows));
            }
        }
    }
    latest.map(|(_, windows)| windows).unwrap_or_default()
}

fn credential_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn claude_token() -> Option<String> {
    if let Ok(token) = std::env::var("CLAUDE_CODE_OAUTH_TOKEN") {
        if !token.is_empty() {
            return Some(token);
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
                if let Some(token) = value["claudeAiOauth"]["accessToken"].as_str() {
                    return Some(token.to_string());
                }
            }
        }
    }
    let path = dirs::home_dir()?.join(".claude/.credentials.json");
    credential_json(&path)?["claudeAiOauth"]["accessToken"]
        .as_str()
        .map(str::to_string)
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
                    label: model
                        .map(|m| format!("{group} {m}"))
                        .unwrap_or_else(|| group.to_string()),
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
                label: label.to_string(),
                used_percent: item["utilization"].as_f64()?.clamp(0.0, 100.0),
                resets_at: item["resets_at"]
                    .as_str()
                    .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                    .map(|d| d.with_timezone(&Utc)),
            })
        })
        .collect()
}

async fn claude_usage(client: &reqwest::Client, token: Option<String>) -> Vec<QuotaWindow> {
    let Some(token) = token else { return vec![] };
    let Ok(response) = client
        .get("https://api.anthropic.com/api/oauth/usage")
        .bearer_auth(token)
        .header("anthropic-beta", "oauth-2025-04-20")
        .header("user-agent", "claude-code/2.1.183")
        .send()
        .await
    else {
        return vec![];
    };
    if !response.status().is_success() {
        return vec![];
    }
    response
        .json::<Value>()
        .await
        .map(|v| claude_windows(&v))
        .unwrap_or_default()
}

async fn codex_usage(client: &reqwest::Client) -> Vec<QuotaWindow> {
    let Some(home) = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|p| p.join(".codex")))
    else {
        return vec![];
    };
    let Some(auth) = credential_json(&home.join("auth.json")) else {
        return vec![];
    };
    let (Some(token), Some(account)) = (
        auth["tokens"]["access_token"].as_str(),
        auth["tokens"]["account_id"].as_str(),
    ) else {
        return vec![];
    };
    let Ok(response) = client
        .get("https://chatgpt.com/backend-api/wham/usage")
        .bearer_auth(token)
        .header("chatgpt-account-id", account)
        .header("originator", "codex_cli_rs")
        .header("user-agent", "codex_cli_rs/0.21.0")
        .send()
        .await
    else {
        return vec![];
    };
    if !response.status().is_success() {
        return vec![];
    }
    let Ok(value) = response.json::<Value>().await else {
        return vec![];
    };
    ["primary_window", "secondary_window"]
        .into_iter()
        .filter_map(|key| {
            let item = &value["rate_limit"][key];
            let used = item["used_percent"].as_f64()?;
            let seconds = item["limit_window_seconds"].as_u64().unwrap_or(0);
            let unstarted = seconds > 0
                && item["reset_after_seconds"]
                    .as_u64()
                    .is_some_and(|n| n >= seconds);
            Some(QuotaWindow {
                harness: Source::Codex,
                label: duration_label(seconds / 60),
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

#[tauri::command]
pub async fn get_quota_windows(app: tauri::AppHandle) -> Vec<QuotaWindow> {
    let settings = app
        .path()
        .app_config_dir()
        .ok()
        .map(|p| discovery::load_settings(&p))
        .unwrap_or_default();
    let (_, dirs, _, _) = discovery::effective_dirs(&settings);
    let (mut codex, token) =
        tokio::task::spawn_blocking(move || (local_codex(&dirs), claude_token()))
            .await
            .unwrap_or_default();
    let Ok(client) = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(8))
        .build()
    else {
        return codex;
    };
    let claude = claude_usage(&client, token).await;
    if codex.is_empty() {
        codex = codex_usage(&client).await;
    }
    codex.extend(claude);
    codex
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
        assert_eq!(windows[0].label, "weekly Opus");
        let fallback = json!({"five_hour":{"utilization": 40.0}});
        assert_eq!(claude_windows(&fallback)[0].used_percent, 40.0);
    }
}
