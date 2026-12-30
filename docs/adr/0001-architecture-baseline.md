# ADR-0001: Architecture Baseline, Wire Protocol, and License

- **Status:** Accepted
- **Date:** 2026-12-30
- **Related IDs:** F03, F06, F07, F08

## Context

Unify connects Windows and Android devices as equal local-first peers without a cloud account or server. We need a single trustworthy core for identity, authorization, framing, persistence, and transfers, paired with native platform ergonomics for UI and OS permissions.

## Decision

1. **Shared core in Rust** (`crates/`): edition 2024, Tokio, Rustls, Prost/Protobuf v1 (vendored `protoc` via `protoc-bin-vendored`), bundled SQLite (`rusqlite`) with WAL and foreign keys.
2. **Windows desktop**: Tauri 2 + React/TypeScript UI talking to a per-user Rust agent (`unify-win-agent`) over an ACL'd local named pipe (no TCP web API).
3. **Android**: Native Kotlin + Jetpack Compose (`minSdk = 29`, `targetSdk = 36`) using UniFFI/JNI via `unify-ffi`.
4. **Native Windows media/drivers**: Optional, independently built and signed C++20 components under `native/windows/`.
5. **License**: `AGPL-3.0-or-later` for original code, with third-party notices and dependency review prior to release.

## Consequences

- Shared protocol/auth/transfer invariants are tested once across all peers.
- Android NDK cross-compilation (SP10) and driver signing (SP01/SP08) remain explicit hardware/release gates.
