use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::path::Path;
use unify_types::{GrantEpoch, OperationId, PeerId, TrustState, UnifyError};

const MIGRATION_0001: &str = include_str!("../../../migrations/0001_initial.sql");

/// Local SQLite database owner. Enforces WAL mode, foreign keys, and transactional migrations.
pub struct Database {
    conn: Connection,
}

#[derive(Clone, Debug)]
pub struct PeerRecord {
    pub peer_id: PeerId,
    pub public_key: Vec<u8>,
    pub alias: Option<String>,
    pub reported_name: String,
    pub device_type: String,
    pub trust_state: TrustState,
    pub grant_epoch: GrantEpoch,
    pub paired_at: Option<i64>,
    pub last_seen: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct GrantRecord {
    pub grant_id: OperationId,
    pub peer_id: PeerId,
    pub scope: String,
    pub resource_id: Option<String>,
    pub operations: String,
    pub approved_at: i64,
    pub expires_at: Option<i64>,
    pub epoch: GrantEpoch,
}

#[derive(Clone, Debug)]
pub struct StoredHandoff {
    pub activity_id: Vec<u8>,
    pub peer_id: PeerId,
    pub encrypted_descriptor: Vec<u8>,
    pub expires_at: i64,
}

#[derive(Clone, Debug)]
pub struct StoredNotification {
    pub peer_id: PeerId,
    pub notification_id: Vec<u8>,
    pub revision: i64,
    pub app_label: String,
    pub encrypted_preview: Option<Vec<u8>>,
    pub posted_at: i64,
}

#[derive(Clone, Debug)]
pub struct TransferHistoryRecord {
    pub transfer_id: Vec<u8>,
    pub peer_id: PeerId,
    pub direction: String,
    pub state: String,
    pub file_name: String,
    pub total_bytes: u64,
    pub committed_bytes: u64,
    pub updated_at: i64,
    pub final_path: Option<String>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, UnifyError> {
        let conn = Connection::open(path)
            .map_err(|e| UnifyError::TransientIo(format!("sqlite open failed: {e}")))?;
        let db = Self { conn };
        db.configure_and_migrate()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self, UnifyError> {
        let conn = Connection::open_in_memory()
            .map_err(|e| UnifyError::TransientIo(format!("sqlite memory open failed: {e}")))?;
        let db = Self { conn };
        db.configure_and_migrate()?;
        Ok(db)
    }

    fn configure_and_migrate(&self) -> Result<(), UnifyError> {
        self.conn
            .execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL;")
            .map_err(|e| UnifyError::TransientIo(format!("sqlite pragma failed: {e}")))?;

        let applied: bool = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='schema_meta')",
                [],
                |row| row.get(0),
            )
            .map_err(|e| UnifyError::TransientIo(format!("sqlite check failed: {e}")))?;

