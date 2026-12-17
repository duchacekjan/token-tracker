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
    manage_with(
        source,
        action,
        &path,
        &helper,
        &marker,
        &market,
        &home,
        cli::installed,
        cli::install,
        cli::uninstall,
    )
}
fn manage_with(
    source: &str,
    action: &str,
    path: &Path,
    helper: &Path,
    marker: &Path,
    market: &Path,
    home: &Path,
    installed_fn: fn(&str, &Path) -> anyhow::Result<bool>,
    install_fn: fn(&str, &Path) -> anyhow::Result<()>,
    uninstall_fn: fn(&str, &Path) -> anyhow::Result<()>,
) -> anyhow::Result<&'static str> {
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
    match action {
        "status" => {
            let installed = if market.exists() {
                installed_fn(source, market)?
            } else {
                false
            };
            Ok(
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
            )
        }
        "install" => {
            if old.is_some() && !owned {
                anyhow::bail!("Existing helper is not managed by Token Tracker");
            }
            write(&helper, HELPER, true)?;
            write(&marker, hash(HELPER).as_bytes(), false)?;
            package::generate(source, &market, &helper)?;
            let config_dir = path
                .parent()
                .ok_or_else(|| anyhow::anyhow!("Invalid client configuration path"))?;
            safe(config_dir)?;
            std::fs::create_dir_all(config_dir)?;
            safe(config_dir)?;
            install_fn(source, market)?;
            if !installed_fn(source, market)? {
                anyhow::bail!("Plugin was not enabled after installation");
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
            Ok("installed")
        }
        "uninstall" => {
            if market.exists() {
                uninstall_fn(source, market)?;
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
    fn legacy_migration_requires_enabled_plugin_and_preserves_other_hooks() {
        fn no(_: &str, _: &Path) -> anyhow::Result<bool> {
            Ok(false)
        }
        fn yes(_: &str, _: &Path) -> anyhow::Result<bool> {
            Ok(true)
        }
        fn ok(_: &str, _: &Path) -> anyhow::Result<()> {
            Ok(())
        }
        fn unavailable(_: &str, _: &Path) -> anyhow::Result<()> {
            panic!("CLI should not run")
        }
        fn unavailable_status(_: &str, _: &Path) -> anyhow::Result<bool> {
            panic!("CLI should not run")
        }
        let d = tempfile::tempdir().unwrap();
        let home = d.path().canonicalize().unwrap();
        let path = home.join("hooks.json");
        let helper = home.join("bin/hook");
        let marker = home.join("bin/hash");
        let market = home.join("market");
        let mut value = serde_json::json!({"other": true});
        config::configure(&mut value, "codex", &helper, "install").unwrap();
        std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(
            manage_with(
                "codex",
                "status",
                &path,
                &helper,
                &marker,
                &market,
                &home,
                unavailable_status,
                unavailable,
                unavailable
            )
            .unwrap(),
            "outdated"
        );
        assert!(manage_with(
            "codex", "install", &path, &helper, &marker, &market, &home, no, ok, ok
        )
        .is_err());
        let mut value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            config::configure(&mut value, "codex", &helper, "status").unwrap(),
            "installed"
        );
        manage_with(
            "codex", "install", &path, &helper, &marker, &market, &home, yes, ok, ok,
        )
        .unwrap();
        let mut value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            config::configure(&mut value, "codex", &helper, "status").unwrap(),
            "missing"
        );
        assert_eq!(value["other"], true);
    }
    #[test]
    fn install_creates_missing_client_config_directory() {
        fn enabled(_: &str, _: &Path) -> anyhow::Result<bool> {
            Ok(true)
        }
        fn ok(_: &str, _: &Path) -> anyhow::Result<()> {
            Ok(())
        }
        let d = tempfile::tempdir().unwrap();
        let home = d.path().canonicalize().unwrap();
        let path = home.join("new-client/hooks.json");
        manage_with(
            "codex",
            "install",
            &path,
            &home.join("bin/hook"),
            &home.join("bin/hash"),
            &home.join("market"),
            &home,
            enabled,
            ok,
            ok,
        )
        .unwrap();
        assert!(path.parent().unwrap().is_dir());
    }
    #[test]
    fn legacy_uninstall_without_market_does_not_call_cli() {
        fn no(_: &str, _: &Path) -> anyhow::Result<bool> {
            panic!("CLI should not run")
        }
        fn op(_: &str, _: &Path) -> anyhow::Result<()> {
            panic!("CLI should not run")
        }
        let d = tempfile::tempdir().unwrap();
        let home = d.path().canonicalize().unwrap();
        let path = home.join("hooks.json");
        let helper = home.join("hook");
        let marker = home.join("hash");
        let market = home.join("market");
        let mut value = serde_json::json!({"other": true});
        config::configure(&mut value, "codex", &helper, "install").unwrap();
        std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(
            manage_with(
                "codex",
                "uninstall",
                &path,
                &helper,
                &marker,
                &market,
                &home,
                no,
                op,
                op
            )
            .unwrap(),
            "missing"
        );
        let mut value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(
            config::configure(&mut value, "codex", &helper, "status").unwrap(),
            "missing"
        );
        assert_eq!(value["other"], true);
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
