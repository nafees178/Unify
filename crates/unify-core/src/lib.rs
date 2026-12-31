use std::fs;
use std::path::Path;
use tokio::sync::broadcast;
use unify_db::Database;
use unify_features::default_capabilities;
use unify_identity::LocalIdentity;
use unify_types::{Capability, CoreEvent, UnifyError};

pub mod peer_runtime;
pub use peer_runtime::{
    AuditEventView, AvailabilityMode, DiscoveredPeer, NativeAction, NativeActionRequest, PairingDirection, PeerEvent, PeerRuntime,
    PendingPairingView, ReceivedNoteView, RuntimeSnapshot, TrustedPeerView, MediaSessionView, MediaPacketView,
};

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

    /// Initialize with a persistent SQLite database file and persistent identity on disk.
    pub fn init_at_path(db_path: &Path, device_name: &str) -> Result<Self, UnifyError> {
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| UnifyError::TransientIo(format!("create db dir failed: {e}")))?;
            }
        }
        let identity_path = db_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("identity.json");
        let identity = LocalIdentity::load_or_generate(&identity_path, device_name)?;
        let db = Database::open(db_path)?;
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
    use unify_types::{OperationId, PeerId};

    #[test]
    fn core_initializes_with_all_24_module_capabilities() {
        let core = UnifyCore::init_in_memory("test-pc").unwrap();
        assert_eq!(core.capabilities.len(), 24);
        assert_eq!(core.db.schema_version().unwrap(), 1);
    }

    #[test]
    fn persistent_sqlite_survives_reopen() {
        let dir = std::env::temp_dir().join(format!("unify_core_persist_{}", std::process::id()));
        let db_path = dir.join("unify.db");
        let _ = fs::remove_dir_all(&dir);

        let msg_id = OperationId::new();
        {
            let core = UnifyCore::init_at_path(&db_path, "pc").unwrap();
            core.db
                .insert_inbox_note(&msg_id, &PeerId([5u8; 32]), b"persisted note", 1234, None)
                .unwrap();
        }
        {
            let reopened = UnifyCore::init_at_path(&db_path, "pc").unwrap();
            let notes = reopened.db.list_inbox_notes(10).unwrap();
            assert_eq!(notes.len(), 1);
            assert_eq!(notes[0].0, b"persisted note");
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
