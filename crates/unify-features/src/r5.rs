use serde::{Deserialize, Serialize};
use unify_types::PeerId;

// ============================================================================
// M06 — Communications (policy-gated contracts; no default dialer/SMS bypass)
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallSubCapability {
    IncomingAlert,
    NativeDialOffer,
    FullCallControl,
    BluetoothHfpAudio,
    SmsComposeIntent,
    FullSmsAccess,
}

pub fn default_m06_enabled(cap: CallSubCapability) -> bool {
    // Only native dial offer & compose intents are enabled without privileged roles/HFP proof.
    matches!(cap, CallSubCapability::IncomingAlert | CallSubCapability::NativeDialOffer | CallSubCapability::SmsComposeIntent)
}

// ============================================================================
// M18 — Proximity PC Lock (warning -> debounce -> lock-only; never auto-unlock)
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProximityDecision {
    NoAction,
    ShowWarning,
    LockWorkstation,
}

pub struct ProximityLockRule {
    pub enabled: bool,
    pub target_peer: PeerId,
    pub warning_after_ms: i64,
    pub lock_after_ms: i64,
    pub cooldown_ms: i64,
    last_seen_ms: i64,
    last_lock_ms: Option<i64>,
}

impl ProximityLockRule {
    pub fn new(target_peer: PeerId, now_ms: i64) -> Self {
        Self {
            enabled: false, // opt-in only
            target_peer,
            warning_after_ms: 15_000,
            lock_after_ms: 30_000,
            cooldown_ms: 120_000,
            last_seen_ms: now_ms,
            last_lock_ms: None,
        }
    }

    pub fn record_seen(&mut self, now_ms: i64) {
        self.last_seen_ms = now_ms;
    }

    pub fn evaluate(&mut self, now_ms: i64) -> ProximityDecision {
        if !self.enabled {
            return ProximityDecision::NoAction;
        }
        if let Some(prev) = self.last_lock_ms {
            if now_ms.saturating_sub(prev) < self.cooldown_ms {
                return ProximityDecision::NoAction;
            }
        }
        let absent_ms = now_ms.saturating_sub(self.last_seen_ms);
        if absent_ms >= self.lock_after_ms {
            self.last_lock_ms = Some(now_ms);
            ProximityDecision::LockWorkstation
        } else if absent_ms >= self.warning_after_ms {
            ProximityDecision::ShowWarning
        } else {
            ProximityDecision::NoAction
        }
    }
}

// ============================================================================
// M22 — Drawing Tablet / Stylus Bridge
// ============================================================================

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct StylusSample {
    pub norm_x: f32,
    pub norm_y: f32,
    pub pressure: Option<f32>,
    pub tilt_x_deg: Option<f32>,
    pub tilt_y_deg: Option<f32>,
    pub is_eraser: bool,
}

impl StylusSample {
    /// Clamp normalized coordinates safely inside [0, 1].
    pub fn clamped(&self) -> Self {
        Self {
            norm_x: self.norm_x.clamp(0.0, 1.0),
            norm_y: self.norm_y.clamp(0.0, 1.0),
            pressure: self.pressure.map(|p| p.clamp(0.0, 1.0)),
            tilt_x_deg: self.tilt_x_deg.map(|t| t.clamp(-90.0, 90.0)),
            tilt_y_deg: self.tilt_y_deg.map(|t| t.clamp(-90.0, 90.0)),
            is_eraser: self.is_eraser,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proximity_lock_debounces_warns_and_never_triggers_when_disabled() {
        let mut rule = ProximityLockRule::new(PeerId([4u8; 32]), 0);
        assert_eq!(rule.evaluate(40_000), ProximityDecision::NoAction);

        rule.enabled = true;
        assert_eq!(rule.evaluate(10_000), ProximityDecision::NoAction);
        assert_eq!(rule.evaluate(20_000), ProximityDecision::ShowWarning);
        assert_eq!(rule.evaluate(35_000), ProximityDecision::LockWorkstation);
        // Cooldown prevents lock storm
        assert_eq!(rule.evaluate(40_000), ProximityDecision::NoAction);
    }

    #[test]
    fn m06_defaults_disable_restricted_call_audio_and_sms() {
        assert!(default_m06_enabled(CallSubCapability::NativeDialOffer));
        assert!(!default_m06_enabled(CallSubCapability::FullSmsAccess));
        assert!(!default_m06_enabled(CallSubCapability::BluetoothHfpAudio));
    }

    #[test]
    fn stylus_sample_clamps_coordinates() {
        let s = StylusSample {
            norm_x: 1.4,
            norm_y: -0.2,
            pressure: Some(1.5),
            tilt_x_deg: Some(120.0),
            tilt_y_deg: None,
            is_eraser: false,
        }
        .clamped();
        assert_eq!(s.norm_x, 1.0);
        assert_eq!(s.norm_y, 0.0);
        assert_eq!(s.pressure, Some(1.0));
        assert_eq!(s.tilt_x_deg, Some(90.0));
    }
}
