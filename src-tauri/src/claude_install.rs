//! Detect how Claude is installed: `claude` CLI callable from a terminal, Claude Desktop app, or both.
//! "Desktop only" means `claude auth login` is impossible, so the UI must not offer it.

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;

const CACHE_TTL: Duration = Duration::from_secs(5 * 60);
#[cfg(unix)]
const SHELL_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeInstall {
    pub cli_available: bool,
    pub desktop_installed: bool,
    pub desktop_only: bool,
}

impl ClaudeInstall {
    pub fn new(cli_available: bool, desktop_installed: bool) -> Self {
        Self {
            cli_available,
            desktop_installed,
            desktop_only: desktop_installed && !cli_available,
        }
    }
}

static CACHE: Mutex<Option<(Instant, ClaudeInstall)>> = Mutex::new(None);

/// Cached (5 min) detection. Blocking: may spawn a login shell.
pub fn detect_cached() -> ClaudeInstall {
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, install)) = *cache {
        if at.elapsed() < CACHE_TTL {
            return install;
        }
    }
    let install = detect();
    *cache = Some((Instant::now(), install));
    install
}

#[tauri::command]
pub async fn get_claude_install() -> ClaudeInstall {
    tokio::task::spawn_blocking(detect_cached)
        .await
        .unwrap_or_else(|_| ClaudeInstall::new(false, false))
}

fn detect() -> ClaudeInstall {
    ClaudeInstall::new(cli_available(), desktop_installed())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Os {
    Mac,
    Windows,
    Other,
}

impl Os {
    fn current() -> Self {
        if cfg!(target_os = "macos") {
            Os::Mac
        } else if cfg!(windows) {
            Os::Windows
        } else {
            Os::Other
        }
    }
}

/// Executable names tried in each directory.
pub(crate) fn cli_names(os: Os, pathext: Option<&str>) -> Vec<String> {
    if os != Os::Windows {
        return vec!["claude".to_string()];
    }
    let mut names = Vec::new();
    let exts = pathext
        .filter(|v| !v.is_empty())
        .unwrap_or(".COM;.EXE;.BAT;.CMD");
    for ext in exts.split(';').filter(|e| !e.is_empty()) {
        let ext = ext.to_ascii_lowercase();
        if matches!(ext.as_str(), ".exe" | ".cmd" | ".bat") {
            let name = format!("claude{ext}");
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    for fallback in ["claude.exe", "claude.cmd", "claude.bat"] {
        if !names.iter().any(|n| n == fallback) {
            names.push(fallback.to_string());
        }
    }
    names
}

/// Well-known install locations (GUI apps have a minimal PATH, so PATH alone misses these).
pub(crate) fn known_cli_paths(os: Os, home: Option<&Path>, appdata: Option<&Path>) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    match os {
        Os::Windows => {
            if let Some(home) = home {
                paths.push(home.join(".local/bin/claude.exe"));
            }
            if let Some(appdata) = appdata {
                paths.push(appdata.join("npm/claude.cmd"));
            }
        }
        _ => {
            if let Some(home) = home {
                paths.push(home.join(".local/bin/claude"));
                paths.push(home.join(".claude/local/claude"));
            }
            paths.push(PathBuf::from("/opt/homebrew/bin/claude"));
            paths.push(PathBuf::from("/usr/local/bin/claude"));
            if let Some(home) = home {
                paths.push(home.join(".npm-global/bin/claude"));
            }
        }
    }
    paths
}

/// PATH directories x names, then the known paths, in lookup order.
pub(crate) fn cli_candidates(
    path_dirs: &[PathBuf],
    names: &[String],
    known: Vec<PathBuf>,
) -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = path_dirs
        .iter()
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .collect();
    candidates.extend(known);
    candidates
}

/// Last absolute path in `command -v` / `where` output that passes `is_exec`.
/// Aliases and shell functions print non-paths and are ignored.
pub(crate) fn path_from_lookup_output(
    stdout: &str,
    is_exec: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .find(|path| is_exec(path))
}

/// Paths whose existence proves Claude Desktop is installed.
pub(crate) fn desktop_markers(
    os: Os,
    home: Option<&Path>,
    localappdata: Option<&Path>,
    windows_data_dirs: &[PathBuf],
) -> Vec<PathBuf> {
    match os {
        Os::Mac => {
            let mut markers = vec![PathBuf::from("/Applications/Claude.app")];
            if let Some(home) = home {
                markers.push(home.join("Applications/Claude.app"));
                markers.push(home.join("Library/Application Support/Claude/config.json"));
            }
            markers
        }
        Os::Windows => {
            let mut markers = Vec::new();
            if let Some(local) = localappdata {
                markers.push(local.join("AnthropicClaude"));
            }
            markers.extend(windows_data_dirs.iter().map(|d| d.join("config.json")));
            markers
        }
        Os::Other => Vec::new(),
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
        true
    }
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn desktop_installed() -> bool {
    let os = Os::current();
    let home = dirs::home_dir();
    let localappdata = env_path("LOCALAPPDATA");
    let data_dirs = if os == Os::Windows {
        crate::desktop_token::windows_claude_dirs()
    } else {
        Vec::new()
    };
    desktop_markers(os, home.as_deref(), localappdata.as_deref(), &data_dirs)
        .iter()
        .any(|path| path.exists())
}

fn cli_available() -> bool {
    let os = Os::current();
    let home = dirs::home_dir();
    let appdata = env_path("APPDATA");
    let path_dirs = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .unwrap_or_default();
    let pathext = std::env::var("PATHEXT").ok();
    let candidates = cli_candidates(
        &path_dirs,
        &cli_names(os, pathext.as_deref()),
        known_cli_paths(os, home.as_deref(), appdata.as_deref()),
    );
    if candidates.iter().any(|path| is_executable(path)) {
        return true;
    }
    lookup_via_shell(os).is_some()
}

#[cfg(unix)]
fn lookup_via_shell(_os: Os) -> Option<PathBuf> {
    let shell = std::env::var_os("SHELL")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| OsString::from("/bin/zsh"));
    let mut command = Command::new(shell);
    command.args(["-ilc", "command -v claude"]);
    let stdout = run_with_timeout(command, SHELL_TIMEOUT)?;
    path_from_lookup_output(&stdout, is_executable)
}

#[cfg(windows)]
fn lookup_via_shell(_os: Os) -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = Command::new("where");
    command.arg("claude").creation_flags(CREATE_NO_WINDOW);
    let stdout = run_with_timeout(command, Duration::from_secs(3))?;
    path_from_lookup_output(&stdout, is_executable)
}

