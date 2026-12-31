# Architecture Decisions Index

- **ADR-0001** (`docs/adr/0001-architecture-baseline.md`): Rust shared core (edition 2024), Protobuf v1 (`protoc-bin-vendored`), SQLite (`rusqlite` bundled), Tauri 2 + React/TS desktop, Kotlin/Compose Android, `AGPL-3.0-or-later`.
- **ADR-0002** (`docs/adr/0002-disable-tls-resumption.md`): Disable TLS 1.3 session tickets and resumption so revoked peer pins are always re-verified on reconnect.
- **ADR-0003** (`docs/adr/ADR-0003-symmetric-peer-runtime.md`): Symmetric authenticated peer runtime, including independent Android-to-Android operation.
- **ADR-0004** (`docs/adr/ADR-0004-consent-scoped-lan-media.md`): Consent-scoped authenticated LAN H.264 and PCM media transport; platform capture/rendering with bounded queues, independent of unfinished libwebrtc/driver integrations.
- **ADR-0005** (`docs/adr/ADR-0005-reuse-first-drivers-and-media.md`): Reuse-first strategy for virtual drivers (`VirtualDrivers/Virtual-Display-Driver` **26.12.3** MIT, SignPath-signed UMDF2 IddCx, installed & verified via UTF-16LE `\\.\pipe\MTTVirtualDisplayPipe` + Win32 `SetDisplayConfig`), `SecondScrn` architecture reference (MIT), and `algesten/str0m` (MIT) evaluation.
