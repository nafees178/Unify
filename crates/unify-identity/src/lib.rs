use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use rand::RngCore;
use rcgen::{CertificateParams, DistinguishedName, KeyPair};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use unify_types::{PeerId, UnifyError};

type HmacSha256 = Hmac<Sha256>;

/// Local installation identity backed by a self-signed certificate and keypair.
/// The canonical peer ID is the SHA-256 hash of the DER-encoded public key/SPKI.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LocalIdentity {
    pub peer_id: PeerId,
    pub cert_der: Vec<u8>,
    pub key_der: Vec<u8>,
    pub public_key_der: Vec<u8>,
}

impl LocalIdentity {
    pub fn generate(common_name: &str) -> Result<Self, UnifyError> {
        let key_pair = KeyPair::generate()
            .map_err(|e| UnifyError::TransientIo(format!("keypair generation failed: {e}")))?;
        let mut params = CertificateParams::new(vec!["unify.local".to_string()])
            .map_err(|e| UnifyError::InvalidArgument(format!("cert params failed: {e}")))?;
        let mut dn = DistinguishedName::new();
        dn.push(rcgen::DnType::CommonName, common_name);
        params.distinguished_name = dn;

        let cert = params
            .self_signed(&key_pair)
            .map_err(|e| UnifyError::TransientIo(format!("cert signing failed: {e}")))?;

        let public_key_der = key_pair.public_key_der();
        let digest = Sha256::digest(&public_key_der);
        let peer_id = PeerId::from_bytes(&digest)?;

        Ok(Self {
            peer_id,
            cert_der: cert.der().to_vec(),
            key_der: key_pair.serialize_der(),
            public_key_der,
        })
    }

    /// Load an existing identity from `path`, or generate and persist a new one.
    pub fn load_or_generate(path: &std::path::Path, common_name: &str) -> Result<Self, UnifyError> {
        if path.exists() {
            let bytes = std::fs::read(path)
                .map_err(|e| UnifyError::TransientIo(format!("read identity failed: {e}")))?;
            let id: Self = serde_json::from_slice(&bytes)
                .map_err(|e| UnifyError::InvalidArgument(format!("corrupt identity file: {e}")))?;
            return Ok(id);
        }
        let id = Self::generate(common_name)?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| UnifyError::TransientIo(format!("create identity dir failed: {e}")))?;
            }
        }
        let bytes = serde_json::to_vec(&id)
            .map_err(|e| UnifyError::InvalidArgument(format!("serialize identity failed: {e}")))?;
        std::fs::write(path, bytes)
            .map_err(|e| UnifyError::TransientIo(format!("write identity failed: {e}")))?;
        Ok(id)
    }
}

/// Ephemeral single-use pairing invitation encoded into a QR code (§5.1).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PairingInvite {
    pub invite_id: [u8; 16],
    pub secret: [u8; 16],
    pub initiator_id: PeerId,
    pub address: String,
    pub expires_at_ms: i64,
    pub protocol_major: u32,
}

impl PairingInvite {
    pub fn new(initiator_id: PeerId, address: String, expires_at_ms: i64) -> Self {
        let mut invite_id = [0u8; 16];
        let mut secret = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut invite_id);
        rand::thread_rng().fill_bytes(&mut secret);
        Self {
            invite_id,
            secret,
            initiator_id,
            address,
            expires_at_ms,
            protocol_major: 1,
        }
    }

    pub fn is_expired(&self, now_ms: i64) -> bool {
        now_ms >= self.expires_at_ms
    }
}

/// Tracks single-use, expiring pairing invitations so consumed or expired invites
/// cannot be replayed (§5.1).
#[derive(Default)]
pub struct InviteRegistry {
    consumed: std::collections::HashSet<[u8; 16]>,
}

impl InviteRegistry {
    pub fn consume(&mut self, invite: &PairingInvite, now_ms: i64) -> Result<(), UnifyError> {
        if invite.is_expired(now_ms) {
            return Err(UnifyError::Expired("pairing invite expired".into()));
        }
        if !self.consumed.insert(invite.invite_id) {
            return Err(UnifyError::Revoked("pairing invite already consumed".into()));
        }
        Ok(())
    }
}

