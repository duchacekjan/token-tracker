mod config;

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
    tmp.persist(path)?;
    Ok(())
}
fn manage(source: &str, action: &str) -> anyhow::Result<&'static str> {
    let (path, helper, marker) = paths(source)?;
    let mut root = match read(&path)? {
        Some(bytes) => serde_json::from_slice(&bytes)?,
        None => serde_json::json!({}),
    };
    let old = read(&helper)?;
    let marker_data = read(&marker)?;
    let owned = old
        .as_ref()
        .zip(marker_data.as_ref())
        .is_some_and(|(b, m)| hash(b).as_bytes() == m.as_slice());
    let current = config::configure(&mut root, source, &helper, "status")?;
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
    let status = config::configure(&mut root, source, &helper, action)?;
    if action == "install" {
        write(&helper, HELPER, true)?;
        write(&marker, hash(HELPER).as_bytes(), false)?;
    }
    write(&path, &serde_json::to_vec_pretty(&root)?, false)?;
    // Keep the shared helper after uninstall: another harness may still use it.
    Ok(status)
}
#[tauri::command]
pub(crate) fn activity_hooks(action: String, source: String) -> HookResult {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    match manage(&source, &action) {
        Ok(status) => HookResult {
            status: status.into(),
            message: None,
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
