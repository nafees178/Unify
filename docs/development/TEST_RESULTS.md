# Test and Build Evidence

## Verified in This Execution Pass

- **Virtual Display Driver `26.12.3` (x64, MIT, SignPath-signed UMDF2 IddCx)**:
  - SHA-256 verified against GitHub digest: `9238068c6288e05445381e7bfb111d71e1a554d44f5f9293d5156d181c83c066`.
  - `signtool verify /pa /v MttVDD.cat`: `Successfully verified`, 0 warnings, 0 errors.
  - Installed on Windows 11 Build `26300` (Secure Boot `True`, HVCI `Running: 2`, VBS `2`) as `oem210.inf`, `RebootRequired=False`.
  - Pipe protocol verified: UTF-16LE `GETSETTINGS` returned `SETTINGS DEBUG=false LOG=false`.
  - `SetDisplayConfig(SDC_APPLY | SDC_TOPOLOGY_EXTEND)` returned `0` and exposed independent monitor `\\.\DISPLAY27` (`1920x1080 @ (1920,0)`).
  - Live `ffmpeg` capture (`gdigrab` → **`h264_nvenc`** RTX 4060 hardware encoder → 15 frames → `91,252` bytes Annex-B H.264 → decode verify exit code `0`).
  - `SetDisplayConfig(SDC_APPLY | SDC_TOPOLOGY_INTERNAL)` returned `0` and restored single internal monitor `\\.\DISPLAY1`.
- **Other Downloaded Upstream Driver Verification (`AI/driver-staging/`, NOT installed)**:
  - `VirtualDrivers/Virtual-Audio-Driver 25.7.14`: SHA-256 `dd10560994de65a7e587fb8b93c0d7e9838292d9c3566a0976c2786d727292bd` (matches GitHub), `virtualaudiodriver.cat` & `VirtualAudioDriver.sys` `Valid` (SignPath Foundation, non-WHQL kernel `.sys`).
  - `nefarius/ViGEmBus v1.22.0`: SHA-256 `89220a7865076b342892f98865f3499fb7c4cfd673159e89d352c360fd014c6a`, `Valid` (DigiCert EV cert, archived EOL).
- **Automated Tests & Builds**:
  - `cargo test --locked -p unify-core --test p2p_ecosystem`: **2/2 passed** (`three_peer_symmetric_ecosystem_phone_tablet_without_pc`, `persistent_peer_reconnects_after_restart_and_endpoint_change`).
  - `cargo check --locked -p unify-ffi`: **passed**.
  - `pnpm build` (`tsc --noEmit && vite build`): **passed** (`dist/assets/index-Dn2D44X2.js` `395.14 kB`).
  - `binaryIpc.ts` smoke check (Node `--experimental-strip-types`): **passed**.
  - `cargo test --locked --manifest-path apps/windows/src-tauri/Cargo.toml --bin unify-desktop`: **2/2 passed** (`remote_input::tests::lease_expires_and_revokes_cleanly`, `display_capture::tests::splits_annexb_idr_and_delta_access_units`).
  - `tools/build/build-android-ffi.ps1` (`arm64-v8a` + `x86_64` NDK `30.0.16248370`): **passed**.
  - Android `.\gradlew.bat assembleDebug --no-daemon`: **BUILD SUCCESSFUL in 29s**.
- **Distribution Build & Launch Smoke**: Recorded in `AI/BUILD_INFO.json` and `AI/SHA256SUMS.txt` after the matching distribution rebuild.

## Physical Verification Pending

Real three-device LAN testing (PC + phone + tablet) for extended display `MediaCodec` rendering, touch/stylus drawing in Windows Ink apps, screen mirroring WebView2 rendering, audible audio/mic playback, gallery backup, and remaining modules remains pending. Follow [PHYSICAL_DEVICE_TESTING.md](../validation/PHYSICAL_DEVICE_TESTING.md).