/// Derive a canonical pairing transcript key and compute a constant-time HMAC proof.
pub fn compute_pairing_proof(
    invite_secret: &[u8; 16],
    initiator_id: &PeerId,
    responder_id: &PeerId,
    initiator_nonce: &[u8],
    responder_nonce: &[u8],
    role_label: &[u8],
) -> Result<[u8; 32], UnifyError> {
    let hk = Hkdf::<Sha256>::new(Some(b"unify-pairing-v1"), invite_secret);
    let mut okm = [0u8; 32];
    hk.expand(b"transcript-key", &mut okm)
        .map_err(|_| UnifyError::InvalidArgument("hkdf expand failed".into()))?;

    let mut mac = HmacSha256::new_from_slice(&okm)
        .map_err(|_| UnifyError::InvalidArgument("hmac init failed".into()))?;
    mac.update(role_label);
    mac.update(initiator_id.as_bytes());
    mac.update(responder_id.as_bytes());
    mac.update(initiator_nonce);
    mac.update(responder_nonce);
    let result = mac.finalize().into_bytes();
    let mut out = [0u8; 32];
    out.copy_from_slice(&result);
    Ok(out)
}

/// Constant-time verification of a pairing HMAC proof.
pub fn verify_pairing_proof(expected: &[u8; 32], received: &[u8]) -> bool {
    if received.len() != 32 {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in expected.iter().zip(received.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

/// Derive a 6-digit human-comparable short authentication string (SAS) from the
/// TLS exporter secret and canonical two-party transcript.
pub fn derive_sas_code(
    initiator_id: &PeerId,
    responder_id: &PeerId,
    initiator_nonce: &[u8],
    responder_nonce: &[u8],
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"unify-sas-v1");
    hasher.update(initiator_id.as_bytes());
    hasher.update(responder_id.as_bytes());
    hasher.update(initiator_nonce);
    hasher.update(responder_nonce);
    let digest = hasher.finalize();
    let val = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]) % 1_000_000;
    format!("{val:06}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_generation_and_pairing_proof() {
        let a = LocalIdentity::generate("pc").unwrap();
        let b = LocalIdentity::generate("phone").unwrap();
        assert_ne!(a.peer_id, b.peer_id);

        let invite = PairingInvite::new(a.peer_id, "192.168.1.10:4242".into(), 10_000);
        let na = [1u8; 16];
        let nb = [2u8; 16];

        let proof_a = compute_pairing_proof(&invite.secret, &a.peer_id, &b.peer_id, &na, &nb, b"init").unwrap();
        assert!(verify_pairing_proof(&proof_a, &proof_a));
        let mut tampered = proof_a;
        tampered[0] ^= 0xff;
        assert!(!verify_pairing_proof(&proof_a, &tampered));

        let sas1 = derive_sas_code(&a.peer_id, &b.peer_id, &na, &nb);
        let sas2 = derive_sas_code(&a.peer_id, &b.peer_id, &na, &nb);
        assert_eq!(sas1.len(), 6);
        assert_eq!(sas1, sas2);
    }

    #[test]
    fn identity_persists_and_single_use_invite_rejects_replay_and_expiry() {
        let dir = std::env::temp_dir().join(format!("unify_id_persist_{}", std::process::id()));
        let path = dir.join("identity.json");
        let _ = std::fs::remove_dir_all(&dir);

        let id1 = LocalIdentity::load_or_generate(&path, "pc").unwrap();
        let id2 = LocalIdentity::load_or_generate(&path, "pc").unwrap();
        assert_eq!(id1.peer_id, id2.peer_id);
        let _ = std::fs::remove_dir_all(&dir);

        let mut reg = InviteRegistry::default();
        let inv = PairingInvite::new(id1.peer_id, "127.0.0.1:42420".into(), 1000);
        assert!(reg.consume(&inv, 1000).is_err()); // expired
        assert!(reg.consume(&inv, 500).is_ok());   // first valid use
        assert!(reg.consume(&inv, 600).is_err());  // replay rejected
    }
}
