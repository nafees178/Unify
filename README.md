# Unify

Unify is a local-first personal-device ecosystem linking Windows and Android devices as equal peers over a trusted LAN network — no cloud account, no internet requirement, and no root/ADB/unsigned-driver workarounds for consumers.

## Architecture

- **Shared Core (`crates/`)**: Rust (edition 2024), Tokio, Rustls (TLS 1.3), Protobuf, SQLite, UniFFI.
- **Windows Desktop (`apps/windows/`)**: Tauri 2 + React/TypeScript UI with a per-user Rust agent (`unify-win-agent`).
- **Android App (`apps/android/`)**: Native Kotlin + Jetpack Compose UI, foreground services, SAF/MediaStore/NLS adapters, and UniFFI/JNI core bridge.
- **Native Windows Media & Drivers (`native/windows/`)**: Optional, independently built and signed C++20 components (Media Foundation virtual camera, WebRTC media broker, IddCx indirect display driver, virtual audio/HID).

## Repository Layout

See `docs/architecture/Unify-Master-Implementation-Plan.md` §7 for the full layout, module catalog (M01–M24), protocol contracts, persistence schema, security model, and R0–R6 roadmap.

## Status

Early R0 foundation — repository scaffold initialized. No modules are released yet.

## License

GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`; see [LICENSE](LICENSE) and [NOTICE](NOTICE)). Anyone who modifies, builds upon, or runs a modified version of Unify over a network must share their complete corresponding source code under the same license. Third-party components retain their respective licenses.
