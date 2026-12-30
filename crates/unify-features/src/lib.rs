use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use unify_types::{modules, Capability, CapabilityStatus, OperationId, PeerId, UnifyError};

pub mod r3;
pub mod r5;

/// Build the initial capability catalog reflecting documented R0–R6 statuses
/// honestly (no unsupported feature claimed as available).
pub fn default_capabilities() -> Vec<Capability> {
    let cap = |id: &str, dir: &str, status: CapabilityStatus, reason: &str, consent: bool| {
        Capability {
            module_id: id.into(),
            direction: dir.into(),
            version_major: 1,
            version_minor: 0,
            status,
            reason: reason.into(),
            max_payload_bytes: 1_048_576,
            requires_fresh_consent: consent,
        }
    };

    vec![
        cap(modules::M01_FILE_TRANSFER, "both", CapabilityStatus::Available, "core transfer engine ready", false),
        cap(modules::M02_EXTENDED_DISPLAY, "send", CapabilityStatus::Experimental, "requires signed IddCx driver gate (SP01)", true),
        cap(modules::M03_CLIPBOARD, "both", CapabilityStatus::Available, "manual explicit send/receive ready", false),
        cap(modules::M04_UNIVERSAL_INPUT, "send", CapabilityStatus::Conditional, "requires SP09 HID/consent qualification", true),
        cap(modules::M05_NOTIFICATIONS, "receive", CapabilityStatus::PermissionRequired, "requires explicit Android NLS opt-in", false),
        cap(modules::M06_COMMUNICATIONS, "receive", CapabilityStatus::Conditional, "native dialer/contacts first; call audio/SMS gated", true),
        cap(modules::M07_GALLERY, "both", CapabilityStatus::Conditional, "scheduled R3 after M01 qualification", false),
        cap(modules::M08_MIRROR, "receive", CapabilityStatus::Experimental, "requires MediaProjection consent & WebRTC broker", true),
        cap(modules::M09_SYNC, "both", CapabilityStatus::Conditional, "one-way R3; two-way R5", false),
        cap(modules::M10_CAMERA, "receive", CapabilityStatus::Conditional, "requires SP07 MF virtual camera gate", true),
        cap(modules::M11_MICROPHONE, "receive", CapabilityStatus::Conditional, "requires SP08 signed virtual audio driver", true),
        cap(modules::M12_AUDIO, "send", CapabilityStatus::Conditional, "WASAPI loopback planned R4", true),
        cap(modules::M13_HANDOFF, "both", CapabilityStatus::Available, "safe-scheme URL handoff primitive ready", false),
        cap(modules::M14_CONTROLLER, "receive", CapabilityStatus::Conditional, "SendInput unlocked desktop R3", true),
        cap(modules::M15_MEDIA_CONTROL, "both", CapabilityStatus::Conditional, "GSMTC/MediaSession planned R3", false),
        cap(modules::M16_HEALTH, "both", CapabilityStatus::Available, "availability, battery, RTT ready", false),
        cap(modules::M17_RING, "both", CapabilityStatus::Conditional, "opt-in ring planned R3", false),
        cap(modules::M18_PROXIMITY_LOCK, "receive", CapabilityStatus::Conditional, "lock-only rule planned R5", false),
        cap(modules::M19_SCANNER, "receive", CapabilityStatus::Conditional, "CameraX + OpenCV planned R3", false),
        cap(modules::M20_INBOX, "both", CapabilityStatus::Available, "durable offline notes/inbox primitive ready", false),
        cap(modules::M21_HOTSPOT, "both", CapabilityStatus::Conditional, "guided hotspot flow planned R6", false),
        cap(modules::M22_STYLUS, "receive", CapabilityStatus::Conditional, "requires SP09 pressure/tilt verification", true),
        cap(modules::M23_PLUGINS, "both", CapabilityStatus::Disabled, "SDK runtime disabled by default (R6)", true),
        cap(modules::M24_AUTOMATION, "both", CapabilityStatus::Disabled, "DAG validator ready; executor gated R3/R6", false),
    ]
}

/// Safe URL scheme allowlist for M13 handoff and M01/M20 links.
pub fn is_safe_handoff_url(url: &str) -> bool {
    if url.len() > 4096 || url.chars().any(|c| c.is_control() || c.is_whitespace()) { return false; }
    url::Url::parse(url).is_ok_and(|uri| matches!(uri.scheme(), "http" | "https") && uri.host().is_some() && uri.username().is_empty() && uri.password().is_none())
}

// ============================================================================
// M03 — Universal Clipboard (manual-first, dedup, private pause, OTP filter)
// ============================================================================

pub const MAX_CLIPBOARD_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClipboardItem {
    pub item_id: OperationId,
    pub origin_peer: PeerId,
    pub content_hash: [u8; 32],
    pub generation: u64,
    pub mime_type: String,
    pub text: String,
    pub is_manual: bool,
    pub created_at_ms: i64,
}

/// Best-effort sensitive content detector (OTP codes / private keys).
/// Per §8 M03-T04: never claim perfect detection; always offer private pause.
pub fn looks_sensitive(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.contains("BEGIN PRIVATE KEY") || trimmed.contains("BEGIN RSA PRIVATE KEY") {
        return true;
    }
    // Obvious standalone 6-8 digit OTP codes
    if (6..=8).contains(&trimmed.len()) && trimmed.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    false
}

/// Stateful clipboard deduplicator suppressing echo loops and respecting private mode.
pub struct ClipboardGuard {
    pub private_mode: bool,
    last_hash: Option<[u8; 32]>,
    generation: u64,
}

