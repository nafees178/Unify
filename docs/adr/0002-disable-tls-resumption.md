# ADR-0002: Disable TLS 1.3 Session Resumption for Immediate Pin Revocation

- **Status:** Accepted
- **Date:** 2026-12-30
- **Related IDs:** F12, F13, F18, SEC02

## Context

During R1 mutual-TLS 1.3 testing in `unify-transport`, a previously trusted client whose certificate pin was revoked from `PinStore` was still able to reconnect using a cached TLS 1.3 session ticket without re-running `ClientCertVerifier::verify_client_cert`.

## Decision

- Disable TLS 1.3 session tickets and session storage on `ServerConfig` (`NoServerSessionStorage {}`, `send_tls13_tickets = 0`).
- Disable client-side resumption on `ClientConfig` (`Resumption::disabled()`).

## Consequences

- Every reconnect performs a full mutual-TLS 1.3 handshake against the live `PinStore`.
- Slightly higher reconnect CPU cost (sub-millisecond on LAN) in exchange for immediate revocation enforcement.

## Verification

Covered by `unify_transport::tests::mutual_tls13_accepts_pinned_and_rejects_unpinned_or_revoked`.
