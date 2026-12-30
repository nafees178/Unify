use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use unify_types::{OperationId, PeerId, UnifyError};

use crate::is_safe_handoff_url;

// ============================================================================
// M07 — Unified Gallery / One-Way Photo Backup (R3)
// ============================================================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaEntry {
    pub media_id: String,
    pub album_id: String,
    pub content_hash: [u8; 32],
    pub size_bytes: u64,
    pub captured_at_ms: i64,
}

/// Exact-hash deduplicating one-way backup planner (M07-T03).
/// Never deletes originals or existing backup copies.
pub fn plan_gallery_backup(
    candidates: &[MediaEntry],
    already_backed_up_hashes: &HashSet<[u8; 32]>,
    allowed_albums: &HashSet<String>,
    max_file_bytes: u64,
) -> Vec<MediaEntry> {
    let mut seen = already_backed_up_hashes.clone();
    let mut queue = Vec::new();
    for item in candidates {
        if !allowed_albums.contains(&item.album_id) {
            continue;
        }
        if item.size_bytes > max_file_bytes {
            continue;
        }
        if seen.insert(item.content_hash) {
            queue.push(item.clone());
        }
    }
    queue
}

// ============================================================================
// M13 — Universal Handoff (R3)
// ============================================================================

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HandoffActivity {
    pub activity_id: OperationId,
    pub origin_peer: PeerId,
    pub activity_type: String,
    pub url: String,
    pub expires_at_ms: i64,
}

impl HandoffActivity {
    pub fn validate(&self, now_ms: i64) -> Result<(), UnifyError> {
        if now_ms >= self.expires_at_ms {
            return Err(UnifyError::Expired("handoff activity expired".into()));
        }
        if !is_safe_handoff_url(&self.url) {
            return Err(UnifyError::InvalidArgument(
                "unsafe URL scheme rejected for handoff".into(),
            ));
        }
        Ok(())
    }
}