        let has_v1 = if applied {
            self.conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM schema_meta WHERE version = 1)",
                    [],
                    |row| row.get(0),
                )
                .map_err(|e| UnifyError::TransientIo(format!("sqlite version check failed: {e}")))?
        } else {
            false
        };

        if !has_v1 {
            let tx = self
                .conn
                .unchecked_transaction()
                .map_err(|e| UnifyError::TransientIo(format!("sqlite tx failed: {e}")))?;
            tx.execute_batch(MIGRATION_0001)
                .map_err(|e| UnifyError::TransientIo(format!("migration 0001 failed: {e}")))?;
            let checksum = hex::encode(Sha256::digest(MIGRATION_0001.as_bytes()));
            tx.execute(
                "INSERT INTO schema_meta (version, applied_at, checksum) VALUES (1, ?1, ?2)",
                params![Utc::now().timestamp_millis(), checksum],
            )
            .map_err(|e| UnifyError::TransientIo(format!("schema_meta insert failed: {e}")))?;
            tx.commit()
                .map_err(|e| UnifyError::TransientIo(format!("migration commit failed: {e}")))?;
        }
        Ok(())
    }

    pub fn schema_version(&self) -> Result<i64, UnifyError> {
        self.conn
            .query_row("SELECT COALESCE(MAX(version), 0) FROM schema_meta", [], |r| r.get(0))
            .map_err(|e| UnifyError::TransientIo(format!("schema_version query failed: {e}")))
    }

    pub fn upsert_peer(&self, peer: &PeerRecord) -> Result<(), UnifyError> {
        let trust = match peer.trust_state {
            TrustState::Discovered => "discovered",
            TrustState::PairingPending => "pairing_pending",
            TrustState::Trusted => "trusted",
            TrustState::Revoked => "revoked",
        };
        self.conn
            .execute(
                "INSERT INTO peers (peer_id, public_key, alias, reported_name, device_type, trust_state, grant_epoch, paired_at, last_seen)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(peer_id) DO UPDATE SET
                   public_key = excluded.public_key,
                   alias = COALESCE(excluded.alias, peers.alias),
                   reported_name = excluded.reported_name,
                   device_type = excluded.device_type,
                   trust_state = excluded.trust_state,
                   grant_epoch = excluded.grant_epoch,
                   paired_at = COALESCE(excluded.paired_at, peers.paired_at),
                   last_seen = excluded.last_seen",
                params![
                    peer.peer_id.as_bytes().as_slice(),
                    peer.public_key,
                    peer.alias,
                    peer.reported_name,
                    peer.device_type,
                    trust,
                    peer.grant_epoch.0 as i64,
                    peer.paired_at,
                    peer.last_seen,
                ],
            )
            .map_err(|e| UnifyError::TransientIo(format!("upsert_peer failed: {e}")))?;
        Ok(())
    }

    pub fn get_peer(&self, peer_id: &PeerId) -> Result<Option<PeerRecord>, UnifyError> {
        let row = self
            .conn
            .query_row(
                "SELECT peer_id, public_key, alias, reported_name, device_type, trust_state, grant_epoch, paired_at, last_seen
                 FROM peers WHERE peer_id = ?1",
                params![peer_id.as_bytes().as_slice()],
                |r| {
                    let id_bytes: Vec<u8> = r.get(0)?;
                    let trust_str: String = r.get(5)?;
                    let trust_state = match trust_str.as_str() {
                        "discovered" => TrustState::Discovered,
                        "pairing_pending" => TrustState::PairingPending,
                        "trusted" => TrustState::Trusted,
                        _ => TrustState::Revoked,
                    };
                    Ok(PeerRecord {
                        peer_id: PeerId::from_bytes(&id_bytes).unwrap_or(PeerId([0u8; 32])),
                        public_key: r.get(1)?,
                        alias: r.get(2)?,
                        reported_name: r.get(3)?,
                        device_type: r.get(4)?,
                        trust_state,
                        grant_epoch: GrantEpoch(r.get::<_, i64>(6)? as u64),
                        paired_at: r.get(7)?,
                        last_seen: r.get(8)?,
                    })
                },
            )
            .optional()
            .map_err(|e| UnifyError::TransientIo(format!("get_peer failed: {e}")))?;
        Ok(row)
    }

    pub fn revoke_peer(&self, peer_id: &PeerId) -> Result<GrantEpoch, UnifyError> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| UnifyError::TransientIo(format!("revoke tx failed: {e}")))?;
        tx.execute(
            "UPDATE peers SET trust_state = 'revoked', grant_epoch = grant_epoch + 1 WHERE peer_id = ?1",
            params![peer_id.as_bytes().as_slice()],
        )
        .map_err(|e| UnifyError::TransientIo(format!("revoke update failed: {e}")))?;
        tx.execute("DELETE FROM resource_roots WHERE lower(hex(root_id)) IN (SELECT resource_id FROM grants WHERE peer_id=?1 AND scope='m09.sync.receive')", params![peer_id.as_bytes().as_slice()])
            .map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        tx.execute(
            "DELETE FROM grants WHERE peer_id = ?1",
            params![peer_id.as_bytes().as_slice()],
        )
        .map_err(|e| UnifyError::TransientIo(format!("revoke grants delete failed: {e}")))?;
        tx.execute("DELETE FROM health_samples WHERE peer_id = ?1", params![peer_id.as_bytes().as_slice()])
            .map_err(|e| UnifyError::TransientIo(format!("revoke health delete failed: {e}")))?;
        tx.execute("DELETE FROM notifications WHERE peer_id = ?1", params![peer_id.as_bytes().as_slice()])
            .map_err(|e| UnifyError::TransientIo(format!("revoke notifications delete failed: {e}")))?;
        tx.execute("DELETE FROM handoff_items WHERE peer_id = ?1", params![peer_id.as_bytes().as_slice()])
            .map_err(|e| UnifyError::TransientIo(format!("revoke handoff delete failed: {e}")))?;
        tx.execute("DELETE FROM peer_routes WHERE peer_id = ?1", params![peer_id.as_bytes().as_slice()])
            .map_err(|e| UnifyError::TransientIo(format!("revoke routes delete failed: {e}")))?;
        tx.execute(
            "DELETE FROM outbox WHERE peer_id = ?1",
            params![peer_id.as_bytes().as_slice()],
        )
        .map_err(|e| UnifyError::TransientIo(format!("revoke outbox delete failed: {e}")))?;
        let new_epoch: i64 = tx
            .query_row(
                "SELECT grant_epoch FROM peers WHERE peer_id = ?1",
                params![peer_id.as_bytes().as_slice()],
                |r| r.get(0),
            )
            .map_err(|e| UnifyError::NotFound(format!("peer not found for revoke: {e}")))?;
        tx.commit()
            .map_err(|e| UnifyError::TransientIo(format!("revoke commit failed: {e}")))?;
        Ok(GrantEpoch(new_epoch as u64))
    }

    pub fn save_health_sample(&self, peer_id: &PeerId, sampled_at: i64, value: &str, stale_after: i64) -> Result<(), UnifyError> {
        let tx = self.conn.unchecked_transaction().map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        tx.execute("DELETE FROM health_samples WHERE peer_id=?1 AND metric_id='snapshot'", params![peer_id.as_bytes().as_slice()]).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        tx.execute("INSERT INTO health_samples(peer_id, metric_id, sampled_at, value, unit, source, stale_after) VALUES (?1, 'snapshot', ?2, ?3, 'json', 'peer', ?4)", params![peer_id.as_bytes().as_slice(), sampled_at, value, stale_after]).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        tx.commit().map_err(|e| UnifyError::TransientIo(e.to_string()))
    }

    pub fn last_health_sample(&self, peer_id: &PeerId) -> Result<Option<(i64, String, i64)>, UnifyError> {
        self.conn.query_row("SELECT sampled_at, value, stale_after FROM health_samples WHERE peer_id=?1 AND metric_id='snapshot' ORDER BY sampled_at DESC LIMIT 1", params![peer_id.as_bytes().as_slice()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional().map_err(|e| UnifyError::TransientIo(e.to_string()))
    }

    pub fn begin_file_transfer(&self, transfer_id: &[u8], peer_id: &PeerId, direction: &str, file_name: &str, total: u64, hash: &[u8]) -> Result<(), UnifyError> {
        self.insert_file_transfer(transfer_id, peer_id, direction, file_name, total, hash, "transferring")
    }

    pub fn begin_gallery_download(&self, transfer_id: &[u8], peer_id: &PeerId, file_name: &str, total: u64) -> Result<(), UnifyError> {
        self.insert_file_transfer(transfer_id, peer_id, "received", file_name, total, &[], "awaiting_original")
    }

    fn insert_file_transfer(&self, transfer_id: &[u8], peer_id: &PeerId, direction: &str, file_name: &str, total: u64, hash: &[u8], state: &str) -> Result<(), UnifyError> {
        let total = i64::try_from(total).map_err(|_| UnifyError::Quota("file size out of range".into()))?;
        let now = Utc::now().timestamp_millis();
        let tx = self.conn.unchecked_transaction().map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        tx.execute("INSERT INTO transfers(transfer_id, peer_id, direction, state, manifest_hash, collision_policy, total_bytes, created_at, updated_at) VALUES (?1, ?2, ?3, ?7, ?4, 'keep_both', ?5, ?6, ?6)", params![transfer_id, peer_id.as_bytes().as_slice(), direction, hash, total, now, state]).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        tx.execute("INSERT INTO transfer_items(transfer_id, item_id, relative_path, bytes, content_hash, state) VALUES (?1, 0, ?2, ?3, ?4, ?5)", params![transfer_id, file_name, total, hash, state]).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        tx.commit().map_err(|e| UnifyError::TransientIo(e.to_string()))
    }

    pub fn activate_gallery_download(&self, transfer_id: &[u8], total: u64, hash: &[u8]) -> Result<(), UnifyError> {
        let total = i64::try_from(total).map_err(|_| UnifyError::Quota("file size out of range".into()))?;
        let tx = self.conn.unchecked_transaction().map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        let changed = tx.execute("UPDATE transfers SET state='transferring', manifest_hash=?2, total_bytes=?3, updated_at=?4 WHERE transfer_id=?1 AND state='awaiting_original'", params![transfer_id, hash, total, Utc::now().timestamp_millis()]).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        if changed != 1 { return Err(UnifyError::Conflict("gallery download is no longer pending".into())); }
        tx.execute("UPDATE transfer_items SET state='transferring', content_hash=?2, bytes=?3 WHERE transfer_id=?1 AND item_id=0", params![transfer_id, hash, total]).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        tx.commit().map_err(|e| UnifyError::TransientIo(e.to_string()))
    }

    pub fn update_file_transfer(&self, transfer_id: &[u8], committed: Option<u64>, state: &str, final_path: Option<&str>) -> Result<(), UnifyError> {
        let tx = self.conn.unchecked_transaction().map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        tx.execute("UPDATE transfers SET committed_bytes=COALESCE(?2, committed_bytes), state=?3, updated_at=?4 WHERE transfer_id=?1", params![transfer_id, committed.map(|n| n as i64), state, Utc::now().timestamp_millis()]).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        tx.execute("UPDATE transfer_items SET state=?2, final_handle=COALESCE(?3, final_handle) WHERE transfer_id=?1 AND item_id=0", params![transfer_id, state, final_path]).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        tx.commit().map_err(|e| UnifyError::TransientIo(e.to_string()))
    }

    pub fn interrupt_unfinished_transfers(&self) -> Result<(), UnifyError> {
        let tx = self.conn.unchecked_transaction().map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        tx.execute("UPDATE transfer_items SET state='interrupted' WHERE state IN ('transferring','awaiting_original')", []).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        tx.execute("UPDATE transfers SET state='interrupted' WHERE state IN ('transferring','awaiting_original')", []).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        tx.commit().map_err(|e| UnifyError::TransientIo(e.to_string()))
    }

    pub fn recent_file_transfers(&self) -> Result<Vec<TransferHistoryRecord>, UnifyError> {
        let mut stmt = self.conn.prepare("SELECT t.transfer_id, t.peer_id, t.direction, t.state, i.relative_path, t.total_bytes, t.committed_bytes, t.updated_at, i.final_handle FROM transfers t JOIN transfer_items i ON t.transfer_id=i.transfer_id AND i.item_id=0 ORDER BY t.updated_at DESC LIMIT 100").map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Vec<u8>>(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get::<_, i64>(5)?, r.get::<_, i64>(6)?, r.get(7)?, r.get(8)?))).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        rows.map(|row| {
            let (transfer_id, peer, direction, state, file_name, total, committed, updated_at, final_path) = row.map_err(|e| UnifyError::TransientIo(e.to_string()))?;
            Ok(TransferHistoryRecord { transfer_id, peer_id: PeerId::from_bytes(&peer)?, direction, state, file_name, total_bytes: total as u64, committed_bytes: committed as u64, updated_at, final_path })
        }).collect()
    }

    pub fn store_forwarded_notification(&self, record: &StoredNotification, expiry: i64, removed: bool) -> Result<(), UnifyError> {
        self.conn.execute(
            "INSERT INTO notifications(peer_id, notification_id, revision, app_label, encrypted_preview, posted_at, expiry, removed) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(peer_id, notification_id) DO UPDATE SET revision=excluded.revision, app_label=excluded.app_label, encrypted_preview=excluded.encrypted_preview, posted_at=excluded.posted_at, expiry=excluded.expiry, removed=excluded.removed
             WHERE excluded.revision > notifications.revision",
            params![record.peer_id.as_bytes().as_slice(), record.notification_id, record.revision, record.app_label, record.encrypted_preview, record.posted_at, expiry, if removed { 1 } else { 0 }],
        ).map_err(|e| UnifyError::TransientIo(format!("store forwarded notification: {e}")))?;
        Ok(())
    }

    pub fn forwarded_notifications(&self, now_ms: i64) -> Result<Vec<StoredNotification>, UnifyError> {
        let mut stmt = self.conn.prepare("SELECT peer_id, notification_id, revision, app_label, encrypted_preview, posted_at FROM notifications WHERE removed=0 AND expiry>?1 ORDER BY posted_at DESC LIMIT 100")
            .map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        let rows = stmt.query_map(params![now_ms], |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))
            .map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        rows.map(|row| {
            let (peer, notification_id, revision, app_label, encrypted_preview, posted_at) = row.map_err(|e| UnifyError::TransientIo(e.to_string()))?;
            Ok(StoredNotification { peer_id: PeerId::from_bytes(&peer)?, notification_id, revision, app_label, encrypted_preview, posted_at })
        }).collect()
    }

    pub fn expire_notifications(&self, now_ms: i64) -> Result<(), UnifyError> {
        self.conn.execute("DELETE FROM notifications WHERE expiry<=?1", params![now_ms]).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        Ok(())
    }

    pub fn store_handoff(&self, activity_id: &[u8], peer_id: &PeerId, encrypted: &[u8], expires_at: i64) -> Result<(), UnifyError> {
        self.conn.execute("INSERT INTO handoff_items(activity_id, peer_id, type, encrypted_descriptor, expires_at, state) VALUES (?1, ?2, 'url', ?3, ?4, 'pending')",
            params![activity_id, peer_id.as_bytes().as_slice(), encrypted, expires_at])
            .map_err(|e| UnifyError::TransientIo(format!("store handoff: {e}")))?;
        Ok(())
    }

    pub fn pending_handoffs(&self, now_ms: i64) -> Result<Vec<StoredHandoff>, UnifyError> {
        let mut stmt = self.conn.prepare("SELECT activity_id, peer_id, encrypted_descriptor, expires_at FROM handoff_items WHERE type='url' AND state='pending' AND expires_at>?1 ORDER BY expires_at DESC LIMIT 100")
            .map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        let rows = stmt.query_map(params![now_ms], |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Vec<u8>>(1)?, r.get::<_, Vec<u8>>(2)?, r.get::<_, i64>(3)?)))
            .map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        rows.map(|row| {
            let (activity_id, peer, encrypted_descriptor, expires_at) = row.map_err(|e| UnifyError::TransientIo(e.to_string()))?;
            Ok(StoredHandoff { activity_id, peer_id: PeerId::from_bytes(&peer)?, encrypted_descriptor, expires_at })
        }).collect()
    }

    pub fn resolve_handoff(&self, activity_id: &[u8], disposition: &str, now_ms: i64) -> Result<bool, UnifyError> {
        let n = self.conn.execute("UPDATE handoff_items SET state=?2, encrypted_descriptor=X'' WHERE activity_id=?1 AND state='pending' AND expires_at>?3",
            params![activity_id, disposition, now_ms]).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        Ok(n == 1)
    }

    pub fn expire_handoffs(&self, now_ms: i64) -> Result<(), UnifyError> {
        self.conn.execute("DELETE FROM handoff_items WHERE expires_at<=?1", params![now_ms]).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        Ok(())
    }

    /// Persist an encrypted, authenticated route hint for a paired installation.
    pub fn save_authenticated_route(&self, peer_id: &PeerId, encrypted: &[u8], observed_at: i64, expires_at: i64) -> Result<(), UnifyError> {
        self.conn.execute(
            "INSERT INTO peer_routes(peer_id, route_id, transport, encrypted_endpoint, last_success, expiry) VALUES (?1, 'lan-tls', 'tcp-tls', ?2, ?3, ?4)
             ON CONFLICT(peer_id, route_id) DO UPDATE SET encrypted_endpoint=excluded.encrypted_endpoint, last_success=excluded.last_success, expiry=excluded.expiry",
            params![peer_id.as_bytes().as_slice(), encrypted, observed_at, expires_at],
        ).map_err(|e| UnifyError::TransientIo(format!("save route hint: {e}")))?;
        Ok(())
    }

    pub fn authenticated_route(&self, peer_id: &PeerId, now_ms: i64) -> Result<Option<Vec<u8>>, UnifyError> {
        self.conn.query_row(
            "SELECT encrypted_endpoint FROM peer_routes WHERE peer_id=?1 AND route_id='lan-tls' AND expiry>?2",
            params![peer_id.as_bytes().as_slice(), now_ms], |r| r.get(0),
        ).optional().map_err(|e| UnifyError::TransientIo(format!("load route hint: {e}")))
    }

    pub fn insert_grant(&self, grant: &GrantRecord) -> Result<(), UnifyError> {
        self.conn
            .execute(
                "INSERT INTO grants (grant_id, peer_id, scope, resource_id, operations, approved_at, expires_at, epoch)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    grant.grant_id.as_bytes().as_slice(),
                    grant.peer_id.as_bytes().as_slice(),
                    grant.scope,
                    grant.resource_id,
                    grant.operations,
                    grant.approved_at,
                    grant.expires_at,
                    grant.epoch.0 as i64,
                ],
            )
            .map_err(|e| UnifyError::TransientIo(format!("insert_grant failed: {e}")))?;
        Ok(())
    }

    /// Replace the local receive permission for a single native feature.
    pub fn clipboard_paused(&self) -> Result<bool, UnifyError> {
        let value: Option<String> = self.conn.query_row("SELECT value FROM settings WHERE namespace = 'clipboard' AND key = 'paused'", [], |row| row.get(0)).optional()
            .map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        Ok(value.as_deref() == Some("true"))
    }

    pub fn set_clipboard_paused(&self, paused: bool) -> Result<(), UnifyError> {
        self.conn.execute("INSERT INTO settings(namespace, key, value, updated_at) VALUES ('clipboard', 'paused', ?1, ?2) ON CONFLICT(namespace, key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![paused.to_string(), Utc::now().timestamp_millis()]).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        Ok(())
    }

    pub fn set_native_permission(&self, peer_id: &PeerId, scope: &str, enabled: bool) -> Result<(), UnifyError> {
        let peer = self.get_peer(peer_id)?.filter(|p| p.trust_state == TrustState::Trusted)
            .ok_or_else(|| UnifyError::Untrusted("peer is not trusted".into()))?;
        let tx = self.conn.unchecked_transaction().map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        tx.execute("DELETE FROM grants WHERE peer_id = ?1 AND scope = ?2", params![peer_id.as_bytes().as_slice(), scope])
            .map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        if enabled {
            tx.execute("INSERT INTO grants (grant_id, peer_id, scope, resource_id, operations, approved_at, expires_at, epoch) VALUES (?1, ?2, ?3, NULL, 'receive', ?4, NULL, ?5)",
                params![OperationId::new().as_bytes().as_slice(), peer_id.as_bytes().as_slice(), scope, Utc::now().timestamp_millis(), peer.grant_epoch.0 as i64])
                .map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        }
        tx.commit().map_err(|e| UnifyError::TransientIo(e.to_string()))
    }

    /// Atomically replace the receive-folder resource and its peer-scoped grant.
    pub fn set_sync_destination(&self, peer_id: &PeerId, encrypted_root: Option<&[u8]>) -> Result<(), UnifyError> {
        let peer = self.get_peer(peer_id)?.filter(|peer| peer.trust_state == TrustState::Trusted)
            .ok_or_else(|| UnifyError::Untrusted("peer is not trusted".into()))?;
        let tx = self.conn.unchecked_transaction().map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        tx.execute("DELETE FROM resource_roots WHERE lower(hex(root_id)) IN (SELECT resource_id FROM grants WHERE peer_id=?1 AND scope='m09.sync.receive')", params![peer_id.as_bytes().as_slice()]).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        tx.execute("DELETE FROM grants WHERE peer_id=?1 AND scope='m09.sync.receive'", params![peer_id.as_bytes().as_slice()]).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        if let Some(encrypted) = encrypted_root {
            let root = OperationId::new();
            tx.execute("INSERT INTO resource_roots(root_id, owner_local, type, platform_handle_encrypted, rights, label) VALUES (?1, 1, 'filesystem', ?2, 'write_keep_both', 'Selected folder')", params![root.as_bytes().as_slice(), encrypted]).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
            tx.execute("INSERT INTO grants(grant_id, peer_id, scope, resource_id, operations, approved_at, epoch) VALUES (?1, ?2, 'm09.sync.receive', ?3, 'receive', ?4, ?5)", params![OperationId::new().as_bytes().as_slice(), peer_id.as_bytes().as_slice(), hex::encode(root.as_bytes()), Utc::now().timestamp_millis(), peer.grant_epoch.0 as i64]).map_err(|e| UnifyError::TransientIo(e.to_string()))?;
        }
        tx.commit().map_err(|e| UnifyError::TransientIo(e.to_string()))
    }

    pub fn sync_destination(&self, peer_id: &PeerId) -> Result<Option<Vec<u8>>, UnifyError> {
        self.conn.query_row("SELECT r.platform_handle_encrypted FROM resource_roots r JOIN grants g ON lower(hex(r.root_id))=g.resource_id JOIN peers p ON p.peer_id=g.peer_id WHERE g.peer_id=?1 AND g.scope='m09.sync.receive' AND g.operations='receive' AND g.epoch=p.grant_epoch AND p.trust_state='trusted' AND (g.expires_at IS NULL OR g.expires_at>?2) AND r.owner_local=1 AND r.type='filesystem' AND r.rights='write_keep_both'", params![peer_id.as_bytes().as_slice(), Utc::now().timestamp_millis()], |row| row.get(0)).optional().map_err(|e| UnifyError::TransientIo(e.to_string()))
    }

    pub fn has_active_grant(
        &self,
        peer_id: &PeerId,
        scope: &str,
        resource_id: Option<&str>,
        operation: &str,
        now_ms: i64,
        current_epoch: GrantEpoch,
    ) -> Result<bool, UnifyError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT operations, resource_id, expires_at, epoch
                 FROM grants WHERE peer_id = ?1 AND scope = ?2",
            )
            .map_err(|e| UnifyError::TransientIo(format!("grant query prep failed: {e}")))?;

        let rows = stmt
            .query_map(params![peer_id.as_bytes().as_slice(), scope], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, i64>(3)? as u64,
                ))
            })
            .map_err(|e| UnifyError::TransientIo(format!("grant query failed: {e}")))?;

        for row in rows {
            let (ops, res, expires_at, epoch) =
                row.map_err(|e| UnifyError::TransientIo(format!("grant row failed: {e}")))?;
            if epoch != current_epoch.0 {
                continue;
            }
            if let Some(exp) = expires_at {
                if exp <= now_ms {
                    continue;
                }
            }
            let resource_matches = match (&res, resource_id) {
                (None, _) => true,
                (Some(granted_res), Some(req_res)) => granted_res == req_res,
                (Some(_), None) => false,
            };
            if resource_matches && ops.split(',').any(|o| o == operation || o == "*") {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn record_audit(
        &self,
        peer_id: Option<&PeerId>,
        module_id: &str,
        action_code: &str,
        outcome: &str,
        session_id: Option<&OperationId>,
    ) -> Result<(), UnifyError> {
        let id = OperationId::new();
        self.conn
            .execute(
                "INSERT INTO audit_events (event_id, peer_id, module_id, action_code, outcome, created_at, session_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    id.as_bytes().as_slice(),
                    peer_id.map(|p| p.as_bytes().as_slice()),
                    module_id,
                    action_code,
                    outcome,
                    Utc::now().timestamp_millis(),
                    session_id.map(|s| s.as_bytes().as_slice()),
                ],
            )
            .map_err(|e| UnifyError::TransientIo(format!("record_audit failed: {e}")))?;
        Ok(())
    }

    pub fn insert_inbox_note(
        &self,
        message_id: &OperationId,
        origin_id: &PeerId,
        body: &[u8],
        created_at_ms: i64,
        expires_at_ms: Option<i64>,
    ) -> Result<(), UnifyError> {
        self.conn
            .execute(
                "INSERT OR IGNORE INTO inbox_messages (message_id, origin_id, thread_id, encrypted_body, pinned, created_at, expiry)
                 VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6)",
                params![
                    message_id.as_bytes().as_slice(),
                    origin_id.as_bytes().as_slice(),
                    message_id.as_bytes().as_slice(),
                    body,
                    created_at_ms,
                    expires_at_ms,
                ],
            )
            .map_err(|e| UnifyError::TransientIo(format!("insert_inbox_note failed: {e}")))?;
        Ok(())
    }

    pub fn list_inbox_notes(&self, limit: i64) -> Result<Vec<(Vec<u8>, i64)>, UnifyError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT encrypted_body, created_at FROM inbox_messages ORDER BY created_at DESC LIMIT ?1",
            )
            .map_err(|e| UnifyError::TransientIo(format!("list_inbox_notes prep failed: {e}")))?;
        let rows = stmt
            .query_map(params![limit.clamp(1, 500)], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| UnifyError::TransientIo(format!("list_inbox_notes query failed: {e}")))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| UnifyError::TransientIo(format!("note row failed: {e}")))?);
        }
        Ok(out)
    }

    pub fn list_inbox_notes_with_ids(
        &self,
        limit: i64,
    ) -> Result<Vec<(String, Vec<u8>, i64)>, UnifyError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT message_id, encrypted_body, created_at FROM inbox_messages ORDER BY created_at DESC LIMIT ?1",
            )
            .map_err(|e| UnifyError::TransientIo(format!("list_inbox_notes_with_ids prep failed: {e}")))?;
        let rows = stmt
            .query_map(params![limit.clamp(1, 500)], |r| {
                let id_bytes: Vec<u8> = r.get(0)?;
                Ok((hex::encode(id_bytes), r.get(1)?, r.get(2)?))
            })
            .map_err(|e| UnifyError::TransientIo(format!("list_inbox_notes_with_ids query failed: {e}")))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| UnifyError::TransientIo(format!("note row failed: {e}")))?);
        }
        Ok(out)
    }

    pub fn delete_inbox_note(&self, message_id_hex: &str) -> Result<usize, UnifyError> {
        let id_bytes = hex::decode(message_id_hex.trim())
            .map_err(|e| UnifyError::InvalidArgument(format!("invalid message_id hex: {e}")))?;
        let count = self
            .conn
            .execute(
                "DELETE FROM inbox_messages WHERE message_id = ?1",
                params![id_bytes],
            )
            .map_err(|e| UnifyError::TransientIo(format!("delete_inbox_note failed: {e}")))?;
        Ok(count)
    }

    pub fn list_trusted_peers(&self) -> Result<Vec<PeerRecord>, UnifyError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT peer_id, public_key, alias, reported_name, device_type, trust_state, grant_epoch, paired_at, last_seen
                 FROM peers WHERE trust_state = 'trusted'",
            )
            .map_err(|e| UnifyError::TransientIo(format!("list_trusted_peers prep failed: {e}")))?;
        let rows = stmt
            .query_map([], |r| {
                let id_bytes: Vec<u8> = r.get(0)?;
                Ok(PeerRecord {
                    peer_id: PeerId::from_bytes(&id_bytes).unwrap_or(PeerId([0u8; 32])),
                    public_key: r.get(1)?,
                    alias: r.get(2)?,
                    reported_name: r.get(3)?,
                    device_type: r.get(4)?,
                    trust_state: TrustState::Trusted,
                    grant_epoch: GrantEpoch(r.get::<_, i64>(6)? as u64),
                    paired_at: r.get(7)?,
                    last_seen: r.get(8)?,
                })
            })
            .map_err(|e| UnifyError::TransientIo(format!("list_trusted_peers query failed: {e}")))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| UnifyError::TransientIo(format!("peer row failed: {e}")))?);
        }
        Ok(out)
    }

    pub fn list_audit_events(
        &self,
        limit: i64,
    ) -> Result<Vec<(String, String, String, i64)>, UnifyError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT module_id, action_code, outcome, created_at
                 FROM audit_events ORDER BY created_at DESC LIMIT ?1",
            )
            .map_err(|e| UnifyError::TransientIo(format!("list_audit_events prep failed: {e}")))?;
        let rows = stmt
            .query_map(params![limit.clamp(1, 500)], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .map_err(|e| UnifyError::TransientIo(format!("list_audit_events query failed: {e}")))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| UnifyError::TransientIo(format!("audit row failed: {e}")))?);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_and_revocation_invariants() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.schema_version().unwrap(), 1);

        let peer_id = PeerId([7u8; 32]);
        db.upsert_peer(&PeerRecord {
            peer_id,
            public_key: vec![9u8; 32],
            alias: Some("Test Phone".into()),
            reported_name: "Pixel".into(),
            device_type: "phone".into(),
            trust_state: TrustState::Trusted,
            grant_epoch: GrantEpoch(1),
            paired_at: Some(100),
            last_seen: Some(200),
        })
        .unwrap();

        db.insert_grant(&GrantRecord {
            grant_id: OperationId::new(),
            peer_id,
            scope: "m01.transfer".into(),
            resource_id: None,
            operations: "send,receive".into(),
            approved_at: 100,
            expires_at: Some(5000),
            epoch: GrantEpoch(1),
        })
        .unwrap();

        assert!(db
            .has_active_grant(&peer_id, "m01.transfer", None, "send", 200, GrantEpoch(1))
            .unwrap());
        assert!(!db
            .has_active_grant(&peer_id, "m01.transfer", None, "delete", 200, GrantEpoch(1))
            .unwrap());

        let new_epoch = db.revoke_peer(&peer_id).unwrap();
        assert_eq!(new_epoch, GrantEpoch(2));
        assert!(!db
            .has_active_grant(&peer_id, "m01.transfer", None, "send", 200, new_epoch)
            .unwrap());
        assert_eq!(db.get_peer(&peer_id).unwrap().unwrap().trust_state, TrustState::Revoked);
    }

    #[test]
    fn inbox_note_insert_list_with_id_and_delete() {
        let db = Database::open_in_memory().unwrap();
        let peer_id = PeerId([3u8; 32]);
        let id = OperationId::new();
        db.insert_inbox_note(&id, &peer_id, b"delete me", 1000, None).unwrap();

        let rows = db.list_inbox_notes_with_ids(10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].1, b"delete me");
        let id_hex = rows[0].0.clone();

        let deleted = db.delete_inbox_note(&id_hex).unwrap();
        assert_eq!(deleted, 1);
        assert!(db.list_inbox_notes_with_ids(10).unwrap().is_empty());
        assert!(db.delete_inbox_note("not-valid-hex").is_err());
    }
}
