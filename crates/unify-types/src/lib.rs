use serde::{Deserialize, Serialize};
use std::fmt;
use thiserror::Error;
use uuid::Uuid;

/// Canonical 32-byte SPKI SHA-256 fingerprint uniquely identifying a peer installation.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PeerId(pub [u8; 32]);

impl PeerId {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, UnifyError> {
        let arr: [u8; 32] = bytes.try_into().map_err(|_| {
            UnifyError::InvalidArgument(format!("expected 32-byte peer ID, got {}", bytes.len()))
        })?;
        Ok(Self(arr))
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    pub fn to_hex(&self) -> String {
        hex::encode(self.0)
    }

    pub fn short_hex(&self) -> String {
        hex::encode(&self.0[..6])
    }
}

impl fmt::Debug for PeerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PeerId({})", self.short_hex())
    }
}

impl fmt::Display for PeerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_hex())
    }
}

/// Stable identifier for an operation, message, session, or transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OperationId(pub Uuid);

impl OperationId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn as_bytes(&self) -> &[u8; 16] {
        self.0.as_bytes()
    }
}

impl Default for OperationId {
    fn default() -> Self {
        Self::new()
    }
}

/// Monotonic authorization epoch incremented on revocation or trust change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
pub struct GrantEpoch(pub u64);

/// Device platform reported during authenticated handshake.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Windows,
    Android,
    Linux,
    MacOs,
    Other(String),
}

/// Device form factor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceType {
    Desktop,
    Laptop,
    Phone,
    Tablet,
    Unknown,
}

/// Trust state of a known peer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustState {
    Discovered,
    PairingPending,
    Trusted,
    Revoked,
}

/// Connection lifecycle state machine per §5.1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionState {
    Discovered,
    PairingPending,
    TrustedOffline,
    Connecting,
    Authenticated,
    Negotiated,
    Active,
    Draining,
    Offline,
    Revoked,
    Error,
}

/// Module availability state projected to UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityStatus {
    Available,
    Disabled,
    PermissionRequired,
    Conditional,
    Experimental,
    Unsupported,
}

/// Capability descriptor advertised during `Hello` / `HelloAck`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capability {
    pub module_id: String,
    pub direction: String,
    pub version_major: u32,
    pub version_minor: u32,
    pub status: CapabilityStatus,
    pub reason: String,
    pub max_payload_bytes: u64,
    pub requires_fresh_consent: bool,
}

/// QoS priority classes per §5.1 (0 is highest priority).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum QosPriority {
    /// Stop, revoke, lease release (reserved capacity).
    CriticalControl = 0,
    /// Consent prompts, control RPCs, ACKs.
    InteractiveControl = 1,
    /// State replication and interactive requests.
    State = 2,
    /// Active user-initiated transfers.
    ActiveTransfer = 3,
    /// Background backups and thumbnails.
    Background = 4,
}

/// Stable error codes matching the wire protocol §5.1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    Untrusted,
    Revoked,
    PermissionRequired,
    UserDeclined,
    Unsupported,
    VersionMismatch,
    Offline,
    Expired,
    Busy,
    Quota,
    NotFound,
    InvalidArgument,
    IntegrityFailed,
    Conflict,
    Cancelled,
    OsRestricted,
    TransientIo,
}

/// Structured, redacted error type shared across Unify crates.
#[derive(Error, Debug, Clone)]
pub enum UnifyError {
    #[error("untrusted peer: {0}")]
    Untrusted(String),
    #[error("peer or grant revoked: {0}")]
    Revoked(String),
    #[error("permission required: {0}")]
    PermissionRequired(String),
    #[error("user declined request: {0}")]
    UserDeclined(String),
    #[error("unsupported capability: {0}")]
    Unsupported(String),
    #[error("protocol version mismatch: {0}")]
    VersionMismatch(String),
    #[error("peer offline: {0}")]
    Offline(String),
    #[error("expired: {0}")]
    Expired(String),
    #[error("busy: {0}")]
    Busy(String),
    #[error("quota exceeded: {0}")]
    Quota(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
    #[error("integrity verification failed: {0}")]
    IntegrityFailed(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("cancelled: {0}")]
    Cancelled(String),
    #[error("OS restricted: {0}")]
    OsRestricted(String),
    #[error("transient I/O error: {0}")]
    TransientIo(String),
}

impl UnifyError {
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::Untrusted(_) => ErrorCode::Untrusted,
            Self::Revoked(_) => ErrorCode::Revoked,
            Self::PermissionRequired(_) => ErrorCode::PermissionRequired,
            Self::UserDeclined(_) => ErrorCode::UserDeclined,
            Self::Unsupported(_) => ErrorCode::Unsupported,
            Self::VersionMismatch(_) => ErrorCode::VersionMismatch,
            Self::Offline(_) => ErrorCode::Offline,
            Self::Expired(_) => ErrorCode::Expired,
            Self::Busy(_) => ErrorCode::Busy,
            Self::Quota(_) => ErrorCode::Quota,
            Self::NotFound(_) => ErrorCode::NotFound,
            Self::InvalidArgument(_) => ErrorCode::InvalidArgument,
            Self::IntegrityFailed(_) => ErrorCode::IntegrityFailed,
            Self::Conflict(_) => ErrorCode::Conflict,
            Self::Cancelled(_) => ErrorCode::Cancelled,
            Self::OsRestricted(_) => ErrorCode::OsRestricted,
            Self::TransientIo(_) => ErrorCode::TransientIo,
        }
    }
}

