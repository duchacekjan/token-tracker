mod cli;
mod config;
mod package;

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

static LOCK: Mutex<()> = Mutex::new(());
static HELPER: &[u8] = include_bytes!(env!("TOKEN_TRACKER_HOOK_BIN"));

#[derive(Serialize)]
pub(crate) struct HookResult {
    status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
}

fn paths(source: &str) -> anyhow::Result<(PathBuf, PathBuf, PathBuf)> {
    let home = dirs::home_dir().ok_or_else(|| anyhow::anyhow!("Home directory unavailable"))?;
    let base = home.join(".token-tracker").join("bin");
    let name = if cfg!(windows) {
        "token-tracker-hook.exe"
    } else {
        "token-tracker-hook"
    };
    let config = match source {
        "codex" => std::env::var_os("CODEX_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".codex"))
            .join("hooks.json"),
        "claude" => std::env::var_os("CLAUDE_CONFIG_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".claude"))
            .join("settings.json"),
        _ => anyhow::bail!("Unknown harness"),
    };
    Ok((
        config,
        base.join(name),
        base.join("token-tracker-hook.sha256"),
    ))
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn safe(path: &Path) -> anyhow::Result<()> {
    for component in path.ancestors() {
        match std::fs::symlink_metadata(component) {
            Ok(m) if m.file_type().is_symlink() => {
                anyhow::bail!("Symbolic links are not supported: {}", component.display())
            }
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    Ok(())
}
fn read(path: &Path) -> anyhow::Result<Option<Vec<u8>>> {
    safe(path)?;
    match std::fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
fn write(path: &Path, bytes: &[u8], executable: bool) -> anyhow::Result<()> {
    write_checked(path, bytes, executable, None)
}
fn write_checked(
    path: &Path,
    bytes: &[u8],
    executable: bool,
    expected: Option<&Option<Vec<u8>>>,
) -> anyhow::Result<()> {
    use std::io::Write;
    safe(path)?;
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("Invalid path"))?;
    std::fs::create_dir_all(parent)?;
    safe(path)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tmp.as_file()
            .set_permissions(std::fs::Permissions::from_mode(if executable {
                0o700
            } else {
                0o600
            }))?;
    }
    #[cfg(not(unix))]
    let _ = executable;
    if let Some(expected) = expected {
        if &read(path)? != expected {
            anyhow::bail!("Hook configuration changed during update. Retry.");
        }
    }
    tmp.persist(path)?;
    Ok(())
}
#[cfg(test)]
fn manage_at(
    source: &str,
    action: &str,
    path: &Path,
    other: &Path,
    helper: &Path,
    marker: &Path,
) -> anyhow::Result<&'static str> {
    let input = read(path)?;
    let mut root = match &input {
        Some(bytes) => serde_json::from_slice(bytes)?,
        None => serde_json::json!({}),
    };
    let old = read(helper)?;
    let marker_data = read(marker)?;
    let owned = old.as_ref().is_some_and(|b| {
        b.as_slice() == HELPER
            || marker_data
                .as_ref()
                .is_some_and(|m| hash(b).as_bytes() == m.as_slice())
    });
    let current = config::configure(&mut root, source, helper, "status")?;
    if action == "status" {
        return Ok(
            if current == "installed" && (!owned || old.as_deref() != Some(HELPER)) {
                "outdated"
            } else {
                current
            },
        );
    }
    if action != "install" && action != "uninstall" {
        anyhow::bail!("Unknown action");
    }
    if action == "install" && old.is_some() && !owned {
        anyhow::bail!("Existing helper is not managed by Token Tracker");
    }
    let status = config::configure(&mut root, source, helper, action)?;
    if action == "install" {
        if old.as_deref() != Some(HELPER) {
            write(helper, HELPER, true)?;
        }
        if marker_data.as_deref() != Some(hash(HELPER).as_bytes()) {
            write(marker, hash(HELPER).as_bytes(), false)?;
        }
    }
    if action == "install" || input.is_some() {
        write_checked(
            path,
            &serde_json::to_vec_pretty(&root)?,
            false,
            Some(&input),
        )?;
    }
    if action == "uninstall" && status == "missing" && owned {
        let other_source = if source == "codex" { "claude" } else { "codex" };
        let other_clear = (|| -> anyhow::Result<bool> {
            let mut value = match read(other)? {
                Some(bytes) => serde_json::from_slice(&bytes)?,
                None => serde_json::json!({}),
            };
            Ok(config::configure(&mut value, other_source, helper, "status")? == "missing")
        })()
        .unwrap_or(false);
        if other_clear {
            safe(helper)?;
            std::fs::remove_file(helper)?;
            if read(marker)?.is_some() {
                std::fs::remove_file(marker)?;
            }
        }
    }
    Ok(status)
}
fn clear_activity(dir: &Path, source: &str) -> anyhow::Result<()> {
    safe(dir)?;
    let entries = match std::fs::read_dir(dir) {
        Ok(v) => v,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(stem) = path.file_stem().and_then(|v| v.to_str()) else {
            continue;
        };
        if path.extension().and_then(|v| v.to_str()) != Some("json")
            || stem.len() != 64
            || !stem.bytes().all(|b| b.is_ascii_hexdigit())
        {
            continue;
        }
        let Some(bytes) = read(&path)? else { continue };
        if bytes.len() > 8192 {
            continue;
        }
        let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        if value["source"] != source {
            continue;
        }
        let metadata = dir.join(format!(".{stem}.state"));
        safe(&metadata)?;
        std::fs::remove_file(&path)?;
        match std::fs::remove_file(metadata) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}
fn manage(source: &str, action: &str) -> anyhow::Result<&'static str> {
    let (path, helper, marker) = paths(source)?;
    let home = dirs::home_dir().ok_or_else(|| anyhow::anyhow!("Home directory unavailable"))?;
    let market = home.join(".token-tracker/plugins").join(source);
    let input = read(&path)?;
    let mut legacy = match &input {
        Some(data) => serde_json::from_slice(data)?,
        None => serde_json::json!({}),
    };
    let legacy_status = config::configure(&mut legacy, source, &helper, "status")?;
    let old = read(&helper)?;
    let marker_data = read(&marker)?;
    let owned = old.as_ref().is_some_and(|b| {
        b.as_slice() == HELPER
            || marker_data
                .as_ref()
                .is_some_and(|m| hash(b).as_bytes() == m.as_slice())
    });
    let installed = cli::installed(source, &market)?;
    match action {
        "status" => Ok(
            if legacy_status != "missing"
                || (installed
                    && (!owned
                        || old.as_deref() != Some(HELPER)
                        || !package::current(source, &market, &helper)?))
            {
                "outdated"
            } else if installed {
                "installed"
            } else {
                "missing"
            },
        ),
        "install" => {
            if old.is_some() && !owned {
                anyhow::bail!("Existing helper is not managed by Token Tracker");
            }
            write(&helper, HELPER, true)?;
            write(&marker, hash(HELPER).as_bytes(), false)?;
            package::generate(source, &market, &helper)?;
            cli::install(source, &market)?;
            if legacy_status != "missing" {
                let input = read(&path)?;
                legacy = match &input {
                    Some(data) => serde_json::from_slice(data)?,
                    None => serde_json::json!({}),
                };
                config::configure(&mut legacy, source, &helper, "uninstall")?;
                write_checked(
                    &path,
                    &serde_json::to_vec_pretty(&legacy)?,
                    false,
                    Some(&input),
                )?;
            }
            Ok("installed")
        }
        "uninstall" => {
            if installed {
                cli::uninstall(source, &market)?;
            }
            if legacy_status != "missing" {
                let input = read(&path)?;
                legacy = match &input {
                    Some(data) => serde_json::from_slice(data)?,
                    None => serde_json::json!({}),
                };
                config::configure(&mut legacy, source, &helper, "uninstall")?;
                write_checked(
                    &path,
                    &serde_json::to_vec_pretty(&legacy)?,
                    false,
                    Some(&input),
                )?;
            }
            clear_activity(&home.join(".token-tracker/activity"), source)?;
            Ok("missing")
        }
        _ => anyhow::bail!("Unknown action"),
    }
}
#[tauri::command]
pub(crate) async fn activity_hooks(action: String, source: String) -> HookResult {
    match tauri::async_runtime::spawn_blocking(move || {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        manage(&source, &action)
    })
    .await
    {
        Ok(Ok(status)) => HookResult {
            status: status.into(),
            message: None,
        },
        Ok(Err(e)) => HookResult {
            status: "error".into(),
            message: Some(e.to_string()),
        },
        Err(e) => HookResult {
            status: "error".into(),
            message: Some(e.to_string()),
        },
    }
}
pub(crate) fn refresh_owned() {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok((_, helper, marker)) = paths("codex") {
        if let (Ok(Some(bytes)), Ok(Some(saved))) = (read(&helper), read(&marker)) {
            if hash(&bytes).as_bytes() == saved && bytes != HELPER {
                if write(&helper, HELPER, true).is_ok() {
                    let _ = write(&marker, hash(HELPER).as_bytes(), false);
                }
            }
        }
    }
}

#[cfg(test)]
mod storage_tests {
    use super::*;
    #[test]
    fn config_conflicts_are_preserved() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let path = root.join("config.json");
        std::fs::write(&path, b"original").unwrap();
        let expected = read(&path).unwrap();
        std::fs::write(&path, b"external change").unwrap();
        assert!(write_checked(&path, b"ours", false, Some(&expected)).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"external change");
    }
    #[test]
    fn cleanup_preserves_other_sources_and_files() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let c = "a".repeat(64);
        let x = "b".repeat(64);
        std::fs::write(root.join(format!("{c}.json")), br#"{"source":"codex"}"#).unwrap();
        std::fs::write(root.join(format!(".{c}.state")), b"metadata").unwrap();
        std::fs::write(root.join(format!("{x}.json")), br#"{"source":"claude"}"#).unwrap();
        std::fs::write(root.join("notes.json"), br#"{"source":"codex"}"#).unwrap();
        clear_activity(&root, "codex").unwrap();
        assert!(!root.join(format!("{c}.json")).exists());
        assert!(!root.join(format!(".{c}.state")).exists());
        assert!(root.join(format!("{x}.json")).exists());
        assert!(root.join("notes.json").exists());
    }
    #[test]
    fn installs_preserves_and_removes_shared_helper() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let codex = root.join("codex/hooks.json");
        let claude = root.join("claude/settings.json");
        let helper = root.join("bin/hook");
        let marker = root.join("bin/hash");
        assert_eq!(
            manage_at("codex", "uninstall", &codex, &claude, &helper, &marker).unwrap(),
            "missing"
        );
        assert!(!codex.exists());
        assert_eq!(
            manage_at("codex", "install", &codex, &claude, &helper, &marker).unwrap(),
            "installed"
        );
        assert_eq!(
            manage_at("claude", "install", &claude, &codex, &helper, &marker).unwrap(),
            "installed"
        );
        manage_at("codex", "uninstall", &codex, &claude, &helper, &marker).unwrap();
        assert!(helper.exists());
        std::fs::write(&codex, b"invalid").unwrap();
        manage_at("claude", "uninstall", &claude, &codex, &helper, &marker).unwrap();
        assert!(helper.exists());
        std::fs::write(&codex, b"{}").unwrap();
        manage_at("claude", "uninstall", &claude, &codex, &helper, &marker).unwrap();
        assert!(!helper.exists());
    }
    #[cfg(unix)]
    #[test]
    fn installed_helper_runs_and_updates_owned_binary() {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let codex = root.join("codex/hooks.json");
        let claude = root.join("claude/settings.json");
        let helper = root.join("bin/hook");
        let marker = root.join("bin/hash");
        manage_at("codex", "install", &codex, &claude, &helper, &marker).unwrap();
        manage_at("claude", "install", &claude, &codex, &helper, &marker).unwrap();
        std::fs::write(&helper, b"old owned helper").unwrap();
        std::fs::write(&marker, hash(b"old owned helper")).unwrap();
        assert_eq!(
            manage_at("claude", "status", &claude, &codex, &helper, &marker).unwrap(),
            "outdated"
        );
        manage_at("claude", "install", &claude, &codex, &helper, &marker).unwrap();
        assert_eq!(std::fs::read(&helper).unwrap(), HELPER);
        let config: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&claude).unwrap()).unwrap();
        let run = |event: &str| {
            let command = config["hooks"][event][0]["hooks"][0]["command"]
                .as_str()
                .unwrap();
            let mut child = Command::new("/bin/sh")
                .args(["-c", command])
                .env("HOME", &root)
                .env("TOKEN_TRACKER_ACTIVITY_PID", std::process::id().to_string())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            write!(child.stdin.take().unwrap(), "{}", serde_json::json!({"session_id":"secret", "cwd":"/tmp/demo", "hook_event_name":event, "prompt":"private"})).unwrap();
            assert!(child.wait_with_output().unwrap().status.success());
        };
        run("UserPromptSubmit");
        let activity = root.join(".token-tracker/activity");
        let record = std::fs::read_dir(&activity)
            .unwrap()
            .filter_map(Result::ok)
            .find(|e| e.path().extension().is_some_and(|x| x == "json"))
            .unwrap();
        let data = std::fs::read_to_string(record.path()).unwrap();
        assert!(data.contains("\"running\""));
        assert!(!data.contains("private"));
        assert!(!data.contains("secret"));
        run("Stop");
        assert!(!record.path().exists());
    }
    #[test]
    fn rejects_unowned_helper_and_recovers_marker() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let path = root.join("hooks.json");
        let other = root.join("other.json");
        let helper = root.join("helper");
        let marker = root.join("marker");
        std::fs::write(&helper, b"unowned").unwrap();
        assert!(manage_at("codex", "install", &path, &other, &helper, &marker).is_err());
        std::fs::write(&helper, HELPER).unwrap();
        manage_at("codex", "install", &path, &other, &helper, &marker).unwrap();
        assert_eq!(std::fs::read(&marker).unwrap(), hash(HELPER).as_bytes());
    }
    #[cfg(unix)]
    #[test]
    fn rejects_symlink() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let link = root.join("link");
        std::os::unix::fs::symlink(&root, &link).unwrap();
        assert!(read(&link.join("file")).is_err());
    }
}
