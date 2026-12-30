use unify_types::{modules, Capability, CapabilityStatus};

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
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}
