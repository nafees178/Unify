# Test & Build Verification Results

- **`cargo test --workspace`:** **PASSED** (all 18 crates green, including `multi_megabyte_streamed_staging_resume_and_keep_both` 16 MiB, `one_way_sync_copies_changes_and_preserves_target_files`, `plugin_host_enforces_lifecycle_revocation_and_isolation`, `battery_query_returns_valid_percentage_when_present`, `invite_registry_enforces_single_use_expiry_and_revocation`, `persistent_sqlite_survives_reopen`, `executor_dedups_enforces_cooldown_and_halts_for_consent`, and `e2e_flow`)
- **Live loopback E2E CLI transfer (`300 KiB` `sample.bin`):** **PASSED** (SHA-256 matched `7DB0323F884E3DF1B0592768C6A696CA5A43A41E4E8B0FE4D3D0C8A6589353FC`)
- **Standalone Windows Tauri 2 desktop binary (`apps/windows/src-tauri/target/release/unify-desktop.exe`):** **PASSED** (`11,457,536` bytes, `custom-protocol` embedded assets, `tools\test\smoke-windows-desktop.ps1` passed with NO `localhost:1420` server, persistent `unify.db` + `identity.json` created)
- **Windows agent (`unify-win-agent --health`):** **PASSED** (live output: `{"available":true,"battery_percent":100,"charging":true}`, `4/4` tests, 0 warnings)
- **Windows React/Vite UI (`apps/windows`):** **PASSED** (`pnpm build` in `509 ms`, `base: "./"`)
- **Native Windows C++20 libraries (MSVC 19.44, WinSDK 10.0.26100.0, CMake 4.4.5, Release x64):**
  - `unify_win_adapters.lib`: **BUILT**
  - `unify_media_broker.lib`: **BUILT**
  - `unify_virtual_camera.lib`: **BUILT**
- **Android native FFI (`tools/build/build-android-ffi.ps1`):** **PASSED** (`arm64-v8a` & `x86_64` built in release mode via NDK `30.0.16248370`, including SQLite storage JNI)
- **Android Debug APK (`apps/android/app/build/outputs/apk/debug/app-debug.apk`):** **PASSED** (`.\gradlew.bat assembleDebug --no-daemon`, `BUILD SUCCESSFUL in 18s`)
