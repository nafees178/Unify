# Test and Build Evidence

## Verified P0 Desktop Stability Test (Packaged `unify-desktop.exe` outside repo — `d5224d5`)
- **Command:** `tools/test/smoke-windows-desktop.ps1` + `tools/test/smoke-windows-stability.ps1 -DurationSeconds 30` on extracted `unify-desktop.exe` (`17,490,432` bytes) from `AI/unify-windows-x64-portable.zip` (SHA-256 `796d50e0b0e549bdeed064afa239cf2d0beafa66686ec6da4138ce9b75e8a028`).
- **Results:**
  - `smoke-windows-desktop.ps1`: **PASS** (no dev server, DB & identity present).
  - Forbidden console children (`cmd.exe`, `powershell.exe`, `pwsh.exe`, `where.exe`, `pnputil.exe`, `signtool.exe`): **0**. `FfmpegProbes`: **0**.
  - `Not Responding` count: **0**.
  - Samples: `t=4s` `37.1 MB / 0.22s / 474 handles` → `t=29s` `37.1 MB / 0.30s / 475 handles`.
  - Orphaned children after exit: **0**.
- **Latest unit & integration tests:**
  - `unify-discovery`: **5/5 passed** (includes `live_adapter_enum_and_mdns_bind_smoke`: verified live on this PC that `vgate0` VPN is excluded, `Wi-Fi 192.168.0.103` is selected, and `SO_REUSEADDR` binds `0.0.0.0:5353`).
  - `unify-desktop`: **8/8 passed** (includes `stylus_pressure_curve_shapes_mid_values` and `automation_persistence_round_trips_and_dry_run_logs`).
  - `unify-core --test p2p_ecosystem`: **2/2 passed** (`three_peer_symmetric_ecosystem_phone_tablet_without_pc`, `persistent_peer_reconnects_after_restart_and_endpoint_change`).
- **Android Emulator Verification (`032d856` — `AI/Unify-Android.apk`):**
  - `smoke-android-app.ps1`: **PASS** (`org.unify.app` foreground & alive, PID 2334, `mCurrentFocus=org.unify.app.MainActivity`, 0 crashes).
  - Rendered & visually inspected `AI/android-screenshots/`: `032d-phone-home-dark.png`, `032d-settings-dark.png`, `032d-appearance-light.png`, `032d-tablet-rail.png` (adaptive `UnifyTabletRail` verified).
  - Visual polish bugs caught and fixed in `32e9ffb`: full-row click target for `UnifySettingsRow` toggles, neutral offline `Gallery backup` icon, Light-theme-aware `UnifyStatusBanner`. (`32e9ffb` APK compiled cleanly; emulator re-boot skipped due to `C:` dropping to `1.68 GB` free below AVD disk gate.)
- **Unit tests:** `cargo test --locked --manifest-path apps/windows/src-tauri/Cargo.toml --bin unify-desktop` → **6/6 passed** (`allowed_scopes_exclude_unrestricted_exec`, `dpapi_round_trips_secret_bytes`, `lease_expires_and_revokes_cleanly`, `splits_annexb_idr_and_delta_access_units`, `find_ffmpeg_does_not_panic_or_spawn_console`, `native_inspection_returns_all_four_components`).
- **Core crate tests:** `cargo test --locked -p unify-transfer -p unify-sync -p unify-input-session -p unify-automation -p unify-plugin-host` → **14/14 passed**.
- **Frontend build:** `pnpm build` (`tsc --noEmit && vite build`) → **passed** (`dist/assets/index-CX3y1EjP.js` `399.41 kB`).

## Verified Virtual Display Driver & Hardware Encoding
- `VirtualDrivers/Virtual-Display-Driver 26.12.3` (`oem210.inf`, MIT, SignPath Foundation UMDF2 IddCx, SHA-256 `9238068c6288e05445381e7bfb111d71e1a554d44f5f9293d5156d181c83c066`, `signtool verify /pa /v MttVDD.cat`: 0 errors/0 warnings, Secure Boot `True`, HVCI `Running: 2`).
- UTF-16LE `GETSETTINGS` → `SETTINGS DEBUG=false LOG=false`.
- `SetDisplayConfig(EXTEND)` → `\\.\DISPLAY27` (`1920x1080 @ (1920,0)`), live NVIDIA RTX 4060 **`h264_nvenc`** capture (15 frames, `91,252` bytes Annex-B H.264, decode verify exit code `0`), cleanly restored via `SetDisplayConfig`.

## Verified Android Redesign & Emulator Runtime (`Medium_Phone_API_37.0` / `emulator-5554`)
- `build-android-ffi.ps1` (`arm64-v8a` & `x86_64` NDK `30.0.16248370`) → **passed**.
- `.\gradlew.bat assembleDebug --no-daemon` → **BUILD SUCCESSFUL**.
- `adb install -r` → **Success**; `am start -W -n org.unify.app/.MainActivity` → **`Status: ok`, `LaunchState: COLD`, `TotalTime: 3809 ms`**.
- Crash buffer (`logcat -b crash`): **empty (0 Unify crashes)**.
- Real rendered screenshots inspected (`AI/android-screenshots/`): `01-home.png`, `02-devices.png`, `03-activity.png`, `04-tools.png`, `04-tools-scrolled.png`, `05-control.png`, `06-settings.png`. Visual review identified bottom gesture-bar inset, blank offline banner title on Remote Control, and slider styling — all fixed and rebuilt.

## Core Automated Tests
- `cargo test --locked -p unify-core --test p2p_ecosystem` → **2/2 passed**.

## Remaining Physical Verification
- Physical 3-device LAN acceptance (PC + phone + tablet) for extended display rendering, touch/stylus in Paint/Krita/OneNote, screen mirroring WebView2 video playback, audible audio/mic, and Continuity Camera remains pending. See [PHYSICAL_DEVICE_TESTING.md](../validation/PHYSICAL_DEVICE_TESTING.md).
