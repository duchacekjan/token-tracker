use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::{
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const ID: &str = "token-tracker@token-tracker-local";

// Codex fetches its remote plugin catalogue during plugin commands, which can block past our
// timeout. `-c` is used because `--disable` fails on versions that lack the feature.
fn argv<'a>(source: &str, args: &[&'a str]) -> Vec<&'a str> {
    let mut argv = Vec::new();
    if source == "codex" {
        argv.extend(["-c", "features.remote_plugin=false"]);
    }
    argv.extend_from_slice(args);
    argv
}

fn run(source: &str, args: &[&str]) -> Result<Value> {
    if !matches!(source, "codex" | "claude") {
        bail!("Unknown client");
    }
    let mut paths: Vec<_> =
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect();
    if let Some(home) = dirs::home_dir() {
        for p in [".local/bin", ".cargo/bin", ".volta/bin", ".npm-global/bin"] {
            paths.push(home.join(p));
        }
    }
    #[cfg(unix)]
    {
        paths.push("/opt/homebrew/bin".into());
        paths.push("/usr/local/bin".into());
    }
    let out = tempfile::tempfile()?;
    let err = tempfile::tempfile()?;
    let mut child = Command::new(source)
        .args(argv(source, args))
        .env("PATH", std::env::join_paths(paths)?)
        .stdin(Stdio::null())
        .stdout(Stdio::from(out.try_clone()?))
        .stderr(Stdio::from(err.try_clone()?))
        .spawn()
        .with_context(|| format!("Could not start {source} CLI"))?;
    let deadline = Instant::now() + Duration::from_secs(15);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            bail!("{source} CLI timed out");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    use std::io::{Read, Seek, SeekFrom};
    let mut out = out;
    let mut err = err;
    let mut output = String::new();
    let mut error = String::new();
    out.seek(SeekFrom::Start(0))?;
    out.read_to_string(&mut output)?;
    err.seek(SeekFrom::Start(0))?;
    err.read_to_string(&mut error)?;
    if !status.success() {
        bail!(
            "{source} CLI failed: {}",
            if error.trim().is_empty() {
                output.trim()
            } else {
                error.trim()
            }
        );
    }
    serde_json::from_str(&output).or_else(|_| {
        output
            .lines()
            .rev()
            .find_map(|line| serde_json::from_str(line).ok())
            .context("Invalid CLI response")
    })
}

fn state(source: &str, root: &Path) -> Result<Option<bool>> {
    let value = run(source, &["plugin", "list", "--json"])?;
    let entries = if source == "codex" {
        value["installed"].as_array()
    } else {
        value.as_array()
    }
    .context("Invalid plugin list")?;
    for entry in entries {
        let id = if source == "codex" {
            &entry["pluginId"]
        } else {
            &entry["id"]
        };
        if id.as_str() != Some(ID) {
            continue;
        }
        let path = if source == "codex" {
            entry["marketplaceSource"]["source"].as_str()
        } else {
            entry["readFromFolder"].as_str()
        };
        let expected = if source == "codex" {
            root.to_path_buf()
        } else {
            root.join("plugins/token-tracker")
        };
        if !path.is_some_and(|p| {
            std::fs::canonicalize(p).ok() == std::fs::canonicalize(&expected).ok()
                && std::fs::canonicalize(p).is_ok()
        }) {
            bail!("Plugin {ID} belongs to another marketplace path");
        }
        return Ok(Some(entry["enabled"].as_bool().unwrap_or(false)));
    }
    Ok(None)
}

pub(super) fn installed(source: &str, root: &Path) -> Result<bool> {
    Ok(state(source, root)? == Some(true))
}

pub(super) fn install(source: &str, root: &Path) -> Result<()> {
    let path = root.to_str().context("Marketplace path is not Unicode")?;
    let marketplaces = run(source, &["plugin", "marketplace", "list", "--json"])?;
    let entries = if source == "codex" {
        marketplaces["marketplaces"].as_array()
    } else {
        marketplaces.as_array()
    }
    .context("Invalid marketplace list")?;
    for entry in entries {
        if entry["name"].as_str() == Some("token-tracker-local") {
            let existing = if source == "codex" {
                entry["root"].as_str()
            } else {
                entry["path"].as_str()
            };
            if !existing.is_some_and(|p| {
                std::fs::canonicalize(p)
                    .ok()
                    .zip(std::fs::canonicalize(root).ok())
                    .is_some_and(|(a, b)| a == b)
            }) {
                bail!("Marketplace token-tracker-local belongs to another path");
            }
        }
    }
    if state(source, root)?.is_some() {
        uninstall(source, root)?;
    }
    if source == "codex" {
        run(source, &["plugin", "marketplace", "add", path, "--json"])?;
        run(source, &["plugin", "add", ID, "--json"])?;
    } else {
        run(
            source,
            &[
                "plugin",
                "marketplace",
                "add",
                path,
                "--scope",
                "user",
                "--json",
            ],
        )?;
        run(
            source,
            &["plugin", "install", ID, "--scope", "user", "--json"],
        )?;
    }
    Ok(())
}

pub(super) fn uninstall(source: &str, root: &Path) -> Result<()> {
    if state(source, root)?.is_none() {
        return Ok(());
    }
    if source == "codex" {
        run(source, &["plugin", "remove", ID, "--json"])?;
    } else {
        run(
            source,
            &["plugin", "uninstall", ID, "--scope", "user", "--json"],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::argv;

    #[test]
    fn codex_calls_disable_remote_plugin_catalogue() {
        assert_eq!(
            argv("codex", &["plugin", "list", "--json"]),
            [
                "-c",
                "features.remote_plugin=false",
                "plugin",
                "list",
                "--json"
            ]
        );
    }

    #[test]
    fn claude_argv_is_unchanged() {
        assert_eq!(
            argv("claude", &["plugin", "list", "--json"]),
            ["plugin", "list", "--json"]
        );
    }
}
