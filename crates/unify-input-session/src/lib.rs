use serde::{Deserialize, Serialize};
use unify_types::{GrantEpoch, OperationId, PeerId, UnifyError};

/// Bounded input lease ensuring no stuck keys or silent restart (§9.1, M04/M14/M22).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InputLease {
    pub session_id: OperationId,
    pub controller_peer: PeerId,
    pub grant_epoch: GrantEpoch,
    pub expires_at_ms: i64,
    pub active: bool,
}

impl InputLease {
    pub fn validate(&self, now_ms: i64, current_epoch: GrantEpoch) -> Result<(), UnifyError> {
        if !self.active {
            return Err(UnifyError::Cancelled("input lease is inactive".into()));
        }
        if self.grant_epoch != current_epoch {
            return Err(UnifyError::Revoked("input lease epoch is stale".into()));
        }
        if now_ms >= self.expires_at_ms {
            return Err(UnifyError::Expired("input lease expired".into()));
        }
        Ok(())
    }

    pub fn release_all(&mut self) {
        self.active = false;
    }
}

/// Normalized pointer/touch coordinate mapped to content rect (ignore letterboxing).
pub fn normalize_coord(value: f32, offset: f32, extent: f32) -> Option<f32> {
    if extent <= 0.0 {
        return None;
    }
    let norm = (value - offset) / extent;
    if !(0.0..=1.0).contains(&norm) {
        return None;
    }
    Some(norm)
}