/// Core domain events emitted over the internal EventBus.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CoreEvent {
    PeerDiscovered {
        peer_hint: String,
        address: String,
        pairing_available: bool,
    },
    PeerStateChanged {
        peer_id: PeerId,
        state: ConnectionState,
    },
    GrantChanged {
        peer_id: PeerId,
        scope: String,
        granted: bool,
        epoch: GrantEpoch,
    },
    TransferProgress {
        transfer_id: OperationId,
        peer_id: PeerId,
        committed_bytes: u64,
        total_bytes: u64,
    },
    TransferCompleted {
        transfer_id: OperationId,
        peer_id: PeerId,
        verified: bool,
    },
    NoteReceived {
        message_id: OperationId,
        origin_peer: PeerId,
    },
    ClipboardReceived {
        item_id: OperationId,
        origin_peer: PeerId,
        mime_type: String,
    },
    HealthUpdated {
        peer_id: PeerId,
        battery_percent: Option<u8>,
        charging: Option<bool>,
        rtt_ms: Option<u32>,
    },
    SessionStopped {
        session_id: OperationId,
        reason: String,
    },
}

/// Stable module ID registry matching §8 (M01–M24).
pub mod modules {
    pub const M01_FILE_TRANSFER: &str = "m01.transfer";
    pub const M02_EXTENDED_DISPLAY: &str = "m02.display";
    pub const M03_CLIPBOARD: &str = "m03.clipboard";
    pub const M04_UNIVERSAL_INPUT: &str = "m04.input";
    pub const M05_NOTIFICATIONS: &str = "m05.notifications";
    pub const M06_COMMUNICATIONS: &str = "m06.communications";
    pub const M07_GALLERY: &str = "m07.gallery";
    pub const M08_MIRROR: &str = "m08.mirror";
    pub const M09_SYNC: &str = "m09.sync";
    pub const M10_CAMERA: &str = "m10.camera";
    pub const M11_MICROPHONE: &str = "m11.microphone";
    pub const M12_AUDIO: &str = "m12.audio";
    pub const M13_HANDOFF: &str = "m13.handoff";
    pub const M14_CONTROLLER: &str = "m14.controller";
    pub const M15_MEDIA_CONTROL: &str = "m15.media";
    pub const M16_HEALTH: &str = "m16.health";
    pub const M17_RING: &str = "m17.ring";
    pub const M18_PROXIMITY_LOCK: &str = "m18.proximity";
    pub const M19_SCANNER: &str = "m19.scanner";
    pub const M20_INBOX: &str = "m20.inbox";
    pub const M21_HOTSPOT: &str = "m21.hotspot";
    pub const M22_STYLUS: &str = "m22.stylus";
    pub const M23_PLUGINS: &str = "m23.plugins";
    pub const M24_AUTOMATION: &str = "m24.automation";
}

/// Deterministic initiator selection for simultaneous connections (§5.1).
/// Returns true if `local` should keep the outbound connection as initiator.
pub fn is_canonical_initiator(local: &PeerId, remote: &PeerId) -> bool {
    local.0 < remote.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peer_id_roundtrip_and_ordering() {
        let a = PeerId([1u8; 32]);
        let b = PeerId([2u8; 32]);
        assert!(is_canonical_initiator(&a, &b));
        assert!(!is_canonical_initiator(&b, &a));
        assert_eq!(PeerId::from_bytes(a.as_bytes()).unwrap(), a);
        assert!(PeerId::from_bytes(&[0u8; 16]).is_err());
    }
}
