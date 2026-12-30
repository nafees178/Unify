use bytes::BytesMut;
use rand::RngCore;
use tokio::io::{AsyncRead, AsyncWrite};
use unify_identity::{
    compute_pairing_proof, verify_pairing_proof, LocalIdentity, PairingInvite,
};
use unify_protocol::{v1, MAX_FRAME_BYTES, PROTOCOL_MAJOR, PROTOCOL_MINOR};
use unify_types::{GrantEpoch, PeerId, UnifyError};

use crate::{read_envelope, write_envelope};

#[derive(Clone, Debug)]
pub struct PairingOutcome {
    pub remote_peer_id: PeerId,
    pub remote_device_name: String,
    pub remote_device_type: String,
    pub grant_epoch: GrantEpoch,
}

/// Initiator side of the authenticated pairing handshake (§5.1):
/// PairHello → PairChallenge → PairConfirm → PairCommit.
pub async fn run_pairing_initiator<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    local: &LocalIdentity,
    invite: &PairingInvite,
    device_name: &str,
    device_type: &str,
    user_approved: bool,
) -> Result<PairingOutcome, UnifyError> {
    let mut init_nonce = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut init_nonce);

    let hello = v1::Envelope {
        protocol_major: PROTOCOL_MAJOR,
        protocol_minor: PROTOCOL_MINOR,
        sender_id: local.peer_id.as_bytes().to_vec(),
        module_id: "core.pairing".into(),
        message_kind: v1::MessageKind::PairHello as i32,
        schema_version: 1,
        payload: Some(v1::envelope::Payload::PairHello(v1::PairHello {
            invite_id: invite.invite_id.to_vec(),
            initiator_nonce: init_nonce.to_vec(),
            initiator_fingerprint: local.peer_id.as_bytes().to_vec(),
            protocol_major: PROTOCOL_MAJOR,
            protocol_minor: PROTOCOL_MINOR,
            device_name: device_name.into(),
            device_type: device_type.into(),
            listening_port: 0,
        })),
        ..Default::default()
    };
    write_envelope(stream, &hello, MAX_FRAME_BYTES).await?;

    let mut buf = BytesMut::new();
    let challenge_env = read_envelope(stream, &mut buf, MAX_FRAME_BYTES).await?;
    let challenge = match challenge_env.payload {
        Some(v1::envelope::Payload::PairChallenge(c)) => c,
        _ => return Err(UnifyError::InvalidArgument("expected PairChallenge".into())),
    };
    if challenge.invite_id != invite.invite_id {
        return Err(UnifyError::InvalidArgument("invite ID mismatch".into()));
    }
    let responder_id = PeerId::from_bytes(&challenge.responder_fingerprint)?;
    let expected_resp_proof = compute_pairing_proof(
        &invite.secret,
        &local.peer_id,
        &responder_id,
        &init_nonce,
        &challenge.responder_nonce,
        b"responder",
    )?;
    if !verify_pairing_proof(&expected_resp_proof, &challenge.hmac_proof) {
        return Err(UnifyError::Untrusted("invalid responder pairing proof".into()));
    }

    let init_proof = compute_pairing_proof(
        &invite.secret,
        &local.peer_id,
        &responder_id,
        &init_nonce,
        &challenge.responder_nonce,
        b"initiator",
    )?;

    let confirm = v1::Envelope {
        protocol_major: PROTOCOL_MAJOR,
        protocol_minor: PROTOCOL_MINOR,
        sender_id: local.peer_id.as_bytes().to_vec(),
        recipient_id: responder_id.as_bytes().to_vec(),
        module_id: "core.pairing".into(),
        message_kind: v1::MessageKind::PairConfirm as i32,
        schema_version: 1,
        payload: Some(v1::envelope::Payload::PairConfirm(v1::PairConfirm {
            invite_id: invite.invite_id.to_vec(),
            initiator_proof: init_proof.to_vec(),
            approved: user_approved,
        })),
        ..Default::default()
    };
    write_envelope(stream, &confirm, MAX_FRAME_BYTES).await?;

    let commit_env = read_envelope(stream, &mut buf, MAX_FRAME_BYTES).await?;
    let commit = match commit_env.payload {
        Some(v1::envelope::Payload::PairCommit(c)) => c,
        _ => return Err(UnifyError::InvalidArgument("expected PairCommit".into())),
    };
    if !commit.committed {
        return Err(UnifyError::UserDeclined("pairing rejected by responder".into()));
    }

    Ok(PairingOutcome {
        remote_peer_id: responder_id,
        remote_device_name: challenge.device_name,
        remote_device_type: challenge.device_type,
        grant_epoch: GrantEpoch(commit.grant_epoch.max(1)),
    })
}

