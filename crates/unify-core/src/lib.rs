use tokio::sync::broadcast;
use unify_db::Database;
use unify_features::default_capabilities;
use unify_identity::LocalIdentity;
use unify_types::{Capability, CoreEvent, UnifyError};

/// Central in-process orchestrator owning identity, DB, and typed EventBus (§3.3).
pub struct UnifyCore {
    pub identity: LocalIdentity,
    pub db: Database,
    pub capabilities: Vec<Capability>,
    event_tx: broadcast::Sender<CoreEvent>,
}

impl UnifyCore {
    pub fn init_in_memory(device_name: &str) -> Result<Self, UnifyError> {
        let identity = LocalIdentity::generate(device_name)?;
        let db = Database::open_in_memory()?;
        let (event_tx, _) = broadcast::channel(256);
        Ok(Self {
            identity,
            db,
            capabilities: default_capabilities(),
            event_tx,
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<CoreEvent> {
        self.event_tx.subscribe()
    }

    pub fn emit(&self, event: CoreEvent) {
        let _ = self.event_tx.send(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_initializes_with_all_24_module_capabilities() {
        let core = UnifyCore::init_in_memory("test-pc").unwrap();
        assert_eq!(core.capabilities.len(), 24);
        assert_eq!(core.db.schema_version().unwrap(), 1);
    }
}
