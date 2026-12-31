pub mod wasm;
pub use wasm::{WasmLimits, WasmPluginRuntime};

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use unify_types::UnifyError;

/// Typed plugin manifest schema (M23). Disabled by default until reviewed.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PluginManifest {
    pub plugin_id: String,
    pub name: String,
    pub version: String,
    pub license: String,
    pub publisher_hash: String,
    pub requested_scopes: Vec<String>,
    pub trusted_native: bool,
}

impl PluginManifest {
    pub fn validate(&self) -> Result<(), UnifyError> {
        if self.plugin_id.is_empty() || self.name.is_empty() || self.version.is_empty() {
            return Err(UnifyError::InvalidArgument(
                "plugin manifest missing required metadata".into(),
            ));
        }
        if self.publisher_hash.len() < 16 {
            return Err(UnifyError::InvalidArgument(
                "plugin publisher hash missing or too short".into(),
            ));
        }
        Ok(())
    }

    /// Enforce least-privilege subset: plugin grants can NEVER exceed core user grants (§9.1).
    pub fn authorize_scope(
        &self,
        requested_scope: &str,
        core_granted_scopes: &HashSet<String>,
    ) -> Result<(), UnifyError> {
        if !self.requested_scopes.iter().any(|s| s == requested_scope) {
            return Err(UnifyError::UserDeclined(format!(
                "plugin '{}' did not declare scope '{requested_scope}'",
                self.plugin_id
            )));
        }
        if !core_granted_scopes.contains(requested_scope) {
            return Err(UnifyError::UserDeclined(format!(
                "scope '{requested_scope}' is not granted by core owner"
            )));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginState {
    Disabled,
    Enabled,
    Revoked,
    Faulted,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InstalledPlugin {
    pub manifest: PluginManifest,
    pub state: PluginState,
    pub granted_scopes: HashSet<String>,
    pub failure_count: u32,
}

/// Stateful, least-privilege plugin host with explicit enable/disable/revocation
/// lifecycle and panic/failure isolation (M23).
#[derive(Default)]
pub struct PluginHost {
    plugins: HashMap<String, InstalledPlugin>,
}

impl PluginHost {
    /// Register a plugin manifest in `Disabled` state until explicitly enabled by the user.
    pub fn register(&mut self, manifest: PluginManifest) -> Result<(), UnifyError> {
        manifest.validate()?;
        let id = manifest.plugin_id.clone();
        self.plugins.insert(
            id,
            InstalledPlugin {
                manifest,
                state: PluginState::Disabled,
                granted_scopes: HashSet::new(),
                failure_count: 0,
            },
        );
        Ok(())
    }

    pub fn enable(
        &mut self,
        plugin_id: &str,
        core_granted_scopes: &HashSet<String>,
    ) -> Result<(), UnifyError> {
        let entry = self
            .plugins
            .get_mut(plugin_id)
            .ok_or_else(|| UnifyError::NotFound(format!("plugin '{plugin_id}' not installed")))?;
        if entry.state == PluginState::Revoked {
            return Err(UnifyError::Revoked(format!(
                "plugin '{plugin_id}' is revoked and cannot be enabled"
            )));
        }
        for scope in &entry.manifest.requested_scopes {
            entry.manifest.authorize_scope(scope, core_granted_scopes)?;
        }
        entry.granted_scopes = entry.manifest.requested_scopes.iter().cloned().collect();
        entry.state = PluginState::Enabled;
        Ok(())
    }

    pub fn disable(&mut self, plugin_id: &str) -> Result<(), UnifyError> {
        let entry = self
            .plugins
            .get_mut(plugin_id)
            .ok_or_else(|| UnifyError::NotFound(format!("plugin '{plugin_id}' not installed")))?;
        if entry.state != PluginState::Revoked {
            entry.state = PluginState::Disabled;
        }
        entry.granted_scopes.clear();
        Ok(())
    }

    pub fn revoke(&mut self, plugin_id: &str) -> Result<(), UnifyError> {
        let entry = self
            .plugins
            .get_mut(plugin_id)
            .ok_or_else(|| UnifyError::NotFound(format!("plugin '{plugin_id}' not installed")))?;
        entry.state = PluginState::Revoked;
        entry.granted_scopes.clear();
        Ok(())
    }

    pub fn get(&self, plugin_id: &str) -> Option<&InstalledPlugin> {
        self.plugins.get(plugin_id)
    }

    /// Dispatch a scoped event to an enabled plugin with panic/error isolation.
    /// If the handler panics or returns an error, the plugin is marked `Faulted`
    /// without crashing the host.
    pub fn dispatch_event<F>(
        &mut self,
        plugin_id: &str,
        required_scope: &str,
        core_granted_scopes: &HashSet<String>,
        handler: F,
    ) -> Result<(), UnifyError>
    where
        F: FnOnce() -> Result<(), UnifyError> + std::panic::UnwindSafe,
    {
        let entry = self
            .plugins
            .get_mut(plugin_id)
            .ok_or_else(|| UnifyError::NotFound(format!("plugin '{plugin_id}' not installed")))?;
        if entry.state != PluginState::Enabled {
            return Err(UnifyError::UserDeclined(format!(
                "plugin '{plugin_id}' is not enabled (state={:?})",
                entry.state
            )));
        }
        if !entry.granted_scopes.contains(required_scope) {
            return Err(UnifyError::UserDeclined(format!(
                "plugin '{plugin_id}' lacks granted scope '{required_scope}'"
            )));
        }
        entry
            .manifest
            .authorize_scope(required_scope, core_granted_scopes)?;

        let result = std::panic::catch_unwind(handler);
        match result {
            Ok(Ok(())) => Ok(()),
            Ok(Err(e)) => {
                entry.failure_count += 1;
                entry.state = PluginState::Faulted;
                Err(e)
            }
            Err(_) => {
                entry.failure_count += 1;
                entry.state = PluginState::Faulted;
                Err(UnifyError::TransientIo(format!(
                    "plugin '{plugin_id}' panicked and was isolated"
                )))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_manifest() -> PluginManifest {
        PluginManifest {
            plugin_id: "org.example.notes".into(),
            name: "Notes Helper".into(),
            version: "1.0.0".into(),
            license: "AGPL-3.0-or-later".into(),
            publisher_hash: "0123456789abcdef0123456789abcdef".into(),
            requested_scopes: vec!["m20.inbox".into()],
            trusted_native: false,
        }
    }

    #[test]
    fn plugin_cannot_escalate_beyond_core_grants() {
        let m = sample_manifest();
        assert!(m.validate().is_ok());
        let core_grants: HashSet<String> = ["m20.inbox".into()].into_iter().collect();
        assert!(m.authorize_scope("m20.inbox", &core_grants).is_ok());
        assert!(m.authorize_scope("m01.transfer", &core_grants).is_err());
    }

    #[test]
    fn plugin_host_enforces_lifecycle_revocation_and_isolation() {
        let mut host = PluginHost::default();
        let m = sample_manifest();
        let id = m.plugin_id.clone();
        let core_grants: HashSet<String> = ["m20.inbox".into()].into_iter().collect();

        host.register(m).unwrap();
        assert_eq!(host.get(&id).unwrap().state, PluginState::Disabled);
        // Disabled plugin cannot receive events
        assert!(host.dispatch_event(&id, "m20.inbox", &core_grants, || Ok(())).is_err());

        // Enable with matching core grant succeeds
        host.enable(&id, &core_grants).unwrap();
        assert_eq!(host.get(&id).unwrap().state, PluginState::Enabled);
        assert!(host.dispatch_event(&id, "m20.inbox", &core_grants, || Ok(())).is_ok());
        // Undeclared scope blocked
        assert!(host.dispatch_event(&id, "m01.transfer", &core_grants, || Ok(())).is_err());

        // Panic is isolated and marks plugin Faulted
        let panic_res = host.dispatch_event(&id, "m20.inbox", &core_grants, || {
            panic!("boom");
        });
        assert!(panic_res.is_err());
        assert_eq!(host.get(&id).unwrap().state, PluginState::Faulted);
        assert_eq!(host.get(&id).unwrap().failure_count, 1);

        // Revoked plugin cannot be re-enabled
        host.revoke(&id).unwrap();
        assert!(host.enable(&id, &core_grants).is_err());
    }
}
