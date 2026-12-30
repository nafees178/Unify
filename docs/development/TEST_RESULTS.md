# Test & Build Verification Results

- **`cargo test --workspace`:** **PASSED** (all 18 crates + `invite_registry_enforces_single_use_expiry_and_revocation` + `persistent_sqlite_survives_reopen` + `identity_persists_and_single_use_invite_rejects_replay_and_expiry` + `executor_dedups_enforces_cooldown_and_halts_for_consent` + `edge_handoff_detects_right_adjacent_tablet` + `codec_negotiation_prefers_h264_then_vp8` + `e2e_flow` green)
- **Live loopback E2E CLI transfer (`300 KiB` `sample.bin`):** **PASSED** (SHA-256 matched `7DB0323F884E3DF1B0592768C6A696CA5A43A41E4E8B0FE4D3D0C8A6589353FC`)
- **Windows Tauri 2 desktop binary (`apps/windows/src-tauri/target/debug/unify-desktop.exe`):** **PASSED** (`cargo build` with `tray-icon v0.27.0`, persistent SQLite/identity, pairing/peer/revoke commands)
- **Windows React/Vite UI (`apps/windows`):** **PASSED** (`pnpm build` in `548 ms`)
- **Native Windows C++20 libraries (MSVC 19.44, WinSDK 10.0.26100.0, CMake 4.4.5, Release x64):**
  - `unify_win_adapters.lib`: **BUILT**
  - `unify_media_broker.lib`: **BUILT**
  - `unify_virtual_camera.lib`: **BUILT**
- **Android native FFI (`tools/build/build-android-ffi.ps1`):** **PASSED** (`arm64-v8a` & `x86_64` built in release mode via NDK `30.0.16248370`, including SQLite storage JNI)
- **Android Debug APK (`apps/android/app/build/outputs/apk/debug/app-debug.apk`):** **PASSED** (`.\gradlew.bat assembleDebug --no-daemon`, `BUILD SUCCESSFUL in 18s`)
