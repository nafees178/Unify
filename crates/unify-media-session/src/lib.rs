use serde::{Deserialize, Serialize};
use unify_types::{OperationId, PeerId};

/// Realtime media session kinds covering M02, M08, M10, M11, M12.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaSessionKind {
    ExtendedDisplay,
    DuplicateDisplay,
    AndroidMirror,
    ContinuityCamera,
    WirelessMic,
    AudioStream,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaSessionState {
    Offering,
    AwaitingConsent,
    Negotiating,
    Active,
    Paused,
    Stopped,
    Failed,
}

/// Authenticated local-only WebRTC signaling envelope (§5.1).
/// No STUN/TURN servers are configured by default on offline LAN.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WebRtcSignal {
    Offer { sdp: String, dtls_fingerprint: String },
    Answer { sdp: String, dtls_fingerprint: String },
    IceCandidate { candidate: String, sdp_mid: String },
}

/// Negotiate the highest common video codec preferring hardware H.264, VP8 fallback (§3.2).
pub fn negotiate_video_codec(local: &[&str], remote: &[&str]) -> Option<String> {
    for pref in ["h264", "vp8", "av1"] {
        if local.iter().any(|c| c.eq_ignore_ascii_case(pref))
            && remote.iter().any(|c| c.eq_ignore_ascii_case(pref))
        {
            return Some(pref.to_string());
        }
    }
    None
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QualityProfile {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate_kbps: u32,
}

impl QualityProfile {
    pub fn baseline_720p30() -> Self {
        Self { width: 1280, height: 720, fps: 30, bitrate_kbps: 4_000 }
    }

    pub fn hd_1080p60() -> Self {
        Self { width: 1920, height: 1080, fps: 60, bitrate_kbps: 10_000 }
    }

    /// Adaptive quality downgrade per M02-T03: reduce bitrate before resolution.
    pub fn adapt_for_congestion(&mut self, packet_loss_pct: f32, rtt_ms: u32) {
        if packet_loss_pct >= 5.0 || rtt_ms >= 150 {
            if self.bitrate_kbps > 2_000 {
                self.bitrate_kbps = (self.bitrate_kbps * 3 / 4).max(1_500);
            } else if self.height > 720 {
                self.width = 1280;
                self.height = 720;
                self.fps = self.fps.min(30);
            } else if self.fps > 24 {
                self.fps = 24;
            }
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MediaSessionInfo {
    pub session_id: OperationId,
    pub peer_id: PeerId,
    pub kind: MediaSessionKind,
    pub state: MediaSessionState,
    pub codec: String,
    pub profile: QualityProfile,
    pub rtt_ms: Option<u32>,
    pub dropped_frames: u64,
}

impl MediaSessionInfo {
    /// Local emergency stop never awaits network ACK (§9.3).
    pub fn stop_local(&mut self) {
        self.state = MediaSessionState::Stopped;
    }

    /// Reconnects never silently reuse an active capture/display approval.
    pub fn on_disconnect(&mut self) {
        if matches!(self.state, MediaSessionState::Active | MediaSessionState::Paused) {
            self.state = MediaSessionState::Stopped;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adaptive_quality_lowers_bitrate_before_resolution() {
        let mut p = QualityProfile::hd_1080p60();
        p.adapt_for_congestion(8.0, 180);
        assert_eq!(p.height, 1080);
        assert!(p.bitrate_kbps < 10_000);
    }

    #[test]
    fn codec_negotiation_prefers_h264_then_vp8() {
        assert_eq!(
            negotiate_video_codec(&["vp8", "h264"], &["h264", "vp8"]).as_deref(),
            Some("h264")
        );
        assert_eq!(
            negotiate_video_codec(&["vp8"], &["h264", "vp8"]).as_deref(),
            Some("vp8")
        );
        assert!(negotiate_video_codec(&["av1"], &["h264"]).is_none());
    }

    #[test]
    fn disconnect_terminates_active_media_session() {
        let mut s = MediaSessionInfo {
            session_id: OperationId::new(),
            peer_id: PeerId([1u8; 32]),
            kind: MediaSessionKind::ExtendedDisplay,
            state: MediaSessionState::Active,
            codec: "h264".into(),
            profile: QualityProfile::baseline_720p30(),
            rtt_ms: Some(12),
            dropped_frames: 0,
        };
        s.on_disconnect();
        assert_eq!(s.state, MediaSessionState::Stopped);
    }
}