/// Responder side of the authenticated pairing handshake (§5.1).
pub async fn run_pairing_responder<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    local: &LocalIdentity,
    invite: &PairingInvite,
    device_name: &str,
    device_type: &str,
    user_approved: bool,
) -> Result<PairingOutcome, UnifyError> {
    let mut buf = BytesMut::new();
    let hello_env = read_envelope(stream, &mut buf, MAX_FRAME_BYTES).await?;
    let hello = match hello_env.payload {
        Some(v1::envelope::Payload::PairHello(h)) => h,
        _ => return Err(UnifyError::InvalidArgument("expected PairHello".into())),
    };
    if hello.invite_id != invite.invite_id {
        return Err(UnifyError::InvalidArgument("invite ID mismatch".into()));
    }
    let initiator_id = PeerId::from_bytes(&hello.initiator_fingerprint)?;

    let mut resp_nonce = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut resp_nonce);

    let resp_proof = compute_pairing_proof(
        &invite.secret,
        &initiator_id,
        &local.peer_id,
        &hello.initiator_nonce,
        &resp_nonce,
        b"responder",
    )?;

    let challenge = v1::Envelope {
        protocol_major: PROTOCOL_MAJOR,
        protocol_minor: PROTOCOL_MINOR,
        sender_id: local.peer_id.as_bytes().to_vec(),
        recipient_id: initiator_id.as_bytes().to_vec(),
        module_id: "core.pairing".into(),
        message_kind: v1::MessageKind::PairChallenge as i32,
        schema_version: 1,
        payload: Some(v1::envelope::Payload::PairChallenge(v1::PairChallenge {
            invite_id: invite.invite_id.to_vec(),
            responder_nonce: resp_nonce.to_vec(),
            responder_fingerprint: local.peer_id.as_bytes().to_vec(),
            hmac_proof: resp_proof.to_vec(),
            device_name: device_name.into(),
            device_type: device_type.into(),
        })),
        ..Default::default()
    };
    write_envelope(stream, &challenge, MAX_FRAME_BYTES).await?;

    let confirm_env = read_envelope(stream, &mut buf, MAX_FRAME_BYTES).await?;
    let confirm = match confirm_env.payload {
        Some(v1::envelope::Payload::PairConfirm(c)) => c,
        _ => return Err(UnifyError::InvalidArgument("expected PairConfirm".into())),
    };
    let expected_init_proof = compute_pairing_proof(
        &invite.secret,
        &initiator_id,
        &local.peer_id,
        &hello.initiator_nonce,
        &resp_nonce,
        b"initiator",
    )?;
    let proof_ok = verify_pairing_proof(&expected_init_proof, &confirm.initiator_proof);
    let committed = proof_ok && confirm.approved && user_approved;

    let commit = v1::Envelope {
        protocol_major: PROTOCOL_MAJOR,
        protocol_minor: PROTOCOL_MINOR,
        sender_id: local.peer_id.as_bytes().to_vec(),
        recipient_id: initiator_id.as_bytes().to_vec(),
        module_id: "core.pairing".into(),
        message_kind: v1::MessageKind::PairCommit as i32,
        schema_version: 1,
        payload: Some(v1::envelope::Payload::PairCommit(v1::PairCommit {
            invite_id: invite.invite_id.to_vec(),
            committed,
            grant_epoch: 1,
        })),
        ..Default::default()
    };
    write_envelope(stream, &commit, MAX_FRAME_BYTES).await?;

    if !proof_ok {
        return Err(UnifyError::Untrusted("invalid initiator pairing proof".into()));
    }
    if !committed {
        return Err(UnifyError::UserDeclined("pairing not approved by both peers".into()));
    }

    Ok(PairingOutcome {
        remote_peer_id: initiator_id,
        remote_device_name: hello.device_name,
        remote_device_type: hello.device_type,
        grant_epoch: GrantEpoch(1),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn three_peer_offline_pairing_handshake() {
        let pc = LocalIdentity::generate("pc").unwrap();
        let phone = LocalIdentity::generate("phone").unwrap();
        let tablet = LocalIdentity::generate("tablet").unwrap();

        // Phone <-> Tablet pair directly without PC
        let inv = PairingInvite::new(phone.peer_id, "127.0.0.1:4242".into(), 9999999999);
        let (mut a, mut b) = tokio::io::duplex(8192);
        let inv_clone = inv.clone();
        let phone_id = phone.peer_id;
        let tablet_id = tablet.peer_id;

        let t1 = tokio::spawn(async move {
            run_pairing_initiator(&mut a, &phone, &inv_clone, "Phone", "phone", true).await
        });
        let t2 = tokio::spawn(async move {
            run_pairing_responder(&mut b, &tablet, &inv, "Tablet", "tablet", true).await
        });
        let (r1, r2) = (t1.await.unwrap().unwrap(), t2.await.unwrap().unwrap());
        assert_eq!(r1.remote_peer_id, tablet_id);
        assert_eq!(r2.remote_peer_id, phone_id);

        // Wrong invite secret must fail
        let bad_inv = PairingInvite::new(pc.peer_id, "127.0.0.1:4243".into(), 9999999999);
        let mut wrong_inv = bad_inv.clone();
        wrong_inv.secret[0] ^= 0xff;
        let (mut c, mut d) = tokio::io::duplex(8192);
        let pc2 = LocalIdentity::generate("pc2").unwrap();
        let tb2 = LocalIdentity::generate("tb2").unwrap();
        let f1 = tokio::spawn(async move {
            run_pairing_initiator(&mut c, &pc2, &bad_inv, "PC", "desktop", true).await
        });
        let f2 = tokio::spawn(async move {
            run_pairing_responder(&mut d, &tb2, &wrong_inv, "Tablet", "tablet", true).await
        });
        assert!(f1.await.unwrap().is_err());
        assert!(f2.await.unwrap().is_err());
    }
}
