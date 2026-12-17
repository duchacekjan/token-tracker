use anyhow::{bail, Result};
use serde_json::json;
use std::path::Path;

use super::{config, read, write};

pub(super) fn generate(source: &str, root: &Path, helper: &Path) -> Result<()> {
    process(source, root, helper, false).map(|_| ())
}

pub(super) fn current(source: &str, root: &Path, helper: &Path) -> Result<bool> {
    process(source, root, helper, true)
}

fn process(source: &str, root: &Path, helper: &Path, check: bool) -> Result<bool> {
    let plugin = root.join("plugins/token-tracker");
    let mut hooks = json!({});
    config::configure(&mut hooks, source, helper, "install")?;
    let manifest = match source {
        "codex" => {
            json!({"name":"token-tracker", "version":"1.0.0", "description":"Show active coding sessions in Token Tracker.", "interface":{"displayName":"Token Tracker", "shortDescription":"Show active coding sessions", "composerIcon":"./assets/icon.png", "logo":"./assets/icon.png"}})
        }
        "claude" => {
            json!({"name":"token-tracker", "version":"1.0.0", "description":"Show active coding sessions in Token Tracker.", "icon":"./assets/icon.png"})
        }
        _ => bail!("Unknown hook source"),
    };
    let (manifest_path, marketplace_path, marketplace) = if source == "codex" {
        (
            ".codex-plugin/plugin.json",
            ".agents/plugins/marketplace.json",
            json!({"name":"token-tracker-local", "interface":{"displayName":"Token Tracker"}, "plugins":[{"name":"token-tracker", "source":{"source":"local", "path":"./plugins/token-tracker"}, "policy":{"installation":"AVAILABLE", "authentication":"ON_INSTALL"}, "category":"Productivity"}]}),
        )
    } else {
        (
            ".claude-plugin/plugin.json",
            ".claude-plugin/marketplace.json",
            json!({"name":"token-tracker-local", "owner":{"name":"Token Tracker"}, "plugins":[{"name":"token-tracker", "source":"./plugins/token-tracker", "description":"Show active coding sessions in Token Tracker."}]}),
        )
    };
    let files = [
        (
            plugin.join(manifest_path),
            serde_json::to_vec_pretty(&manifest)?,
        ),
        (
            plugin.join("hooks/hooks.json"),
            serde_json::to_vec_pretty(&hooks)?,
        ),
        (
            plugin.join("assets/icon.png"),
            include_bytes!("../../icons/128x128.png").to_vec(),
        ),
        (
            root.join(marketplace_path),
            serde_json::to_vec_pretty(&marketplace)?,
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
