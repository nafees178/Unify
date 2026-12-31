use serde::{Deserialize, Serialize};
use unify_identity::PairingInvite;
use unify_types::UnifyError;

pub mod mdns;
pub use mdns::{
    build_announcement_packet, build_query_packet, detect_local_ipv4, is_unify_query_packet,
    list_local_ipv4_interfaces, parse_announcement_packet, spawn_mdns_loop, LocalInterface,
    MdnsPeer, MDNS_ADDR, MDNS_PORT,
};

/// DNS-SD service type advertised over LAN (§5.1).
pub const SERVICE_TYPE: &str = "_unify._tcp.local.";

/// Minimal TXT announcement fields (§5.1). Never exposes contacts, filenames,
/// battery levels, or stable private identities.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveryAnnouncement {
    pub protocol_version: u32,
    pub temp_discovery_id: String,
    pub port: u16,
    pub pairing_available: bool,
}

impl DiscoveryAnnouncement {
    pub fn to_txt_pairs(&self) -> Vec<(String, String)> {
        vec![
            ("v".into(), self.protocol_version.to_string()),
            ("id".into(), self.temp_discovery_id.clone()),
            ("p".into(), self.port.to_string()),
            (
                "pair".into(),
                if self.pairing_available { "1" } else { "0" }.into(),
            ),
        ]
    }
}

/// Serialize a pairing invitation for QR code encoding.
pub fn encode_qr_invite(invite: &PairingInvite) -> Result<String, UnifyError> {
    serde_json::to_string(invite)
        .map_err(|e| UnifyError::InvalidArgument(format!("qr invite encode failed: {e}")))
}

/// Parse a QR pairing invitation and reject expired or incompatible versions.
pub fn decode_qr_invite(raw: &str, now_ms: i64) -> Result<PairingInvite, UnifyError> {
    if raw.len() > 2048 {
        return Err(UnifyError::InvalidArgument("qr invite payload too large".into()));
    }
    let invite: PairingInvite = serde_json::from_str(raw)
        .map_err(|e| UnifyError::InvalidArgument(format!("invalid qr invite: {e}")))?;
    if invite.protocol_major != 1 {
        return Err(UnifyError::VersionMismatch(format!(
            "unsupported invite protocol major {}",
            invite.protocol_major
        )));
    }
    if invite.is_expired(now_ms) {
        return Err(UnifyError::Expired("pairing invitation has expired".into()));
    }
    Ok(invite)
}

/// Versioned QR bootstrap payload containing NO private keys or reusable secrets.
/// Scanning initiates a normal SAS-verified pairing handshake where both users confirm.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QrBootstrapPayload {
    pub version: u32,
    pub display_name: String,
    pub device_type: String,
    pub host: String,
    pub port: u16,
    pub expires_at_ms: i64,
    pub peer_id: String,
    pub certificate_fingerprint: String,
}

fn validate_qr_bootstrap(payload: &QrBootstrapPayload) -> Result<(), UnifyError> {
    if payload.version != 2 { return Err(UnifyError::VersionMismatch("unsupported QR bootstrap version".into())); }
    let ip = payload.host.parse::<std::net::IpAddr>().map_err(|_| UnifyError::InvalidArgument("invalid QR host address".into()))?;
    if ip.is_unspecified() || ip.is_multicast() || payload.port == 0 { return Err(UnifyError::InvalidArgument("invalid QR endpoint".into())); }
    for fingerprint in [&payload.peer_id, &payload.certificate_fingerprint] {
        if fingerprint.len() != 64 || !fingerprint.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(UnifyError::InvalidArgument("invalid QR identity fingerprint".into()));
        }
    }
    Ok(())
}

pub fn encode_qr_bootstrap(payload: &QrBootstrapPayload) -> Result<String, UnifyError> {
    validate_qr_bootstrap(payload)?;
    serde_json::to_string(payload)
        .map_err(|e| UnifyError::InvalidArgument(format!("qr bootstrap encode failed: {e}")))
}

pub fn decode_qr_bootstrap(raw: &str, now_ms: i64) -> Result<QrBootstrapPayload, UnifyError> {
    if raw.len() > 1024 {
        return Err(UnifyError::InvalidArgument("qr bootstrap payload too large".into()));
    }
    let payload: QrBootstrapPayload = serde_json::from_str(raw)
        .map_err(|e| UnifyError::InvalidArgument(format!("invalid qr bootstrap: {e}")))?;
    validate_qr_bootstrap(&payload)?;
    if now_ms >= payload.expires_at_ms {
        return Err(UnifyError::Expired("qr bootstrap has expired".into()));
    }
    if payload.expires_at_ms - now_ms > 600_000 {
        return Err(UnifyError::InvalidArgument("QR expiry exceeds ten minutes".into()));
    }
    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use unify_types::PeerId;

    #[test]
    fn qr_invite_roundtrip_and_expiry() {
        let inv = PairingInvite::new(PeerId([5u8; 32]), "192.168.1.20:4242".into(), 1000);
        let raw = encode_qr_invite(&inv).unwrap();
        let parsed = decode_qr_invite(&raw, 500).unwrap();
        assert_eq!(parsed.address, "192.168.1.20:4242");
        assert!(decode_qr_invite(&raw, 1000).is_err());
    }

    #[test]
    fn qr_bootstrap_roundtrip_rejects_expiry_and_wildcard() {
        let p = QrBootstrapPayload {
            version: 2,
            peer_id: "ab".repeat(32),
            certificate_fingerprint: "cd".repeat(32),
            display_name: "Pixel".into(),
            device_type: "phone".into(),
            host: "192.168.1.55".into(),
            port: 45123,
            expires_at_ms: 5000,
        };
        let raw = encode_qr_bootstrap(&p).unwrap();
        let decoded = decode_qr_bootstrap(&raw, 1000).unwrap();
        assert_eq!(decoded, p);
        assert!(decode_qr_bootstrap(&raw, 5000).is_err());

        let bad = QrBootstrapPayload { host: "0.0.0.0".into(), ..p };
        assert!(encode_qr_bootstrap(&bad).is_err());
    }
}
