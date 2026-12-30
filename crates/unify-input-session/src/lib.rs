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

/// Device rectangle in the M04 Universal Control layout graph.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LayoutRect {
    pub peer_id: PeerId,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandoffEdge {
    Left,
    Right,
    Top,
    Bottom,
}

/// Determine if a point crosses out of `source` into an adjacent `target` rect (M04-T01).
pub fn find_edge_handoff<'a>(
    source: &LayoutRect,
    targets: &'a [LayoutRect],
    cursor_x: i32,
    cursor_y: i32,
    edge_threshold_px: i32,
) -> Option<(&'a LayoutRect, HandoffEdge)> {
    let near_left = cursor_x <= source.x + edge_threshold_px;
    let near_right = cursor_x >= source.x + source.width - edge_threshold_px;
    let near_top = cursor_y <= source.y + edge_threshold_px;
    let near_bottom = cursor_y >= source.y + source.height - edge_threshold_px;

    for target in targets {
        if target.peer_id == source.peer_id {
            continue;
        }
        let y_overlap = cursor_y >= target.y && cursor_y <= target.y + target.height;
        let x_overlap = cursor_x >= target.x && cursor_x <= target.x + target.width;
        if near_right && target.x >= source.x + source.width && y_overlap {
            return Some((target, HandoffEdge::Right));
        }
        if near_left && target.x + target.width <= source.x && y_overlap {
            return Some((target, HandoffEdge::Left));
        }
        if near_bottom && target.y >= source.y + source.height && x_overlap {
            return Some((target, HandoffEdge::Bottom));
        }
        if near_top && target.y + target.height <= source.y && x_overlap {
            return Some((target, HandoffEdge::Top));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_handoff_detects_right_adjacent_tablet() {
        let pc = LayoutRect { peer_id: PeerId([1u8; 32]), x: 0, y: 0, width: 1920, height: 1080 };
        let tablet = LayoutRect { peer_id: PeerId([2u8; 32]), x: 1920, y: 0, width: 1280, height: 800 };
        let targets = [tablet.clone()];
        let hit = find_edge_handoff(&pc, &targets, 1919, 400, 4).unwrap();
        assert_eq!(hit.0.peer_id, tablet.peer_id);
        assert_eq!(hit.1, HandoffEdge::Right);
        assert!(find_edge_handoff(&pc, &[tablet], 500, 400, 4).is_none());
    }

    #[test]
    fn input_lease_rejects_stale_epoch_and_expiry() {
        let mut lease = InputLease {
            session_id: OperationId::new(),
            controller_peer: PeerId([3u8; 32]),
            grant_epoch: GrantEpoch(1),
            expires_at_ms: 1000,
            active: true,
        };
        assert!(lease.validate(500, GrantEpoch(1)).is_ok());
        assert!(lease.validate(500, GrantEpoch(2)).is_err());
        assert!(lease.validate(1000, GrantEpoch(1)).is_err());
        lease.release_all();
        assert!(lease.validate(500, GrantEpoch(1)).is_err());
    }
}
