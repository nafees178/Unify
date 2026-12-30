use bytes::{Buf, BufMut, Bytes, BytesMut};
use prost::Message;
use unify_types::UnifyError;

pub mod v1 {
    include!(concat!(env!("OUT_DIR"), "/unify.v1.rs"));
}

/// Current wire protocol version (§5.1).
pub const PROTOCOL_MAJOR: u32 = 1;
pub const PROTOCOL_MINOR: u32 = 0;

/// Maximum control and bulk frame size (1 MiB, enforced before allocation).
pub const MAX_FRAME_BYTES: usize = 1_048_576;
pub const MAX_CONTROL_QUEUE: u32 = 256;
pub const MAX_PENDING_RPCS: u32 = 64;

/// Negotiate the highest common minor version for a matching major version.
pub fn negotiate_version(
    local_major: u32,
    local_minor: u32,
    remote_major: u32,
    remote_minor: u32,
) -> Result<(u32, u32), UnifyError> {
    if local_major != remote_major {
        return Err(UnifyError::VersionMismatch(format!(
            "incompatible major protocol versions: local={local_major}, remote={remote_major}"
        )));
    }
    Ok((local_major, local_minor.min(remote_minor)))
}

/// Encode a protobuf envelope with a 4-byte big-endian length prefix.
/// Rejects payloads exceeding `max_frame_bytes`.
pub fn encode_frame(envelope: &v1::Envelope, max_frame_bytes: usize) -> Result<Bytes, UnifyError> {
    let encoded_len = envelope.encoded_len();
    if encoded_len > max_frame_bytes {
        return Err(UnifyError::InvalidArgument(format!(
            "frame size {encoded_len} exceeds limit {max_frame_bytes}"
        )));
    }
    let mut buf = BytesMut::with_capacity(4 + encoded_len);
    buf.put_u32(encoded_len as u32);
    envelope
        .encode(&mut buf)
        .map_err(|e| UnifyError::InvalidArgument(format!("protobuf encode failed: {e}")))?;
    Ok(buf.freeze())
}

/// Decode a single length-prefixed frame from a buffer if complete.
/// Rejects oversized frame headers BEFORE allocating.
pub fn try_decode_frame(
    buf: &mut BytesMut,
    max_frame_bytes: usize,
) -> Result<Option<v1::Envelope>, UnifyError> {
    if buf.len() < 4 {
        return Ok(None);
    }
    let declared_len = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
    if declared_len == 0 || declared_len > max_frame_bytes {
        return Err(UnifyError::InvalidArgument(format!(
            "invalid frame length {declared_len} (max {max_frame_bytes})"
        )));
    }
    if buf.len() < 4 + declared_len {
        return Ok(None);
    }
    buf.advance(4);
    let payload = buf.split_to(declared_len);
    let env = v1::Envelope::decode(payload)
        .map_err(|e| UnifyError::InvalidArgument(format!("protobuf decode failed: {e}")))?;
    if env.protocol_major != PROTOCOL_MAJOR {
        return Err(UnifyError::VersionMismatch(format!(
            "unsupported protocol major {}",
            env.protocol_major
        )));
    }
    Ok(Some(env))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_roundtrip_and_limits() {
        let env = v1::Envelope {
            protocol_major: PROTOCOL_MAJOR,
            protocol_minor: PROTOCOL_MINOR,
            message_id: vec![1u8; 16],
            sender_id: vec![2u8; 32],
            recipient_id: vec![3u8; 32],
            module_id: "core".to_string(),
            message_kind: v1::MessageKind::Ping as i32,
            schema_version: 1,
            payload: Some(v1::envelope::Payload::Ping(v1::Ping { nonce: 42 })),
            ..Default::default()
        };

        let frame = encode_frame(&env, MAX_FRAME_BYTES).unwrap();
        let mut buf = BytesMut::from(&frame[..]);
        let decoded = try_decode_frame(&mut buf, MAX_FRAME_BYTES)
            .unwrap()
            .expect("frame should be complete");
        assert_eq!(decoded.message_kind, v1::MessageKind::Ping as i32);
        assert!(matches!(
            decoded.payload,
            Some(v1::envelope::Payload::Ping(v1::Ping { nonce: 42 }))
        ));

        // Oversized header must be rejected before reading body.
        let mut bad = BytesMut::new();
        bad.put_u32((MAX_FRAME_BYTES as u32) + 1);
        assert!(try_decode_frame(&mut bad, MAX_FRAME_BYTES).is_err());
    }

    #[test]
    fn version_negotiation_rejects_major_mismatch() {
        assert_eq!(negotiate_version(1, 2, 1, 0).unwrap(), (1, 0));
        assert!(negotiate_version(1, 0, 2, 0).is_err());
    }
}
