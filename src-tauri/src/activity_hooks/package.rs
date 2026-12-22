use anyhow::{bail, Result};
use std::path::Path;

use super::{config, read, write};

pub(super) fn generate(source: &str, root: &Path, helper: &Path) -> Result<()> {
    process(source, root, helper, false).map(|_| ())
}

pub(super) fn current(source: &str, root: &Path, helper: &Path) -> Result<bool> {
    process(source, root, helper, true)
}

struct Package {
    manifest_path: &'static str,
    manifest: &'static str,
    hooks: &'static str,
    marketplace_path: &'static str,
    marketplace: &'static str,
}

// Listed one by one so that stray files in the source tree are never shipped.
macro_rules! plugin_file {
    ($path:literal) => {
        include_str!(concat!("../../plugins/", $path))
    };
}

fn package(source: &str) -> Result<Package> {
    Ok(match source {
        "codex" => Package {
            manifest_path: ".codex-plugin/plugin.json",
            manifest: plugin_file!("codex/plugins/token-tracker/.codex-plugin/plugin.json"),
            hooks: plugin_file!("codex/plugins/token-tracker/hooks/hooks.json"),
            marketplace_path: ".agents/plugins/marketplace.json",
            marketplace: plugin_file!("codex/.agents/plugins/marketplace.json"),
        },
        "claude" => Package {
            manifest_path: ".claude-plugin/plugin.json",
            manifest: plugin_file!("claude/plugins/token-tracker/.claude-plugin/plugin.json"),
            hooks: plugin_file!("claude/plugins/token-tracker/hooks/hooks.json"),
            marketplace_path: ".claude-plugin/marketplace.json",
            marketplace: plugin_file!("claude/.claude-plugin/marketplace.json"),
        },
        _ => bail!("Unknown hook source"),
    })
}

/// Fills the only per-machine value into a hooks file, escaped for a JSON string body.
fn render_hooks(template: &str, helper: &Path) -> Result<String> {
    let quoted = serde_json::to_string(&config::quoted_helper(helper)?)?;
    Ok(template.replace("{{TOKEN_TRACKER_HELPER}}", &quoted[1..quoted.len() - 1]))
}

fn process(source: &str, root: &Path, helper: &Path, check: bool) -> Result<bool> {
    let plugin = root.join("plugins/token-tracker");
    let package = package(source)?;
    let files = [
        (
            plugin.join(package.manifest_path),
            package.manifest.as_bytes().to_vec(),
        ),
        (
            plugin.join("hooks/hooks.json"),
            render_hooks(package.hooks, helper)?.into_bytes(),
        ),
        (
            plugin.join("assets/icon.png"),
            include_bytes!("../../icons/128x128.png").to_vec(),
        ),
        (
            root.join(package.marketplace_path),
            package.marketplace.as_bytes().to_vec(),
        ),
    ];
    for (path, data) in files {
        if check {
            if read(&path)?.as_deref() != Some(data.as_slice()) {
                return Ok(false);
            }
        } else {
            write(&path, &data, false)?;
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::collections::BTreeSet;

    const SOURCES: [&str; 2] = ["codex", "claude"];

    fn json_file(path: &Path) -> Value {
        let text = std::fs::read_to_string(path).unwrap();
        assert!(!text.contains("{{"), "{}", path.display());
        serde_json::from_str(&text).unwrap()
    }

    fn events(value: &Value) -> BTreeSet<&str> {
        value["hooks"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect()
    }

    fn assert_generated(source: &str, root: &Path, helper: &Path) -> Value {
        generate(source, root, helper).unwrap();
        let package = package(source).unwrap();
        let plugin = root.join("plugins/token-tracker");
        json_file(&plugin.join(package.manifest_path));
        json_file(&root.join(package.marketplace_path));
        let hooks = json_file(&plugin.join("hooks/hooks.json"));
        let example = match source {
            "codex" => include_str!("../../../scripts/activity-hook-examples/codex.json"),
            _ => include_str!("../../../scripts/activity-hook-examples/claude.json"),
        };
        let example: Value = serde_json::from_str(example).unwrap();
        assert_eq!(events(&hooks), events(&example));
        let command = format!("{} {source}", config::quoted_helper(helper).unwrap());
        for groups in hooks["hooks"].as_object().unwrap().values() {
            assert_eq!(groups.as_array().unwrap().len(), 1);
            assert_eq!(groups[0]["hooks"].as_array().unwrap().len(), 1);
            assert_eq!(groups[0]["hooks"][0]["type"], "command");
            assert_eq!(groups[0]["hooks"][0]["command"], command.as_str());
        }
        hooks
    }

    #[test]
    fn generates_complete_packages() {
        for source in SOURCES {
            let d = tempfile::tempdir().unwrap();
            let root = d.path().canonicalize().unwrap();
            assert_generated(source, &root, &root.join("bin/hook"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn quotes_helper_with_space_and_single_quote() {
        for source in SOURCES {
            let d = tempfile::tempdir().unwrap();
            let root = d.path().canonicalize().unwrap();
            let hooks = assert_generated(source, &root, Path::new("/tmp/a b/it's/hook"));
            assert_eq!(
                hooks["hooks"]["Stop"][0]["hooks"][0]["command"],
                format!("'/tmp/a b/it'\\''s/hook' {source}")
            );
        }
    }

    #[test]
    fn current_detects_altered_files() {
        for source in SOURCES {
            let d = tempfile::tempdir().unwrap();
            let root = d.path().canonicalize().unwrap();
            let helper = root.join("bin/hook");
            assert!(!current(source, &root, &helper).unwrap());
            generate(source, &root, &helper).unwrap();
            assert!(current(source, &root, &helper).unwrap());
            std::fs::write(root.join("plugins/token-tracker/hooks/hooks.json"), "{}").unwrap();
            assert!(!current(source, &root, &helper).unwrap());
        }
    }

    #[test]
    fn codex_hooks_are_named() {
        let value: Value = serde_json::from_str(package("codex").unwrap().hooks).unwrap();
        let mut messages = BTreeSet::new();
        for (event, groups) in value["hooks"].as_object().unwrap() {
            let message = groups[0]["hooks"][0]["statusMessage"]
                .as_str()
                .unwrap_or_else(|| panic!("{event} has no statusMessage"));
            let name = message.strip_prefix("Token Tracker: ");
            assert!(name.is_some_and(|n| !n.trim().is_empty()), "{event}");
            assert!(messages.insert(message), "{event} repeats {message}");
        }
    }
}
