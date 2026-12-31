//! Scoped local plugin manifest registry (M23).
//!
//! Reads `%LOCALAPPDATA%\Unify\plugins\<id>\plugin.json`, validates declared fields and
//! permission scopes against an explicit allowlist, and tracks enabled/disabled state without
//! ever executing untrusted code automatically.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;

const ALLOWED_SCOPES: &[&str] = &[
    "events.read",
    "notifications.send",
    "inbox.write",
    "health.read",
    "files.metadata",
];

#[derive(Debug, Clone, Deserialize)]
struct RawManifest {
    id: String,
    name: String,
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    permissions: Vec<String>,
    #[serde(default)]
    author: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PluginEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    pub permissions: Vec<String>,
    pub rejected_permissions: Vec<String>,
    pub enabled: bool,
    pub manifest_path: String,
    pub valid: bool,
    pub status: String,
}

pub fn plugins_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local).join("Unify").join("plugins")
    } else {
        PathBuf::from("plugins")
    }
}

fn state_file() -> PathBuf {
    plugins_dir().join("enabled.json")
}

fn load_enabled_set() -> BTreeSet<String> {
    std::fs::read_to_string(state_file())
        .ok()
        .and_then(|s| serde_json::from_str::<BTreeSet<String>>(&s).ok())
        .unwrap_or_default()
}

pub fn set_plugin_enabled(plugin_id: &str, enabled: bool) -> Result<(), String> {
    let dir = plugins_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut set = load_enabled_set();
    if enabled {
        set.insert(plugin_id.to_string());
    } else {
        set.remove(plugin_id);
    }
    let json = serde_json::to_string_pretty(&set).map_err(|e| e.to_string())?;
    std::fs::write(state_file(), json).map_err(|e| e.to_string())
}

pub fn list_plugins() -> Vec<PluginEntry> {
    let dir = plugins_dir();
    let _ = std::fs::create_dir_all(&dir);
    let enabled_set = load_enabled_set();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let manifest_path = entry.path().join("plugin.json");
        if !manifest_path.is_file() {
            continue;
        }
        let Ok(raw_text) = std::fs::read_to_string(&manifest_path) else {
            continue;
        };
        if raw_text.len() > 64 * 1024 {
            continue;
        }
        match serde_json::from_str::<RawManifest>(&raw_text) {
            Ok(m) if !m.id.trim().is_empty() && !m.name.trim().is_empty() => {
                let mut ok_perms = Vec::new();
                let mut bad_perms = Vec::new();
                for perm in m.permissions {
                    if ALLOWED_SCOPES.contains(&perm.as_str()) {
                        ok_perms.push(perm);
                    } else {
                        bad_perms.push(perm);
                    }
                }
                let valid = bad_perms.is_empty();
                let enabled = valid && enabled_set.contains(&m.id);
                out.push(PluginEntry {
                    id: m.id,
                    name: m.name,
                    version: m.version,
                    description: m.description,
                    author: m.author,
                    permissions: ok_perms,
                    rejected_permissions: bad_perms.clone(),
                    enabled,
                    manifest_path: manifest_path.display().to_string(),
                    valid,
                    status: if !valid {
                        format!("Blocked: unsupported scope(s) {}", bad_perms.join(", "))
                    } else if enabled {
                        "Enabled (manifest validated; sandbox host pending)".into()
                    } else {
                        "Disabled".into()
                    },
                });
            }
            _ => continue,
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowed_scopes_exclude_unrestricted_exec() {
        assert!(!ALLOWED_SCOPES.contains(&"shell.exec"));
        assert!(!ALLOWED_SCOPES.contains(&"filesystem.all"));
        assert!(ALLOWED_SCOPES.contains(&"events.read"));
    }
}