#[cfg(not(any(unix, windows)))]
fn lookup_via_shell(_os: Os) -> Option<PathBuf> {
    None
}

/// Run a command, return stdout of a successful exit, kill it on timeout. stdin/stderr are dropped.
#[cfg_attr(not(any(unix, windows)), allow(dead_code))]
fn run_with_timeout(mut command: Command, timeout: Duration) -> Option<String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut out = String::new();
        let mut bytes = Vec::new();
        let _ = stdout.read_to_end(&mut bytes);
        out.push_str(&String::from_utf8_lossy(&bytes));
        out
    });
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let out = reader.join().ok()?;
                return status.success().then_some(out);
            }
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(25));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    #[test]
    fn desktop_only_logic() {
        assert!(ClaudeInstall::new(false, true).desktop_only);
        assert!(!ClaudeInstall::new(true, true).desktop_only);
        assert!(!ClaudeInstall::new(false, false).desktop_only);
        assert!(!ClaudeInstall::new(true, false).desktop_only);
    }

    #[test]
    fn json_contract_is_camel_case() {
        let json = serde_json::to_value(ClaudeInstall::new(false, true)).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"cliAvailable": false, "desktopInstalled": true, "desktopOnly": true})
        );
    }

    #[test]
    fn unix_names_and_known_paths() {
        assert_eq!(cli_names(Os::Mac, None), vec!["claude"]);
        let known = known_cli_paths(Os::Mac, Some(&p("/h")), None);
        assert_eq!(
            known,
            vec![
                p("/h/.local/bin/claude"),
                p("/h/.claude/local/claude"),
                p("/opt/homebrew/bin/claude"),
                p("/usr/local/bin/claude"),
                p("/h/.npm-global/bin/claude"),
            ]
        );
        assert_eq!(
            known_cli_paths(Os::Other, None, None),
            vec![p("/opt/homebrew/bin/claude"), p("/usr/local/bin/claude")]
        );
    }

    #[test]
    fn windows_names_follow_pathext() {
        assert_eq!(
            cli_names(Os::Windows, Some(".COM;.EXE;.BAT;.CMD;.VBS")),
            vec!["claude.exe", "claude.bat", "claude.cmd"]
        );
        assert_eq!(
            cli_names(Os::Windows, None),
            vec!["claude.exe", "claude.bat", "claude.cmd"]
        );
        assert_eq!(
            cli_names(Os::Windows, Some(".EXE")),
            vec!["claude.exe", "claude.cmd", "claude.bat"]
        );
    }

    #[test]
    fn windows_known_paths() {
        let known = known_cli_paths(
            Os::Windows,
            Some(&p("C:/Users/a")),
            Some(&p("C:/Users/a/AppData/Roaming")),
        );
        assert_eq!(
            known,
            vec![
                p("C:/Users/a/.local/bin/claude.exe"),
                p("C:/Users/a/AppData/Roaming/npm/claude.cmd")
            ]
        );
        assert!(known_cli_paths(Os::Windows, None, None).is_empty());
    }

    #[test]
    fn candidates_path_first_then_known() {
        let got = cli_candidates(
            &[p("/a"), p("/b")],
            &["x".to_string(), "y".to_string()],
            vec![p("/k")],
        );
        assert_eq!(
            got,
            vec![p("/a/x"), p("/a/y"), p("/b/x"), p("/b/y"), p("/k")]
        );
    }

    #[test]
    fn lookup_output_ignores_aliases_and_missing() {
        let exec = |path: &Path| path == Path::new("/usr/bin/claude");
        assert_eq!(
            path_from_lookup_output("alias claude='x'\n/usr/bin/claude\n", exec),
            Some(p("/usr/bin/claude"))
        );
        assert_eq!(path_from_lookup_output("claude\n", exec), None);
        assert_eq!(path_from_lookup_output("/nope/claude\n", exec), None);
        assert_eq!(path_from_lookup_output("", exec), None);
    }

    #[test]
    fn desktop_markers_per_os() {
        assert_eq!(
            desktop_markers(Os::Mac, Some(&p("/h")), None, &[]),
            vec![
                p("/Applications/Claude.app"),
                p("/h/Applications/Claude.app"),
                p("/h/Library/Application Support/Claude/config.json"),
            ]
        );
        assert_eq!(
            desktop_markers(
                Os::Windows,
                None,
                Some(&p("/l")),
                &[
                    p("/r/Claude"),
                    p("/l/Packages/Claude_x/LocalCache/Roaming/Claude")
                ]
            ),
            vec![
                p("/l/AnthropicClaude"),
                p("/r/Claude/config.json"),
                p("/l/Packages/Claude_x/LocalCache/Roaming/Claude/config.json"),
            ]
        );
        assert!(desktop_markers(Os::Other, Some(&p("/h")), None, &[]).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn executable_check_and_timeout() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("claude");
        std::fs::write(&file, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(!is_executable(&file));
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(is_executable(&file));
        assert!(!is_executable(dir.path()));

        let mut quick = Command::new("/bin/sh");
        quick.args(["-c", "echo hi"]);
        assert_eq!(
            run_with_timeout(quick, Duration::from_secs(2)).as_deref(),
            Some("hi\n")
        );
        let mut slow = Command::new("/bin/sh");
        slow.args(["-c", "sleep 5"]);
        let started = Instant::now();
        assert_eq!(run_with_timeout(slow, Duration::from_millis(200)), None);
        assert!(started.elapsed() < Duration::from_secs(3));
    }
}
