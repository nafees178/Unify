# Unify

Unify is a local-first personal-device ecosystem linking Windows and Android devices as equal peers over a trusted LAN network — no cloud account, no internet requirement, and no root/ADB/unsigned-driver workarounds for consumers.

## Architecture

- **Shared Core (`crates/`)**: 18 Rust crates (edition 2024), Tokio, Rustls (mutual TLS 1.3 with pinned certs & session resumption disabled), Protobuf v1 (`protoc-bin-vendored`), bundled SQLite (`rusqlite`, WAL + foreign keys), UniFFI/JNI (`unify-ffi`).
- **Windows Desktop (`apps/windows/`)**: React/TypeScript/Vite + Tauri 2 config talking to the per-user Rust agent (`unify-win-agent`).
- **Android App (`apps/android/`)**: Native Kotlin + Jetpack Compose (`minSdk = 29`, `targetSdk = 36`) packaging `libunify_ffi.so` for `arm64-v8a` and `x86_64`.
- **Native Windows Media & Drivers (`native/windows/`)**: Optional, independently built and signed C++20 components (`media-broker` skeleton and `IddCx` WHCP/HLK/HVCI signing gate).

See [docs/compatibility/support-matrix.md](docs/compatibility/support-matrix.md) for the honest module-by-module status matrix and [docs/architecture/Unify-Master-Implementation-Plan.md](docs/architecture/Unify-Master-Implementation-Plan.md) for the full design.

## Quick Test & Build Playbook

```powershell
# 1. Run all unit, security, TLS revocation, pairing, sync, R3-R6, and E2E integration tests
cargo test --workspace

# 2. Live TLS 1.3 pairing + multi-chunk SHA-256 file transfer demo (2 terminals)
# Terminal A (Host):
cargo run -p unify-cli -- demo-host 127.0.0.1:42420 AI\received AI\invite.json
# Terminal B (Sender):
cargo run -p unify-cli -- demo-send 127.0.0.1:42420 AI\invite.json --file README.md
cargo run -p unify-cli -- demo-send 127.0.0.1:42420 AI\invite.json --note "Hello from Unify!"
cargo run -p unify-cli -- demo-send 127.0.0.1:42420 AI\invite.json --clip "https://github.com/nafees178/Unify"

# 3. Run the per-user Windows agent JSON IPC server
cargo run -p unify-win-agent -- --serve 127.0.0.1:42425

# 4. Preview & build Windows UI
cd apps\windows
pnpm install
pnpm build
pnpm dev

# 5. Rebuild Android native libraries (arm64-v8a + x86_64) & Debug APK
.\tools\build\build-android-ffi.ps1
cd apps\android
.\gradlew.bat assembleDebug
```

## License

GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`; see [LICENSE](LICENSE) and [NOTICE](NOTICE)). Anyone who modifies, builds upon, or runs a modified version of Unify over a network must share their complete corresponding source code under the same license. Third-party components retain their respective licenses.