impl Default for ClipboardGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl ClipboardGuard {
    pub fn new() -> Self {
        Self {
            private_mode: false,
            last_hash: None,
            generation: 0,
        }
    }

    pub fn prepare_send(
        &mut self,
        origin_peer: PeerId,
        text: &str,
        is_manual: bool,
    ) -> Result<Option<ClipboardItem>, UnifyError> {
        if self.private_mode {
            return Ok(None);
        }
        if text.len() > MAX_CLIPBOARD_BYTES {
            return Err(UnifyError::Quota("clipboard text exceeds max size".into()));
        }
        if !is_manual && looks_sensitive(text) {
            return Ok(None);
        }
        let hash: [u8; 32] = Sha256::digest(text.as_bytes()).into();
        if self.last_hash == Some(hash) {
            return Ok(None); // suppress rebroadcast echo loop
        }
        self.last_hash = Some(hash);
        self.generation += 1;
        Ok(Some(ClipboardItem {
            item_id: OperationId::new(),
            origin_peer,
            content_hash: hash,
            generation: self.generation,
            mime_type: "text/plain".into(),
            text: text.to_string(),
            is_manual,
            created_at_ms: Utc::now().timestamp_millis(),
        }))
    }
}

// ============================================================================
// M16 — Device Health Monitoring
// ============================================================================

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HealthStatus {
    pub peer_id: PeerId,
    pub online: bool,
    pub battery_percent: Option<u8>,
    pub charging: Option<bool>,
    pub storage_free_bytes: Option<u64>,
    pub storage_total_bytes: Option<u64>,
    pub rtt_ms: Option<u32>,
    pub route_label: String,
    pub sampled_at_ms: i64,
    pub stale_after_ms: i64,
}

impl HealthStatus {
    pub fn is_stale(&self, now_ms: i64) -> bool {
        now_ms >= self.stale_after_ms
    }

    pub fn low_battery_alert(&self, threshold_percent: u8) -> bool {
        match (self.battery_percent, self.charging) {
            (Some(pct), Some(false)) => pct <= threshold_percent,
            _ => false,
        }
    }
}

// ============================================================================
// M20 — Personal Messaging / Durable Inbox
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteDeliveryState {
    Queued,
    Sent,
    Acked,
    Read,
    Expired,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InboxNote {
    pub message_id: OperationId,
    pub origin_id: PeerId,
    pub body_text: String,
    pub created_at_ms: i64,
    pub expires_at_ms: i64,
    pub state: NoteDeliveryState,
}

/// Idempotent in-memory inbox deduplicator keyed by message ID.
#[derive(Default)]
pub struct InboxDedup {
    seen: HashSet<OperationId>,
}

impl InboxDedup {
    pub fn accept(&mut self, note: &InboxNote, now_ms: i64) -> Result<bool, UnifyError> {
        if note.body_text.len() > 64 * 1024 {
            return Err(UnifyError::Quota("note body exceeds 64 KiB cap".into()));
        }
        if now_ms >= note.expires_at_ms {
            return Err(UnifyError::Expired("note expired before delivery".into()));
        }
        Ok(self.seen.insert(note.message_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_dedup_private_mode_and_otp_filter() {
        let mut guard = ClipboardGuard::new();
        let peer = PeerId([1u8; 32]);

        // Auto-send suppresses obvious OTP
        assert!(guard.prepare_send(peer, "482910", false).unwrap().is_none());
        // Manual send works and deduplicates identical repeat
        assert!(guard.prepare_send(peer, "hello unify", true).unwrap().is_some());
        assert!(guard.prepare_send(peer, "hello unify", true).unwrap().is_none());
        // Private mode blocks everything
        guard.private_mode = true;
        assert!(guard.prepare_send(peer, "new text", true).unwrap().is_none());
    }

    #[test]
    fn inbox_dedup_and_expiry() {
        let mut dedup = InboxDedup::default();
        let note = InboxNote {
            message_id: OperationId::new(),
            origin_id: PeerId([2u8; 32]),
            body_text: "Meet at 5pm".into(),
            created_at_ms: 100,
            expires_at_ms: 500,
            state: NoteDeliveryState::Queued,
        };
        assert!(dedup.accept(&note, 200).unwrap());
        assert!(!dedup.accept(&note, 250).unwrap()); // duplicate ignored
        assert!(dedup.accept(&note, 500).is_err()); // expired rejected
    }

    #[test]
    fn health_staleness_and_low_battery_alert() {
        let hs = HealthStatus {
            peer_id: PeerId([3u8; 32]),
            online: true,
            battery_percent: Some(12),
            charging: Some(false),
            storage_free_bytes: Some(10_000),
            storage_total_bytes: Some(100_000),
            rtt_ms: Some(4),
            route_label: "Wi-Fi LAN".into(),
            sampled_at_ms: 100,
            stale_after_ms: 1000,
        };
        assert!(hs.low_battery_alert(15));
        assert!(!hs.is_stale(500));
        assert!(hs.is_stale(1000));
    }

    #[test]
    fn handoff_url_allowlist() {
        assert!(is_safe_handoff_url("https://example.com"));
        assert!(!is_safe_handoff_url("file:///C:/Windows/cmd.exe"));
        assert!(!is_safe_handoff_url("javascript:alert(1)"));
        assert!(!is_safe_handoff_url("https://"));
        assert!(!is_safe_handoff_url("https://user:password@example.com"));
        assert!(!is_safe_handoff_url("https://example.com/\n"));
    }
}
