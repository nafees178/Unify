# Unify — Current State

- **Updated:** 2026-12-30
- **Distribution:** GitHub Releases only (`https://github.com/nafees178/Unify`, `AGPL-3.0-or-later`)
- **Latest Architecture Decision:** `ADR-0003` — Symmetric Decentralized Peer-to-Peer Runtime (`PeerRuntime`)

## Working & Verified Now
- **Shared `PeerRuntime` (`crates/unify-core/src/peer_runtime.rs`):** Symmetric mutual-TLS 1.3 listener, `AvailabilityMode::{Available, Paused, Offline}`, transcript-derived 6-digit SAS pairing confirmation on both sides, persistent SQLite trust & certificate pinning, immediate revocation, and direct `NoteSend`, `ClipboardOffer`, chunked `TransferOffer/TransferChunkData/TransferCommit`, `HandoffOffer`, `RingRequest`, and `NotificationEvent`.
- **Native RFC 6762/6763 mDNS/DNS-SD (`crates/unify-discovery/src/mdns.rs`):** Pure-Rust announcer & browser for `_unify._tcp.local.` (no Bonjour install required on Windows), broadcasting only non-sensitive metadata and `TTL=0` goodbye packets on stop.
- **QR Bootstrap Payload (`crates/unify-discovery/src/lib.rs`):** Versioned, expiring `QrBootstrapPayload` with zero private keys or long-lived secrets; rejects wildcard `0.0.0.0` endpoints.
- **3-Peer Symmetric Ecosystem Test (`crates/unify-core/tests/p2p_ecosystem.rs`):** Verified PC, Phone, and Tablet paired simultaneously; direct Phone↔Tablet pairing, note, and file transfer succeeded with PC stopped; revoked peer rejected immediately; rejected pairing persisted zero trust.
- **Android App (`apps/android/app/build/outputs/apk/debug/app-debug.apk`):**
  - Packages `arm64-v8a` & `x86_64` `libunify_ffi.so` with full symmetric `PeerRuntime` JNI APIs.
  - `UnifyPeerService` (`connectedDevice` foreground service) owns `PeerRuntime` + bidirectional `NsdManager` advertisement & discovery.
  - `Home`, `Files`, `Clip`, and `Inbox` tabs operate directly against paired phones, tablets, or PCs with zero JSON invite required in normal UX.
- **Windows Standalone App (`apps/windows/src-tauri/target/release/unify-desktop.exe`):**
  - Embeds and auto-starts `PeerRuntime` + RFC 6762 mDNS on launch (no manual "Start LAN Host" needed).
  - Smoke-tested with zero `localhost:1420` dev server (`13,535,744` bytes).
  - Portable ZIP: `AI/unify-windows-x64-portable.zip` (`7,195,763` bytes, SHA-256 `C4BAE46A36CE4071A7D3F75167C0F8975407571DE356B3676583261DD3004267`).
  - Removed `R1`–`R6` milestone badges; added `Available / Paused / Offline` toggle, Nearby Devices one-click **Pair**, global 6-digit SAS pairing confirmation banner, direct trusted-device actions, and collapsible **Advanced Network Diagnostics**.

## Outstanding / Next Priorities
1. QR code visual rendering (Windows/Android) and Android CameraX QR scanner wired to `decode_qr_bootstrap` → `request_pairing`.
2. Physical multi-device LAN validation (`L6`) across real Windows PC, Android phone, and Android tablet (all 17 acceptance scenarios).
3. Remaining external/hardware dependencies (WDK/WHCP driver signing for `M02`/`M11`, `libwebrtc` native binaries for `M08`/`M10`/`M11`/`M12`, release signing keys).
