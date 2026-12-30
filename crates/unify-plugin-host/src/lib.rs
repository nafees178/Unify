use serde::{Deserialize, Serialize};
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
            return Err(UnifyError::InvalidArgument("plugin manifest missing required metadata".into()));
        }
        if self.publisher_hash.len() < 16 {
            return Err(UnifyError::InvalidArgument("plugin publisher hash missing or too short".into()));
        }
        Ok(())
    }
}
