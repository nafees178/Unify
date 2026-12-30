use serde::{Deserialize, Serialize};
use unify_identity::PairingInvite;
use unify_types::UnifyError;

pub mod mdns;
pub use mdns::{
    build_announcement_packet, build_query_packet, detect_local_ipv4, parse_announcement_packet,
    spawn_mdns_loop, MdnsPeer, MDNS_ADDR, MDNS_PORT,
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
}
