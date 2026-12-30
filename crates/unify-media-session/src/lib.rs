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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MediaSessionInfo {
    pub session_id: OperationId,
    pub peer_id: PeerId,
    pub kind: MediaSessionKind,
    pub state: MediaSessionState,
    pub codec: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<u32>,
    pub rtt_ms: Option<u32>,
    pub dropped_frames: u64,
}

impl MediaSessionInfo {
    /// Local emergency stop never awaits network ACK (§9.3).
    pub fn stop_local(&mut self) {
        self.state = MediaSessionState::Stopped;
    }
}
