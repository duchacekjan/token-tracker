use chrono::Utc;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

#[cfg(unix)]
use std::process::Command;

fn hash(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
fn parent(pid: u32) -> Option<(u32, String)> {
    #[cfg(unix)]
    {
        let output = Command::new("/bin/ps")
            .args(["-p", &pid.to_string(), "-o", "ppid=", "-o", "comm="])
            .output()
            .ok()?;
        let text = String::from_utf8(output.stdout).ok()?;
        let mut parts = text
            .trim()
            .splitn(2, char::is_whitespace)
            .filter(|s| !s.is_empty());
        let ppid = parts.next()?.parse().ok()?;
        let name = Path::new(parts.next()?.trim())
            .file_name()?
            .to_string_lossy()
            .to_string();
        Some((ppid, name))
    }
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = None;
        let mut ok = Process32FirstW(snap, &mut entry);
        while ok != 0 {
            if entry.th32ProcessID == pid {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|v| *v == 0)
                    .unwrap_or(entry.szExeFile.len());
                found = Some((
                    entry.th32ParentProcessID,
                    String::from_utf16_lossy(&entry.szExeFile[..len]),
                ));
                break;
            }
            ok = Process32NextW(snap, &mut entry);
        }
        CloseHandle(snap);
        found
    }
}
fn host_pid() -> Option<u32> {
    if let Some(pid) = std::env::var("TOKEN_TRACKER_ACTIVITY_PID")
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|p| *p > 1)
    {
        return Some(pid);
    }
    #[cfg(unix)]
    let mut pid = unsafe { libc::getppid() as u32 };
    #[cfg(windows)]
    let mut pid = parent(std::process::id())?.0;
    for _ in 0..12 {
        if pid <= 1 {
            return None;
        }
        let (next, name) = parent(pid)?;
        if ![
            "sh",
            "bash",
            "zsh",
            "dash",
            "fish",
            "cmd.exe",
            "powershell.exe",
            "pwsh.exe",
        ]
        .iter()
        .any(|s| name.eq_ignore_ascii_case(s))
        {
            return Some(pid);
        }
        pid = next;
    }
    None
}
fn strv<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}
fn run(source: &str, event: Value, root: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let id = strv(&event, "session_id");
    let cwd = strv(&event, "cwd");
    if id.is_empty() || cwd.is_empty() {
        return Ok(());
    }
    let id = hash(&format!("{source}:{id}"));
    fs::create_dir_all(root)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;
    }
    let path = root.join(format!("{id}.json"));
    let meta = root.join(format!(".{id}.state"));
    let lock = root.join(format!("{id}.lock"));
    let mut locked = false;
    for _ in 0..100 {
        if fs::create_dir(&lock).is_ok() {
            locked = true;
            break;
        }
        if fs::metadata(&lock)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|m| m.elapsed().ok())
            .is_some_and(|d| d > Duration::from_secs(30))
        {
            let _ = fs::remove_dir(&lock);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if !locked {
        return Ok(());
    }
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let kind = strv(&event, "hook_event_name");
        let limit =
            source == "claude" && kind == "StopFailure" && strv(&event, "error") == "rate_limit";
        if ["SessionEnd", "Interrupt"].contains(&kind)
            || (kind == "StopFailure" && !limit)
            || (kind == "SessionStart" && strv(&event, "source") != "compact")
        {
            let _ = fs::remove_file(&path);
            let _ = fs::remove_file(&meta);
            return Ok(());
        }
        if kind == "SessionStart" {
            return Ok(());
        }
        let Some(pid) = host_pid() else {
            return Ok(());
        };
        let mut m: Value = fs::read(&meta)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or(json!({}));
        if m["pid"].as_u64().is_some_and(|p| p != pid as u64) {
            m = json!({});
        }
        let mut agents: Vec<String> =
            serde_json::from_value(m["agents"].clone()).unwrap_or_default();
        let mut pending: Vec<String> =
            serde_json::from_value(m["pending"].clone()).unwrap_or_default();
        let mut foreground = m["foreground"].as_str().map(str::to_string);
        let agent = (!strv(&event, "agent_id").is_empty()).then(|| hash(strv(&event, "agent_id")));
        let call =
            (!strv(&event, "tool_use_id").is_empty()).then(|| hash(strv(&event, "tool_use_id")));
        let elicitation = (!strv(&event, "mcp_server_name").is_empty()).then(|| {
            format!(
                "elicitation:{}:{}",
                hash(strv(&event, "mcp_server_name")),
                if strv(&event, "elicitation_id").is_empty() {
                    "form".to_string()
                } else {
                    hash(strv(&event, "elicitation_id"))
                }
            )
        });
        match (kind, agent) {
            ("StopFailure", _) if limit => {
                agents.clear();
                pending.clear();
                foreground = Some("out_of_usage".into());
            }
            ("SubagentStart", Some(a)) => {
                if !agents.contains(&a) {
                    agents.push(a)
                }
            }
            ("SubagentStop", Some(a)) => agents.retain(|v| v != &a),
            (_, Some(_)) => return Ok(()),
            ("Stop", _) => {
                foreground = None;
                pending.clear();
            }
            ("PermissionRequest", _) | ("Elicitation", _) => {
                let key = if kind == "Elicitation" {
                    elicitation.clone()
                } else {
                    call.clone()
                }
                .unwrap_or("unknown".into());
                if !pending.contains(&key) {
                    pending.push(key)
                }
                foreground = Some("input".into());
            }
            ("PreToolUse", _)
                if strv(&event, "tool_name") == "AskUserQuestion"
                    || (source == "codex" && strv(&event, "tool_name") == "request_user_input") =>
            {
                let key = call.clone().unwrap_or("unknown".into());
                if !pending.contains(&key) {
                    pending.push(key)
                }
                foreground = Some("input".into());
            }
            (
                "UserPromptSubmit" | "PreToolUse" | "PostToolUse" | "PostToolUseFailure"
                | "ElicitationResult",
                _,
            ) => {
                if kind == "UserPromptSubmit" {
                    pending.clear()
                } else if let Some(key) = if kind == "ElicitationResult" {
                    elicitation
                } else {
                    call
                } {
                    pending.retain(|v| v != &key)
                }
                foreground = Some(
                    if pending.is_empty() {
                        "running"
                    } else {
                        "input"
                    }
                    .into(),
                );
            }
            _ => return Ok(()),
        }
        let state = foreground.as_deref().or(if agents.is_empty() {
            None
        } else {
            Some("background")
        });
        let Some(state) = state else {
            let _ = fs::remove_file(&path);
            let _ = fs::remove_file(&meta);
            return Ok(());
        };
        let now = Utc::now().to_rfc3339();
        let old: Value = fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or(json!({}));
        let clean = |s: &str| {
            s.chars()
                .filter(|c| !c.is_control())
                .take(100)
                .collect::<String>()
                .trim()
                .to_owned()
        };
        let title = std::env::var("TOKEN_TRACKER_ACTIVITY_TITLE")
            .ok()
            .map(|s| clean(&s))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Session".to_owned());
        let env_dir = std::env::var("CLAUDE_PROJECT_DIR").ok();
        let project = project_dir(cwd, env_dir.as_deref())
            .and_then(|p| p.file_name().map(|s| clean(&s.to_string_lossy())))
            .filter(|s| !s.is_empty())
            .unwrap_or("Project".into());
        let branch = git_branch(cwd).map(|b| clean(&b)).filter(|b| !b.is_empty());
        let since = if strv(&old, "state") == state {
            old["since"].as_str().unwrap_or(&now)
        } else {
            &now
        };
        let mut value = json!({"id":id,"source":source,"project":project,"title":title,"state":state,"since":since,"pid":pid,"updated":now});
        if let Some(branch) = branch {
            value["branch"] = branch.into();
        }
        for (target, value) in [
            (
                &meta,
                json!({"foreground":foreground,"agents":agents,"pending":pending,"pid":pid}),
            ),
            (&path, value),
        ] {
            let mut f = tempfile::NamedTempFile::new_in(root)?;
            serde_json::to_writer(&mut f, &value)?;
            f.flush()?;
            f.persist(target)?;
        }
        Ok(())
    })();
    let _ = fs::remove_dir(lock);
    result
}
/// Project root used only for its folder name; never stored.
fn project_dir(cwd: &str, env_dir: Option<&str>) -> Option<PathBuf> {
    if let Some(d) = env_dir.map(Path::new).filter(|p| p.is_absolute()) {
        if d.file_name().is_some() {
            return Some(d.to_path_buf());
        }
    }
    let start = Path::new(cwd);
    if start.is_absolute() {
        for dir in start.ancestors().take(32) {
            let git = dir.join(".git");
            if git.is_dir() {
                return Some(dir.to_path_buf());
            }
            if git.is_file() {
                return Some(worktree_main(&git, dir).unwrap_or_else(|| dir.to_path_buf()));
            }
        }
    }
    Some(start.to_path_buf()).filter(|p| p.file_name().is_some())
}
/// Current branch name of the checkout containing `cwd`, read from `HEAD`; `None` when detached or not a repository.
fn git_branch(cwd: &str) -> Option<String> {
    let start = Path::new(cwd);
    if !start.is_absolute() {
        return None;
    }
    for dir in start.ancestors().take(32) {
        let git = dir.join(".git");
        let gitdir = if git.is_dir() {
            git
        } else if git.is_file() {
            let text = fs::read_to_string(&git).ok()?;
            let target = text.lines().find_map(|l| l.strip_prefix("gitdir:"))?.trim();
            dir.join(target)
        } else {
            continue;
        };
        let head = fs::read_to_string(gitdir.join("HEAD")).ok()?;
        return head
            .trim()
            .strip_prefix("ref: refs/heads/")
            .map(str::to_owned)
            .filter(|b| !b.is_empty());
    }
    None
}
/// Resolve a `.git` file of a linked worktree to the main repository root.
fn worktree_main(git_file: &Path, dir: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(git_file).ok()?;
    let target = text.lines().find_map(|l| l.strip_prefix("gitdir:"))?.trim();
    let gitdir = dir.join(target);
    let common = fs::read_to_string(gitdir.join("commondir")).ok()?;
    let common = gitdir.join(common.trim()).canonicalize().ok()?;
    let root = common.parent()?;
    (common.file_name()? == ".git" && root.file_name().is_some()).then(|| root.to_path_buf())
}
fn main() {
    let source = std::env::args().nth(1).unwrap_or_default();
    if source != "codex" && source != "claude" {
        return;
    }
    let mut b = Vec::new();
    let _ = std::io::stdin().take(1_048_577).read_to_end(&mut b);
    if b.len() <= 1_048_576 {
        if let (Ok(event), Some(home)) = (serde_json::from_slice(&b), dirs::home_dir()) {
            let _ = run(&source, event, &home.join(".token-tracker/activity"));
        }
    }
    if source == "codex" {
        print!("{{}}");
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn branch_detection() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().canonicalize().unwrap();
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join(".git/HEAD"), "ref: refs/heads/feature/x\n").unwrap();
        assert_eq!(git_branch(&root.join("sub").to_string_lossy()).as_deref(), Some("feature/x"));
        fs::write(root.join(".git/HEAD"), "0123456789abcdef\n").unwrap();
        assert_eq!(git_branch(&root.to_string_lossy()), None);
        let wt = root.join("wt");
        fs::create_dir_all(root.join(".git/worktrees/wt")).unwrap();
        fs::create_dir_all(&wt).unwrap();
        fs::write(wt.join(".git"), format!("gitdir: {}\n", root.join(".git/worktrees/wt").display())).unwrap();
        fs::write(root.join(".git/worktrees/wt/HEAD"), "ref: refs/heads/wt-branch\n").unwrap();
        assert_eq!(git_branch(&wt.to_string_lossy()).as_deref(), Some("wt-branch"));
        assert_eq!(git_branch("relative"), None);
    }
    #[test]
    fn project_detection() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().canonicalize().unwrap();
        let repo = root.join("repo");
        let sub = repo.join("src-tauri/deep");
        fs::create_dir_all(&sub).unwrap();
        fs::create_dir_all(repo.join(".git/worktrees/wt")).unwrap();
        let name = |p: Option<PathBuf>| p.unwrap().file_name().unwrap().to_string_lossy().into_owned();
        let sub_s = sub.to_string_lossy().into_owned();
        assert_eq!(name(project_dir(&sub_s, None)), "repo");
        let other = root.join("other");
        fs::create_dir_all(&other).unwrap();
        assert_eq!(name(project_dir(&sub_s, Some(&other.to_string_lossy()))), "other");
        assert_eq!(name(project_dir(&sub_s, Some("relative"))), "repo");
        let wt = root.join("feature-wt");
        fs::create_dir_all(wt.join("sub")).unwrap();
        let gd = repo.join(".git/worktrees/wt");
        fs::write(wt.join(".git"), format!("gitdir: {}\n", gd.display())).unwrap();
        fs::write(gd.join("commondir"), "../..\n").unwrap();
        assert_eq!(name(project_dir(&wt.join("sub").to_string_lossy(), None)), "repo");
        fs::write(gd.join("commondir"), "../../missing").unwrap();
        assert_eq!(name(project_dir(&wt.join("sub").to_string_lossy(), None)), "feature-wt");
        let plain = root.join("plain/x");
        fs::create_dir_all(&plain).unwrap();
        assert_eq!(name(project_dir(&plain.to_string_lossy(), None)), "x");
    }
    #[test]
    fn lifecycle() {
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("TOKEN_TRACKER_ACTIVITY_PID", std::process::id().to_string());
        let event = |kind: &str| json!({"session_id":"secret","cwd":"/tmp/demo","hook_event_name":kind,"prompt":"private"});
        run("claude", event("UserPromptSubmit"), dir.path()).unwrap();
        let key = hash("claude:secret");
        let path = dir.path().join(format!("{key}.json"));
        let read = || serde_json::from_slice::<Value>(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(read()["state"], "running");
        assert_eq!(read()["id"], key);
        assert_eq!(read()["title"], "Session");
        assert!(!read().to_string().contains("private"));
        let mut q = event("PreToolUse");
        q["tool_name"] = "AskUserQuestion".into();
        q["tool_use_id"] = "q".into();
        run("claude", q, dir.path()).unwrap();
        assert_eq!(read()["state"], "input");
        let mut done = event("PostToolUse");
        done["tool_use_id"] = "q".into();
        run("claude", done, dir.path()).unwrap();
        assert_eq!(read()["state"], "running");
        let mut a = event("SubagentStart");
        a["agent_id"] = "agent".into();
        run("claude", a, dir.path()).unwrap();
        run("claude", event("Stop"), dir.path()).unwrap();
        assert_eq!(read()["state"], "background");
        let mut a = event("SubagentStop");
        a["agent_id"] = "agent".into();
        run("claude", a, dir.path()).unwrap();
        assert!(!path.exists());
    }
}
