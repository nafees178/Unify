# Unify R0–R3 Implementation Status

This document records the honest current state of each stage against `docs/architecture/Unify-Master-Implementation-Plan.md`.

| Stage | Status | Notes |
|---|---|---|
| R0 Foundation | Implemented | 18-crate Rust workspace, Protobuf v1 schema (`protoc-bin-vendored`), SQLite v1 migrations, AGPL-3.0-or-later, CI workflow, ADR-0001. |
| R1 Trust & Transport | Implemented | Mutual TLS 1.3 `PinStore` (session resumption disabled per ADR-0002), pairing handshake (`PairHello → PairCommit`), four-gate `unify-authz`, 3-peer test. |
| R2 Core Ecosystem | Implemented | `M01` staged chunked transfer with SHA-256 verification, `M03` manual clipboard guard, `M16` device health, `M20` inbox dedup/expiry, live `unify-cli` host/send, Android `arm64-v8a` JNI library (`libunify_ffi.so`), interactive Windows/Android UI shells. |
| R3 Core Services | Implemented (core logic) | `M07` one-way gallery backup planner, `M09` non-destructive one-way sync diff & causal revision vectors, `M13` URL handoff validator, `M14` typed controller commands, `M15` media action gating, `M17` ring rate limiter, `M19` scan bundle validator, `unify-win-agent` allowlisted IPC dispatcher. |
| R4–R6 Drivers & Native Media | Planned / Gated | Requires signed `IddCx` (SP01), `SysVAD`/`VHF` (SP08), `MFCreateVirtualCamera` (SP07), and native WebRTC media broker (SP11). No unsupported feature is advertised as available. |
