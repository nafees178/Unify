# Unify Protocol Test Vectors (v1.0)

Wire schema source of truth: `protocol/schemas/unify_v1.proto`.

## Enforced Golden Rules
- Length prefix: 4-byte big-endian unsigned integer (`uint32`).
- Frame cap: `MAX_FRAME_BYTES = 1_048_576` (1 MiB), rejected **before** body allocation.
- Major version mismatch (`protocol_major != 1`): rejected with `ErrorCode::VersionMismatch`.
- Unknown optional protobuf fields: ignored cleanly for forward minor compatibility.

## Automated Coverage
- `unify_protocol::tests::frame_roundtrip_and_limits`
- `unify_protocol::tests::version_negotiation_rejects_major_mismatch`
- `unify_transport::pairing::tests::three_peer_offline_pairing_handshake`
- `unify_transport::tests::mutual_tls13_accepts_pinned_and_rejects_unpinned_or_revoked`
