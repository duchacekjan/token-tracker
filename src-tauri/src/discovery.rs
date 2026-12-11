use crate::model::Source;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetChartStyle {
    #[default]
    ProgressBar,
    Donut,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetCollapsedStyle {
    #[default]
    Ring,
    Bar,
    Percentage,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetCollapsedOrientation {
    #[default]
    TopToBottom,
    BottomToTop,
    Upright,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetCollapsedValue {
    #[default]
    Session,
    Weekly,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateCheckInterval {
    #[default]
    Hourly,
    EverySixHours,
    Daily,
    Off,
}

impl UpdateCheckInterval {
    pub fn duration(self) -> Option<std::time::Duration> {
        match self {
            Self::Hourly => Some(std::time::Duration::from_secs(60 * 60)),
            Self::EverySixHours => Some(std::time::Duration::from_secs(6 * 60 * 60)),
            Self::Daily => Some(std::time::Duration::from_secs(24 * 60 * 60)),
            Self::Off => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetThresholds {
    pub warning: u8,
    pub critical: u8,
    pub blocked: u8,
}

impl Default for WidgetThresholds {
    fn default() -> Self {
        Self {
            warning: 75,
            critical: 90,
            blocked: 100,
        }
    }
}

impl WidgetThresholds {
    fn is_valid(&self) -> bool {
        self.warning < self.critical && self.critical < self.blocked && self.blocked <= 100
    }
}

#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct BillingCycleStarts {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claude: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codex: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gemini: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub antigravity: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub extra_claude_dirs: Vec<String>,
    pub extra_codex_dirs: Vec<String>,
    #[serde(default)]
    pub extra_gemini_dirs: Vec<String>,
    #[serde(default)]
    pub extra_antigravity_dirs: Vec<String>,
    #[serde(default)]
    pub widget_chart_style: WidgetChartStyle,
    #[serde(default)]
    pub widget_show_remaining: bool,
    #[serde(default)]
    pub background_mode: bool,
    #[serde(default)]
    pub update_check_interval: UpdateCheckInterval,
    #[serde(default = "default_widget_harnesses")]
    pub widget_harnesses: Vec<Source>,
    #[serde(default)]
    pub widget_thresholds: WidgetThresholds,
    #[serde(default)]
    pub widget_collapsed_style: WidgetCollapsedStyle,
    #[serde(default)]
    pub widget_collapsed_orientation: WidgetCollapsedOrientation,
    #[serde(default)]
    pub widget_collapsed_value: WidgetCollapsedValue,
    #[serde(default = "default_widget_follow_active_screen")]
    pub widget_follow_active_screen: bool,
    #[serde(default)]
    pub billing_cycle_starts: BillingCycleStarts,
}

fn default_widget_harnesses() -> Vec<Source> {
    vec![
        Source::Claude,
        Source::Codex,
        Source::Gemini,
        Source::Antigravity,
    ]
}

fn default_widget_follow_active_screen() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            extra_claude_dirs: Vec::new(),
            extra_codex_dirs: Vec::new(),
            extra_gemini_dirs: Vec::new(),
            extra_antigravity_dirs: Vec::new(),
            widget_chart_style: WidgetChartStyle::default(),
            widget_show_remaining: false,
            background_mode: false,
            update_check_interval: UpdateCheckInterval::default(),
            widget_harnesses: default_widget_harnesses(),
            widget_thresholds: WidgetThresholds::default(),
            widget_collapsed_style: WidgetCollapsedStyle::default(),
            widget_collapsed_orientation: WidgetCollapsedOrientation::default(),
            widget_collapsed_value: WidgetCollapsedValue::default(),
            widget_follow_active_screen: true,
            billing_cycle_starts: BillingCycleStarts::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub settings: Settings,
    pub claude_dirs: Vec<String>,
    pub codex_dirs: Vec<String>,
    pub gemini_dirs: Vec<String>,
    pub antigravity_dirs: Vec<String>,
    pub pricing: crate::pricing::PricingStatus,
}

/// Keep only existing dirs, dedupe, preserve order.
fn existing_dedup(candidates: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for c in candidates {
        if c.is_dir() && !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

fn claude_dirs_from(home: Option<PathBuf>, env: Option<String>) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    match env.filter(|v| !v.trim().is_empty()) {
        Some(v) => {
            for entry in v.split(',').map(str::trim).filter(|e| !e.is_empty()) {
                candidates.push(PathBuf::from(entry).join("projects"));
            }
        }
        None => {
            if let Some(h) = home {
                candidates.push(h.join(".config").join("claude").join("projects"));
                candidates.push(h.join(".claude").join("projects"));
            }
        }
    }
    existing_dedup(candidates)
}

fn codex_dirs_from(home: Option<PathBuf>, env: Option<String>) -> Vec<PathBuf> {
    let base = match env.filter(|v| !v.trim().is_empty()) {
        Some(v) => PathBuf::from(v.trim()),
        None => match home {
            Some(h) => h.join(".codex"),
            None => return vec![],
        },
    };
    existing_dedup(vec![base.join("sessions"), base.join("archived_sessions")])
}

fn gemini_dirs_from(home: Option<PathBuf>, env: Option<String>) -> Vec<PathBuf> {
    let base = match env.filter(|v| !v.trim().is_empty()) {
        Some(v) => PathBuf::from(v.trim()),
        None => match home {
            Some(h) => h,
            None => return vec![],
        },
    };
    existing_dedup(vec![base.join(".gemini").join("tmp")])
}

fn antigravity_dirs_from(home: Option<PathBuf>) -> Vec<PathBuf> {
    let Some(h) = home else { return vec![] };
    existing_dedup(vec![
        h.join(".gemini").join("antigravity"),
        h.join(".gemini").join("antigravity-acp"),
    ])
}

pub fn default_claude_dirs() -> Vec<PathBuf> {
    claude_dirs_from(dirs::home_dir(), std::env::var("CLAUDE_CONFIG_DIR").ok())
}

pub fn default_codex_dirs() -> Vec<PathBuf> {
    codex_dirs_from(dirs::home_dir(), std::env::var("CODEX_HOME").ok())
}

/// Defaults plus existing user-configured extras, deduped: (claude, codex, gemini, antigravity).
pub fn effective_dirs(
    settings: &Settings,
) -> (Vec<PathBuf>, Vec<PathBuf>, Vec<PathBuf>, Vec<PathBuf>) {
    fn merge(mut base: Vec<PathBuf>, extras: &[String]) -> Vec<PathBuf> {
        base.extend(extras.iter().map(PathBuf::from));
        existing_dedup(base)
    }
    let home = dirs::home_dir();
    (
        merge(default_claude_dirs(), &settings.extra_claude_dirs),
        merge(default_codex_dirs(), &settings.extra_codex_dirs),
        merge(
            gemini_dirs_from(home.clone(), std::env::var("GEMINI_CLI_HOME").ok()),
            &settings.extra_gemini_dirs,
        ),
        merge(
            antigravity_dirs_from(home),
            &settings.extra_antigravity_dirs,
        ),
    )
}

pub fn find_jsonl(dirs: &[PathBuf]) -> Vec<PathBuf> {
    find_files(dirs, &["jsonl"])
}

/// Codex rollouts: `.jsonl` plus zstd-compressed `.jsonl.zst`.
pub fn find_codex(dirs: &[PathBuf]) -> Vec<PathBuf> {
    find_files(dirs, &["jsonl", "zst"])
        .into_iter()
        .filter(|p| {
            let name = p.to_string_lossy().to_ascii_lowercase();
            name.ends_with(".jsonl") || name.ends_with(".jsonl.zst")
        })
        .collect()
}

/// Recursive file walk keeping files whose extension matches any of `exts` (case-insensitive).
pub fn find_files(dirs: &[PathBuf], exts: &[&str]) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = Vec::new();
    for dir in dirs {
        for entry in walkdir::WalkDir::new(dir)
            .follow_links(false)
            .into_iter()
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let matches = entry
                .path()
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| exts.iter().any(|x| e.eq_ignore_ascii_case(x)));
            if matches {
                files.push(entry.into_path());
            }
        }
    }
    files.sort();
    files.dedup();
    files
}

/// Exactly `YYYY-MM-DD` (10 bytes, ASCII digits, dashes at 4 and 7) and a valid calendar date.
fn is_strict_cycle_date(d: &str) -> bool {
    let b = d.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
        && NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok()
}

pub fn load_settings(config_dir: &Path) -> Settings {
    std::fs::read_to_string(config_dir.join("settings.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|mut value| {
            if let Some(settings) = value.as_object_mut() {
                if let Some(thresholds) = settings.get("widgetThresholds") {
                    let valid = serde_json::from_value::<WidgetThresholds>(thresholds.clone())
                        .is_ok_and(|thresholds| thresholds.is_valid());
                    if !valid {
                        settings.remove("widgetThresholds");
                    }
                }
                for key in [
                    "widgetCollapsedStyle",
                    "widgetCollapsedOrientation",
                    "widgetCollapsedValue",
                ] {
                    if let Some(raw) = settings.get(key) {
                        let valid = match key {
                            "widgetCollapsedStyle" => {
                                serde_json::from_value::<WidgetCollapsedStyle>(raw.clone()).is_ok()
                            }
                            "widgetCollapsedOrientation" => {
                                serde_json::from_value::<WidgetCollapsedOrientation>(raw.clone())
                                    .is_ok()
                            }
                            _ => {
                                serde_json::from_value::<WidgetCollapsedValue>(raw.clone()).is_ok()
                            }
                        };
                        if !valid {
                            settings.remove(key);
                        }
                    }
                }
                if settings
                    .get("widgetFollowActiveScreen")
                    .is_some_and(|raw| !raw.is_boolean())
                {
                    settings.remove("widgetFollowActiveScreen");
                }
                if let Some(raw) = settings.get_mut("billingCycleStarts") {
                    match raw.as_object_mut() {
                        Some(starts) => starts.retain(|key, v| {
                            ["claude", "codex", "gemini", "antigravity"].contains(&key.as_str())
                                && v.as_str().is_some_and(is_strict_cycle_date)
                        }),
                        None => {
                            settings.remove("billingCycleStarts");
                        }
                    }
                }
            }
            serde_json::from_value(value).ok()
        })
        .unwrap_or_default()
}

pub fn save_settings(config_dir: &Path, s: &Settings) -> anyhow::Result<()> {
    anyhow::ensure!(
        s.widget_thresholds.is_valid(),
        "Widget thresholds must satisfy 0 ≤ warning < critical < blocked ≤ 100"
    );
    std::fs::create_dir_all(config_dir)?;
    let json = serde_json::to_string_pretty(s)?;
    let tmp = config_dir.join("settings.json.tmp");
    std::fs::write(&tmp, json)?;
    if let Err(e) = std::fs::rename(&tmp, config_dir.join("settings.json")) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn mk(p: &Path) -> PathBuf {
        fs::create_dir_all(p).unwrap();
        p.to_path_buf()
    }

    #[test]
    fn claude_env_single() {
        let t = tempdir().unwrap();
        let a = mk(&t.path().join("a/projects"));
        let r = claude_dirs_from(None, Some(t.path().join("a").to_string_lossy().into()));
        assert_eq!(r, vec![a]);
    }

    #[test]
    fn claude_env_comma_separated() {
        let t = tempdir().unwrap();
        let a = mk(&t.path().join("a/projects"));
        let b = mk(&t.path().join("b/projects"));
        let env = format!(
            "{}, {},{}",
            t.path().join("a").display(),
            t.path().join("b").display(),
            t.path().join("a").display()
        );
        assert_eq!(claude_dirs_from(None, Some(env)), vec![a, b]);
    }

    #[test]
    fn claude_empty_env_falls_back_to_home() {
        let t = tempdir().unwrap();
        let a = mk(&t.path().join(".config").join("claude").join("projects"));
        let r = claude_dirs_from(Some(t.path().to_path_buf()), Some("".into()));
        assert_eq!(r, vec![a]);
    }

    #[test]
    fn claude_home_both_locations() {
        let t = tempdir().unwrap();
        let a = mk(&t.path().join(".config").join("claude").join("projects"));
        let b = mk(&t.path().join(".claude").join("projects"));
        let r = claude_dirs_from(Some(t.path().to_path_buf()), None);
        assert_eq!(r, vec![a, b]);
    }

    #[test]
    fn nonexistent_filtered() {
        let t = tempdir().unwrap();
        assert!(claude_dirs_from(Some(t.path().to_path_buf()), None).is_empty());
        let env = t.path().join("nope").to_string_lossy().into_owned();
        assert!(claude_dirs_from(None, Some(env)).is_empty());
        assert!(codex_dirs_from(Some(t.path().to_path_buf()), None).is_empty());
        assert!(codex_dirs_from(None, None).is_empty());
    }

    #[test]
    fn codex_home_with_archived() {
        let t = tempdir().unwrap();
        let s = mk(&t.path().join(".codex/sessions"));
        let a = mk(&t.path().join(".codex/archived_sessions"));
        let r = codex_dirs_from(Some(t.path().to_path_buf()), None);
        assert_eq!(r, vec![s, a]);
    }

    #[test]
    fn codex_env_override() {
        let t = tempdir().unwrap();
        let a = mk(&t.path().join("x/archived_sessions"));
        let env = t.path().join("x").to_string_lossy().into_owned();
        let r = codex_dirs_from(Some(PathBuf::from("/nonexistent")), Some(env));
        assert_eq!(r, vec![a]);
    }

    #[test]
    fn gemini_home_default_and_env() {
        let t = tempdir().unwrap();
        let a = mk(&t.path().join("h/.gemini/tmp"));
        let b = mk(&t.path().join("e/.gemini/tmp"));
        assert_eq!(
            gemini_dirs_from(Some(t.path().join("h")), None),
            vec![a.clone()]
        );
        assert_eq!(
            gemini_dirs_from(Some(t.path().join("h")), Some(" ".into())),
            vec![a]
        );
        let env = t.path().join("e").to_string_lossy().into_owned();
        let r = gemini_dirs_from(Some(t.path().join("h")), Some(env));
        assert_eq!(r, vec![b]);
        assert!(gemini_dirs_from(None, None).is_empty());
    }

    #[test]
    fn antigravity_defaults_filter_missing() {
        let t = tempdir().unwrap();
        assert!(antigravity_dirs_from(Some(t.path().to_path_buf())).is_empty());
        let a = mk(&t.path().join(".gemini/antigravity"));
        assert_eq!(
            antigravity_dirs_from(Some(t.path().to_path_buf())),
            vec![a.clone()]
        );
        let b = mk(&t.path().join(".gemini/antigravity-acp"));
        assert_eq!(
            antigravity_dirs_from(Some(t.path().to_path_buf())),
            vec![a, b]
        );
        assert!(antigravity_dirs_from(None).is_empty());
    }

    #[test]
    fn find_files_multiple_exts() {
        let t = tempdir().unwrap();
        fs::write(t.path().join("a.json"), "").unwrap();
        fs::write(t.path().join("b.JSONL"), "").unwrap();
        fs::write(t.path().join("c.txt"), "").unwrap();
        let r = find_files(&[t.path().to_path_buf()], &["jsonl", "json"]);
        assert_eq!(r, vec![t.path().join("a.json"), t.path().join("b.JSONL")]);
    }

    #[test]
    fn find_jsonl_recursive_filtered_sorted() {
        let t = tempdir().unwrap();
        let root = mk(&t.path().join("r"));
        mk(&root.join("sub/deep"));
        fs::write(root.join("b.jsonl"), "").unwrap();
        fs::write(root.join("sub/deep/a.JSONL"), "").unwrap();
        fs::write(root.join("sub/c.json"), "").unwrap();
        fs::write(root.join("d.txt"), "").unwrap();
        fs::create_dir(root.join("dir.jsonl")).unwrap();
        let r = find_jsonl(&[root.clone(), root.clone(), t.path().join("missing")]);
        assert_eq!(r, vec![root.join("b.jsonl"), root.join("sub/deep/a.JSONL")]);
    }

    #[test]
    fn settings_roundtrip() {
        let t = tempdir().unwrap();
        let dir = t.path().join("cfg/nested");
        let s = Settings {
            extra_claude_dirs: vec!["/a".into()],
            extra_gemini_dirs: vec![],
            extra_antigravity_dirs: vec![],
            extra_codex_dirs: vec!["/b".into(), "/c".into()],
            update_check_interval: UpdateCheckInterval::Off,
            ..Default::default()
        };
        save_settings(&dir, &s).unwrap();
        let l = load_settings(&dir);
        assert_eq!(l.extra_claude_dirs, s.extra_claude_dirs);
        assert_eq!(l.extra_codex_dirs, s.extra_codex_dirs);
        assert_eq!(l.update_check_interval, UpdateCheckInterval::Off);
        assert!(!dir.join("settings.json.tmp").exists());
    }

    #[test]
    fn update_check_intervals_match_preferences() {
        use std::time::Duration;
        assert_eq!(
            UpdateCheckInterval::Hourly.duration(),
            Some(Duration::from_secs(3600))
        );
        assert_eq!(
            UpdateCheckInterval::EverySixHours.duration(),
            Some(Duration::from_secs(21600))
        );
        assert_eq!(
            UpdateCheckInterval::Daily.duration(),
            Some(Duration::from_secs(86400))
        );
        assert_eq!(UpdateCheckInterval::Off.duration(), None);
    }

    #[test]
    fn old_settings_keep_directories_and_default_widget_options() {
        let settings: Settings =
            serde_json::from_str(r#"{"extraClaudeDirs":["/claude"],"extraCodexDirs":["/codex"]}"#)
                .unwrap();
        assert_eq!(settings.extra_claude_dirs, vec!["/claude"]);
        assert_eq!(settings.extra_codex_dirs, vec!["/codex"]);
        assert!(matches!(
            settings.widget_chart_style,
            WidgetChartStyle::ProgressBar
        ));
        assert!(!settings.widget_show_remaining);
        assert!(!settings.background_mode);
        assert_eq!(settings.update_check_interval, UpdateCheckInterval::Hourly);
        assert_eq!(settings.widget_harnesses, default_widget_harnesses());
        assert_eq!(settings.widget_thresholds, WidgetThresholds::default());
        assert_eq!(settings.widget_collapsed_style, WidgetCollapsedStyle::Ring);
        assert_eq!(
            settings.widget_collapsed_orientation,
            WidgetCollapsedOrientation::TopToBottom
        );
        assert_eq!(
            settings.widget_collapsed_value,
            WidgetCollapsedValue::Session
        );
        assert!(settings.widget_follow_active_screen);
        assert_eq!(
            Settings::default().widget_harnesses,
            default_widget_harnesses()
        );
    }

    #[test]
    fn collapsed_widget_settings_roundtrip() {
        let settings: Settings = serde_json::from_str(
            r#"{"extraClaudeDirs":[],"extraCodexDirs":[],"widgetCollapsedStyle":"percentage","widgetCollapsedOrientation":"bottom_to_top","widgetCollapsedValue":"weekly","widgetFollowActiveScreen":false}"#,
        )
        .unwrap();
        assert_eq!(
            settings.widget_collapsed_style,
            WidgetCollapsedStyle::Percentage
        );
        assert_eq!(
            settings.widget_collapsed_orientation,
            WidgetCollapsedOrientation::BottomToTop
        );
        assert_eq!(
            settings.widget_collapsed_value,
            WidgetCollapsedValue::Weekly
        );
        assert!(!settings.widget_follow_active_screen);

        let t = tempdir().unwrap();
        save_settings(t.path(), &settings).unwrap();
        let l = load_settings(t.path());
        assert_eq!(l.widget_collapsed_style, WidgetCollapsedStyle::Percentage);
        assert_eq!(
            l.widget_collapsed_orientation,
            WidgetCollapsedOrientation::BottomToTop
        );
        assert_eq!(l.widget_collapsed_value, WidgetCollapsedValue::Weekly);
        assert!(!l.widget_follow_active_screen);
    }

    #[test]
    fn invalid_collapsed_widget_settings_fall_back_to_defaults() {
        let t = tempdir().unwrap();
        fs::write(
            t.path().join("settings.json"),
            r#"{"extraClaudeDirs":[],"extraCodexDirs":[],"widgetShowRemaining":true,"widgetCollapsedStyle":"hex","widgetCollapsedOrientation":3,"widgetCollapsedValue":"monthly","widgetFollowActiveScreen":"yes"}"#,
        )
        .unwrap();
        let l = load_settings(t.path());
        assert!(l.widget_show_remaining);
        assert_eq!(l.widget_collapsed_style, WidgetCollapsedStyle::Ring);
        assert_eq!(
            l.widget_collapsed_orientation,
            WidgetCollapsedOrientation::TopToBottom
        );
        assert_eq!(l.widget_collapsed_value, WidgetCollapsedValue::Session);
        assert!(l.widget_follow_active_screen);
    }

    #[test]
    fn empty_widget_harness_selection_roundtrips() {
        let t = tempdir().unwrap();
        let settings = Settings {
            widget_harnesses: Vec::new(),
            ..Default::default()
        };
        save_settings(t.path(), &settings).unwrap();
        assert!(load_settings(t.path()).widget_harnesses.is_empty());
    }

    #[test]
    fn widget_thresholds_roundtrip_and_reject_invalid_values() {
        let t = tempdir().unwrap();
        let mut settings = Settings {
            widget_thresholds: WidgetThresholds {
                warning: 60,
                critical: 80,
                blocked: 95,
            },
            ..Default::default()
        };
        save_settings(t.path(), &settings).unwrap();
        assert_eq!(
            load_settings(t.path()).widget_thresholds,
            settings.widget_thresholds
        );
        settings.widget_thresholds.critical = 60;
        assert!(save_settings(t.path(), &settings).is_err());
        assert_eq!(load_settings(t.path()).widget_thresholds.critical, 80);
        settings.widget_thresholds.critical = 80;
        settings.widget_thresholds.blocked = 101;
        assert!(save_settings(t.path(), &settings).is_err());
    }

    #[test]
    fn invalid_persisted_thresholds_preserve_other_settings() {
        let t = tempdir().unwrap();
        for thresholds in [
            r#"{"warning":90,"critical":80,"blocked":100}"#,
            r#"{"warning":75,"critical":90,"blocked":300}"#,
            "null",
        ] {
            let json = format!(
                r#"{{"extraClaudeDirs":["/claude"],"extraCodexDirs":[],"widgetThresholds":{thresholds}}}"#
            );
            fs::write(t.path().join("settings.json"), json).unwrap();
            let settings = load_settings(t.path());
            assert_eq!(settings.extra_claude_dirs, vec!["/claude"]);
            assert_eq!(settings.widget_thresholds, WidgetThresholds::default());
        }
    }

    #[test]
    fn settings_missing_or_invalid_is_default() {
        let t = tempdir().unwrap();
        let l = load_settings(t.path());
        assert!(l.extra_claude_dirs.is_empty() && l.extra_codex_dirs.is_empty());
        fs::write(t.path().join("settings.json"), "{not json").unwrap();
        let l = load_settings(t.path());
        assert!(l.extra_claude_dirs.is_empty() && l.extra_codex_dirs.is_empty());
    }

    #[test]
    fn effective_dirs_merges_and_dedups() {
        let t = tempdir().unwrap();
        let x = mk(&t.path().join("x"));
        let y = mk(&t.path().join("y"));
        let s = Settings {
            extra_claude_dirs: vec![
                x.to_string_lossy().into(),
                x.to_string_lossy().into(),
                t.path().join("missing").to_string_lossy().into(),
            ],
            extra_gemini_dirs: vec![],
            extra_antigravity_dirs: vec![],
            extra_codex_dirs: vec![y.to_string_lossy().into()],
            ..Default::default()
        };
        let (c, d, _, _) = effective_dirs(&s);
        assert_eq!(c.iter().filter(|p| **p == x).count(), 1);
        assert!(!c.iter().any(|p| p.ends_with("missing")));
        assert!(d.contains(&y));
        // defaults come first
        let defaults = default_claude_dirs();
        assert_eq!(&c[..defaults.len()], &defaults[..]);
    }

    #[test]
    fn billing_cycle_starts_roundtrip() {
        let t = tempdir().unwrap();
        let mut s = Settings::default();
        s.billing_cycle_starts.claude = NaiveDate::from_ymd_opt(2026, 3, 5);
        s.billing_cycle_starts.codex = NaiveDate::from_ymd_opt(2026, 1, 31);
        save_settings(t.path(), &s).unwrap();
        let raw = fs::read_to_string(t.path().join("settings.json")).unwrap();
        assert!(raw.contains("\"claude\": \"2026-03-05\""));
        assert!(!raw.contains("\"gemini\":"));
        assert_eq!(
            load_settings(t.path()).billing_cycle_starts,
            s.billing_cycle_starts
        );
    }

    #[test]
    fn billing_cycle_starts_missing_is_default() {
        let t = tempdir().unwrap();
        fs::write(
            t.path().join("settings.json"),
            r#"{"extraClaudeDirs":["/a"],"extraCodexDirs":[]}"#,
        )
        .unwrap();
        let s = load_settings(t.path());
        assert_eq!(s.billing_cycle_starts, BillingCycleStarts::default());
        assert_eq!(s.extra_claude_dirs, vec!["/a".to_string()]);
    }

    #[test]
    fn billing_cycle_starts_invalid_entries_dropped() {
        let t = tempdir().unwrap();
        fs::write(
            t.path().join("settings.json"),
            r#"{"extraClaudeDirs":["/a"],"extraCodexDirs":[],"backgroundMode":true,
"billingCycleStarts":{"claude":"2026-02-30","codex":5,"gemini":"x","antigravity":"2026-04-01","bogus":"2026-04-01"}}"#,
        )
        .unwrap();
        let s = load_settings(t.path());
        assert_eq!(
            s.billing_cycle_starts,
            BillingCycleStarts {
                antigravity: NaiveDate::from_ymd_opt(2026, 4, 1),
                ..Default::default()
            }
        );
        assert!(s.background_mode);
        assert_eq!(s.extra_claude_dirs, vec!["/a".to_string()]);
    }

    #[test]
    fn billing_cycle_starts_requires_strict_shape() {
        let t = tempdir().unwrap();
        fs::write(
            t.path().join("settings.json"),
            r#"{"extraClaudeDirs":[],"extraCodexDirs":[],"billingCycleStarts":{"claude":"2026-3-5","codex":"2026-03-05"}}"#,
        )
        .unwrap();
        let s = load_settings(t.path());
        assert_eq!(s.billing_cycle_starts.claude, None);
        assert_eq!(
            s.billing_cycle_starts.codex,
            NaiveDate::from_ymd_opt(2026, 3, 5)
        );
    }

    #[test]
    fn billing_cycle_starts_non_object_is_empty() {
        let t = tempdir().unwrap();
        fs::write(
            t.path().join("settings.json"),
            r#"{"extraClaudeDirs":["/a"],"extraCodexDirs":[],"billingCycleStarts":"2026-01-01"}"#,
        )
        .unwrap();
        let s = load_settings(t.path());
        assert_eq!(s.billing_cycle_starts, BillingCycleStarts::default());
        assert_eq!(s.extra_claude_dirs, vec!["/a".to_string()]);
    }
}