// ============================================================================
// M14 — Wireless Controller / Touchpad / Presentation Remote (R3)
// ============================================================================

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresentationAction {
    NextSlide,
    PreviousSlide,
    StartPresentation,
    EndPresentation,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControllerCommand {
    MovePointer { dx: i32, dy: i32 },
    Click { right_button: bool },
    Scroll { dy: i32 },
    Presentation(PresentationAction),
    EmergencyStop,
}

// ============================================================================
// M15 — Universal Media Controls (R3)
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaAction {
    Play,
    Pause,
    Next,
    Previous,
    Mute,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NowPlayingState {
    pub session_key: String,
    pub revision: u64,
    pub title: String,
    pub artist: Option<String>,
    pub playing: bool,
    pub supported_actions: Vec<MediaAction>,
}

impl NowPlayingState {
    pub fn can_execute(&self, action: MediaAction) -> Result<(), UnifyError> {
        if self.supported_actions.contains(&action) {
            Ok(())
        } else {
            Err(UnifyError::Unsupported(format!(
                "media action {:?} not supported by session",
                action
            )))
        }
    }
}

// ============================================================================
// M17 — Find My Device (R3)
// ============================================================================

pub const MAX_RING_DURATION_SECS: u32 = 60;
pub const RING_COOLDOWN_MS: i64 = 15_000;

#[derive(Default)]
pub struct RingRateLimiter {
    last_ring_ms: HashMap<PeerId, i64>,
}

impl RingRateLimiter {
    /// Enforce opt-in cooldown and bounded duration (never bypasses OS DND).
    pub fn allow_ring(
        &mut self,
        peer_id: PeerId,
        duration_secs: u32,
        now_ms: i64,
    ) -> Result<u32, UnifyError> {
        if let Some(&prev) = self.last_ring_ms.get(&peer_id) {
            if now_ms.saturating_sub(prev) < RING_COOLDOWN_MS {
                return Err(UnifyError::Busy("ring request rate-limited (cooldown active)".into()));
            }
        }
        let clamped = duration_secs.clamp(1, MAX_RING_DURATION_SECS);
        self.last_ring_ms.insert(peer_id, now_ms);
        Ok(clamped)
    }
}

// ============================================================================
// M19 — Continuity Document Scanner (R3)
// ============================================================================

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScannedPage {
    pub page_index: u32,
    pub content_hash: [u8; 32],
    pub width_px: u32,
    pub height_px: u32,
    pub mime_type: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScanBundle {
    pub bundle_id: OperationId,
    pub suggested_name: String,
    pub pages: Vec<ScannedPage>,
}

impl ScanBundle {
    pub fn validate(&self) -> Result<(), UnifyError> {
        if self.pages.is_empty() {
            return Err(UnifyError::InvalidArgument("scan bundle must contain at least one page".into()));
        }
        if self.pages.len() > 200 {
            return Err(UnifyError::Quota("scan bundle exceeds 200-page limit".into()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_backup_filters_album_size_and_duplicates() {
        let allowed: HashSet<String> = ["camera".into()].into_iter().collect();
        let existing: HashSet<[u8; 32]> = [[1u8; 32]].into_iter().collect();
        let items = vec![
            MediaEntry { media_id: "1".into(), album_id: "camera".into(), content_hash: [1u8; 32], size_bytes: 100, captured_at_ms: 1 },
            MediaEntry { media_id: "2".into(), album_id: "camera".into(), content_hash: [2u8; 32], size_bytes: 200, captured_at_ms: 2 },
            MediaEntry { media_id: "3".into(), album_id: "camera".into(), content_hash: [2u8; 32], size_bytes: 200, captured_at_ms: 3 },
            MediaEntry { media_id: "4".into(), album_id: "private".into(), content_hash: [3u8; 32], size_bytes: 100, captured_at_ms: 4 },
            MediaEntry { media_id: "5".into(), album_id: "camera".into(), content_hash: [4u8; 32], size_bytes: 9999, captured_at_ms: 5 },
        ];
        let plan = plan_gallery_backup(&items, &existing, &allowed, 1000);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].media_id, "2");
    }

    #[test]
    fn ring_cooldown_and_duration_clamping() {
        let mut limiter = RingRateLimiter::default();
        let peer = PeerId([9u8; 32]);
        assert_eq!(limiter.allow_ring(peer, 300, 1000).unwrap(), MAX_RING_DURATION_SECS);
        assert!(limiter.allow_ring(peer, 10, 5000).is_err());
        assert_eq!(limiter.allow_ring(peer, 10, 20_000).unwrap(), 10);
    }

    #[test]
    fn handoff_validation_and_media_gating() {
        let h = HandoffActivity {
            activity_id: OperationId::new(),
            origin_peer: PeerId([1u8; 32]),
            activity_type: "url".into(),
            url: "https://example.org".into(),
            expires_at_ms: 1000,
        };
        assert!(h.validate(500).is_ok());
        assert!(h.validate(1000).is_err());

        let np = NowPlayingState {
            session_key: "vlc".into(),
            revision: 1,
            title: "Track".into(),
            artist: None,
            playing: true,
            supported_actions: vec![MediaAction::Pause],
        };
        assert!(np.can_execute(MediaAction::Pause).is_ok());
        assert!(np.can_execute(MediaAction::Next).is_err());
    }

    #[test]
    fn scan_bundle_limits() {
        let empty = ScanBundle { bundle_id: OperationId::new(), suggested_name: "doc.pdf".into(), pages: vec![] };
        assert!(empty.validate().is_err());
        let ok = ScanBundle {
            bundle_id: OperationId::new(),
            suggested_name: "doc.pdf".into(),
            pages: vec![ScannedPage {
                page_index: 0,
                content_hash: [0u8; 32],
                width_px: 1000,
                height_px: 1400,
                mime_type: "image/jpeg".into(),
            }],
        };
        assert!(ok.validate().is_ok());
    }
}
