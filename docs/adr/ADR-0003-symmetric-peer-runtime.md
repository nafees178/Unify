# ADR-0003: Symmetric Decentralized Peer-to-Peer Runtime

- **Status:** Accepted
- **Date:** 2026-12-30

## Context
Earlier prototypes treated Windows as a central TLS host (`unify-win-agent --host`) and Android strictly as an outgoing JNI client (`nativeSend*`), requiring users to manually start a host and paste JSON pairing invites. That violated the Product Specification requirement that Unify work as a decentralized, local-first peer-to-peer ecosystem supporting direct Android-to-Android communication (phone ↔ tablet, phone ↔ phone, tablet ↔ tablet) without requiring a Windows PC.

## Decision
1. Implement a single shared `PeerRuntime` inside `crates/unify-core/src/peer_runtime.rs` embedded identically in both the Windows Tauri desktop app (`apps/windows/src-tauri`) and Android's connected-device foreground service (`UnifyPeerService` via `crates/unify-ffi`).
2. Every peer runs:
   - Its own persistent `LocalIdentity` and SQLite database (`peers`, `inbox_messages`, `audit_events`).
   - An automatic mutual-TLS 1.3 TCP listener (`0.0.0.0:0` or configured port) controlled by `AvailabilityMode::{Available, Paused, Offline}`.
   - Bidirectional `_unify._tcp.` DNS-SD/mDNS discovery & advertisement carrying only non-sensitive metadata (no keys or secrets).
   - Symmetric pairing producing a real transcript-derived 6-digit Short Authentication String (`unify_identity::derive_sas_code`) that BOTH users explicitly confirm before committing certificate pins.
   - Multi-peer routing keyed by `PeerId` (never by a single global `connectedDevice` or raw IP address).
3. Keep TLS 1.3 session tickets and resumption disabled (`ADR-0002`) so peer revocation immediately invalidates all subsequent handshakes.

## Consequences
- Phone ↔ Tablet pairing, notes, and file transfers continue working even when Windows PC is completely offline.
- Ordinary users no longer start a manual LAN host or copy raw invite JSON.
- Legacy invite JSON and manual IP connect remain available only under collapsible **Advanced Network Diagnostics**.
- Physical multi-device LAN validation (`L6`) remains pending human hardware testing.
