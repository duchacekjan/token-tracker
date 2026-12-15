use chrono::DateTime;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;

#[derive(Clone, Debug, Serialize)]
pub(super) struct Activity {
    id: String,
    source: String,
    project: String,
    title: String,
    state: String,
    since: String,
}

#[derive(Deserialize)]
struct Record {
    #[serde(default)]
    id: Option<String>,
    source: String,
    project: String,
    title: String,
    state: String,
    since: String,
    pid: u32,
    updated: String,
}

#[cfg(unix)]
fn alive(pid: u32) -> bool {
    if pid == 0 || pid > i32::MAX as u32 {
        return false;
    }
    let result = unsafe { libc::kill(pid as i32, 0) };
    result == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(windows)]
fn alive(pid: u32) -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut std::ffi::c_void;
        fn GetExitCodeProcess(handle: *mut std::ffi::c_void, code: *mut u32) -> i32;
        fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
    }
    if pid == 0 {
        return false;
    }
    unsafe {
        let handle = OpenProcess(0x1000, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut code = 0;
        let ok = GetExitCodeProcess(handle, &mut code) != 0 && code == 259;
        CloseHandle(handle);
        ok
    }
}

#[cfg(not(any(unix, windows)))]
fn alive(_: u32) -> bool {
    false
}

pub(super) fn valid_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

impl Activity {
    pub(super) fn id(&self) -> &str {
        &self.id
    }
}

// Files from older hooks have no id. Their name is the same hash.
fn parse(bytes: &[u8], stem: &str) -> Option<Activity> {
    let r: Record = serde_json::from_slice(bytes).ok()?;
    let id = r.id.clone().unwrap_or_else(|| stem.to_owned());
    if !valid_id(&id) {
        return None;
    }
    if !matches!(r.source.as_str(), "codex" | "claude")
        || !matches!(
            r.state.as_str(),
            "running" | "input" | "background" | "out_of_usage"
        )
        || r.project.is_empty()
        || r.project.len() > 255
        || r.title.is_empty()
        || r.title.len() > 256
        || r.project == "."
        || r.project == ".."
        || r.project.contains(['/', '\\'])
        || r.project.chars().any(char::is_control)
        || r.title.chars().any(char::is_control)
        || DateTime::parse_from_rfc3339(&r.since).is_err()
        || DateTime::parse_from_rfc3339(&r.updated).is_err()
        || !alive(r.pid)
    {
        return None;
    }
    Some(Activity {
        id,
        source: r.source,
        project: r.project,
        title: r.title,
        state: r.state,
        since: r.since,
    })
}

fn collect_from(dir: &Path) -> Vec<Activity> {
    let Ok(meta) = std::fs::symlink_metadata(dir) else {
        return vec![];
    };
    if !meta.file_type().is_dir() || meta.file_type().is_symlink() {
        return vec![];
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return vec![];
    };
    entries
        .flatten()
        .take(1024)
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension()?.to_str()? != "json" {
                return None;
            }
            let meta = std::fs::symlink_metadata(&path).ok()?;
            if !meta.is_file() || meta.file_type().is_symlink() || meta.len() > 8192 {
                return None;
            }
            let mut options = std::fs::OpenOptions::new();
            options.read(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.custom_flags(libc::O_NOFOLLOW);
            }
            let mut buf = Vec::new();
            options
                .open(&path)
                .ok()?
                .take(8193)
                .read_to_end(&mut buf)
                .ok()?;
            if buf.len() > 8192 {
                return None;
            }
            parse(&buf, path.file_stem()?.to_str()?)
        })
        .collect()
}

pub(super) fn collect() -> Vec<Activity> {
    dirs::home_dir()
        .map(|home| collect_from(&home.join(".token-tracker").join("activity")))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_and_limits_output() {
        let id = "a".repeat(64);
        let value = serde_json::json!({"id":id,"source":"codex","project":"app","title":"Session","state":"input","since":"2026-01-01T00:00:00Z","updated":"2026-01-01T00:00:00Z","pid":std::process::id(),"secret":"hidden"});
        let parse =
            |v: &serde_json::Value, stem: &str| parse(&serde_json::to_vec(v).unwrap(), stem);
        let activity = parse(&value, "x").unwrap();
        assert_eq!(activity.id(), id);
        assert_eq!(
            serde_json::to_value(activity)
                .unwrap()
                .as_object()
                .unwrap()
                .len(),
            6
        );
        let mut limited = value.clone();
        limited["state"] = "out_of_usage".into();
        assert!(parse(&limited, "x").is_some());
        let mut invalid = value.clone();
        invalid["project"] = "../secret".into();
        assert!(parse(&invalid, "x").is_none());
        let mut bad_id = value.clone();
        bad_id["id"] = "A".repeat(64).into();
        assert!(parse(&bad_id, &id).is_none());
        let mut old = value;
        old.as_object_mut().unwrap().remove("id");
        assert_eq!(parse(&old, &id).unwrap().id(), id);
        assert!(parse(&old, "not-hex").is_none());
    }
}
