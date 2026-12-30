use serde::{Deserialize, Serialize};
use std::collections::HashSet;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_cannot_escalate_beyond_core_grants() {
        let m = PluginManifest {
            plugin_id: "org.example.notes".into(),
            name: "Notes Helper".into(),
            version: "1.0.0".into(),
            license: "AGPL-3.0-or-later".into(),
            publisher_hash: "0123456789abcdef0123456789abcdef".into(),
            requested_scopes: vec!["m20.inbox".into()],
            trusted_native: false,
        };
        assert!(m.validate().is_ok());
        let core_grants: HashSet<String> = ["m20.inbox".into()].into_iter().collect();
        assert!(m.authorize_scope("m20.inbox", &core_grants).is_ok());
        assert!(m.authorize_scope("m01.transfer", &core_grants).is_err());
    }
}
