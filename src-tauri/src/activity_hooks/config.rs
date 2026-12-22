use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::path::Path;

/// Validates the helper path and quotes it for the shell that runs hook commands.
pub(super) fn quoted_helper(executable: &Path) -> Result<String> {
    let path = executable
        .to_str()
        .context("Hook path is not valid Unicode")?;
    if path.chars().any(|c| c.is_control()) {
        bail!("Invalid hook path");
    }
    #[cfg(windows)]
    {
        if path.contains(['"', '%', '!', '&', '|', '<', '>', '^']) {
            bail!("Unsupported hook path characters");
        }
        Ok(format!("\"{path}\""))
    }
    #[cfg(not(windows))]
    Ok(format!("'{}'", path.replace('\'', "'\\''")))
}

pub(super) fn configure(
    root: &mut Value,
    source: &str,
    executable: &Path,
    action: &str,
) -> Result<&'static str> {
    let example = match source {
        "codex" => include_str!("../../../scripts/activity-hook-examples/codex.json"),
        "claude" => include_str!("../../../scripts/activity-hook-examples/claude.json"),
        _ => bail!("Unknown hook source"),
    };
    if !matches!(action, "status" | "uninstall") {
        bail!("Unknown hook action");
    }
    let command = format!("{} {source}", quoted_helper(executable)?);
    let group = json!({"hooks": [{"type": "command", "command": command}]});
    let examples: Value = serde_json::from_str(example)?;
    let events = examples["hooks"]
        .as_object()
        .context("Invalid hook examples")?;
    let object = root
        .as_object_mut()
        .context("Configuration must be an object")?;
    if let Some(hooks) = object.get("hooks") {
        let hooks = hooks.as_object().context("Hooks must be an object")?;
        for (key, value) in hooks {
            if !value.is_array() {
                bail!("Hook event {key} must be an array");
            }
        }
    }
    let found = object
        .get("hooks")
        .and_then(Value::as_object)
        .map_or(0, |h| {
            h.values()
                .filter_map(Value::as_array)
                .map(|groups| groups.iter().filter(|v| *v == &group).count())
                .sum::<usize>()
        });
    if action == "status" {
        return Ok(if found == 0 {
            "missing"
        } else if found == events.len()
            && events.keys().all(|e| {
                object["hooks"][e]
                    .as_array()
                    .is_some_and(|a| a.iter().filter(|v| *v == &group).count() == 1)
            })
        {
            "installed"
        } else {
            "outdated"
        });
    }
    if action == "uninstall" && found == 0 {
        return Ok("missing");
    }
    let hooks = object
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .unwrap();
    for groups in hooks.values_mut().filter_map(Value::as_array_mut) {
        groups.retain(|v| v != &group);
    }
    Ok("missing")
}

/// Builds the direct hooks that earlier releases wrote into the client configuration.
#[cfg(test)]
pub(super) fn install_legacy(root: &mut Value, source: &str, executable: &Path) {
    let command = format!("{} {source}", quoted_helper(executable).unwrap());
    let group = json!({"hooks": [{"type": "command", "command": command}]});
    let example = match source {
        "codex" => include_str!("../../../scripts/activity-hook-examples/codex.json"),
        _ => include_str!("../../../scripts/activity-hook-examples/claude.json"),
    };
    let examples: Value = serde_json::from_str(example).unwrap();
    for event in examples["hooks"].as_object().unwrap().keys() {
        if root["hooks"][event].is_null() {
            root["hooks"][event] = json!([]);
        }
        root["hooks"][event]
            .as_array_mut()
            .unwrap()
            .push(group.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_other_hooks_and_handles_partial() {
        let mut v = json!({"other": true, "hooks": {"Stop": [{"hooks": [{"type":"command","command":"other"}]}]}});
        let path = Path::new("/tmp/token tracker/hook");
        assert_eq!(
            configure(&mut v, "codex", path, "status").unwrap(),
            "missing"
        );
        install_legacy(&mut v, "codex", path);
        assert_eq!(
            configure(&mut v, "codex", path, "status").unwrap(),
            "installed"
        );
        v["hooks"]["Stop"].as_array_mut().unwrap().pop();
        assert_eq!(
            configure(&mut v, "codex", path, "status").unwrap(),
            "outdated"
        );
        configure(&mut v, "codex", path, "uninstall").unwrap();
        assert_eq!(v["hooks"]["Stop"][0]["hooks"][0]["command"], "other");
        assert_eq!(v["other"], true);
    }
    #[test]
    fn removes_obsolete_owned_events() {
        let mut v = json!({});
        let p = Path::new("/tmp/hook");
        install_legacy(&mut v, "codex", p);
        v["hooks"]["Obsolete"] = v["hooks"]["Stop"].clone();
        assert_eq!(configure(&mut v, "codex", p, "status").unwrap(), "outdated");
        configure(&mut v, "codex", p, "uninstall").unwrap();
        assert!(v["hooks"]["Obsolete"].as_array().unwrap().is_empty());
    }
    #[test]
    fn rejects_malformed_without_changes() {
        let mut v = json!({"hooks": {"Stop": false}});
        let before = v.clone();
        assert!(configure(&mut v, "claude", Path::new("/tmp/hook"), "uninstall").is_err());
        assert_eq!(v, before);
    }
}
