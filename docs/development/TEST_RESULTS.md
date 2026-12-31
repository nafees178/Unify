# Test and Build Evidence

## Verified P0 Extended Display Repair & `str0m` WebRTC Evaluation (`e7386e8` / `96e366c` — Latest)
- **Distribution:** `tools/build/build-distribution.ps1 -AndroidSdk D:\AndroidStudio -JavaHome C:\Users\Nafees\.jdks\jbr-17.0.14` → **PASS** (`e7386e84988ea3d42ff044ebc8d9c049dcebeff6`, 2m07s).
  - `AI/unify-windows-x64-portable.zip`: SHA-256 `1e55cf71ed477eb3919757672dcc08208d2027bd1042032f93061379b195cf3f` (`unify-desktop.exe`: `17,705,472` bytes).
  - `AI/Unify-Android.apk`: SHA-256 `7dfed1689e22c358503d0a4413af49edc2b69a751241e4203308afe2b37a9b6b` (freshly rebuilt `arm64-v8a` & `x86_64` `libunify_ffi.so` with `nativeMediaSessionState`/`nativeMediaSessionError`).
- **Automated Tests (`96e366c`):**
  - `cargo test -p unify-core --lib`: **3/3 passed** (includes **`valid_request_tolerates_normal_clock_skew_and_blocks_replays`**: `+2 min` and `-2 min` sender clock skew pass; `+10 min` and `-10 min` rejected).
  - `cargo test -p unify-core --test p2p_ecosystem`: **6/6 passed** (includes **`extended_display_viewer_ready_ack_error_propagation_and_pre_first_frame_failure`**: non-owner spoof rejected with `NotFound`, owning phone signals `display_ready:<id>` without `"input"` grant, pre-first-frame error visible, invalid profile returns `InvalidArgument` NOT `TransientIo`).
  - `cargo test --manifest-path apps/windows/src-tauri/Cargo.toml --bin unify-desktop`: **9/9 passed** (includes **`bitstream::tests::strips_aud_and_attaches_missing_sps_pps`** adapted from `SecondScrn` MIT).
- **Comparative `str0m` WebRTC Benchmark (`niposch/SecondScrn` MIT rev `b696529`, live on this Windows 11 PC):**
  - `secondscrn-transport --test loopback`: **3/3 passed** (`19.91s`).
  - `secondscrn-transport --test impairment`: **6/6 passed** (`20.33s`) — baseline: **`299` frames, `0` sender queue drops, `17.77 ms` RTT, `0.0%` loss**; random loss repaired by NACK/RTX (`0` drops); burst loss: **`267` frames, `19` NACKs, `3` PLIs, `7` keyframes, `2.17%` loss, `0` drops**; outage detected (`15.60s`) & resumed.
- **Extracted Windows Verification (`e7386e8` outside repo):**
  - `smoke-windows-desktop.ps1`: **PASS** (PID `29712`, no dev server, DB `393,216` B, identity `2,020` B).
  - `smoke-windows-stability.ps1 -DurationSeconds 15`: `40.6–41.6 MB` RAM, `0.27–0.56s` CPU, `531–539` handles, `NotResponding=0`, `ForbiddenChildren=0`, `FfmpegProbes=1` (single cached cold-launch probe), `TOAST_AUMID_SHORTCUT_EXISTS=True`; isolated orphan re-check confirmed `msedgewebview2.exe` is the sole child and exits completely within 2s (`ORPHANS AFTER EXIT (2s)` empty; zero `unify-desktop.exe` / `ffmpeg.exe` orphans).
- **Android Emulator Verification (`Medium_Phone_API_37.0` / `emulator-5554` on `e7386e8`):**
  - Clean `install -r` + `force-stop` + `am start -W`: **PASS** (`LaunchState: COLD`, `TotalTime: 7332 ms`, `UNIFY_PID=6037` alive after `6s`, `logcat -b crash -d` empty / **0 crashes**).

## Verified Matching Distribution, OSS Integrations & Multi-Case Benchmarks (`c30cfbc`)
- **Distribution:** `tools/build/build-distribution.ps1 -AndroidSdk D:\AndroidStudio -JavaHome C:\Users\Nafees\.jdks\jbr-17.0.14` → **PASS** (`c30cfbc1bf4fdc12e5f9065f8fa617a9440be335`, 2m47s).
  - `AI/unify-windows-x64-portable.zip`: SHA-256 `548d0d357873fd042cc3963f5ceaf4f56c9590c158b27a4ae8cb2210a71e56dd` (`unify-desktop.exe`: `17,624,576` bytes).
  - `AI/Unify-Android.apk`: SHA-256 `cf2d90b0b957085c1be7be7d6b45e9e89fa6b6b4d2025a636631fba32aae9b68` (includes freshly rebuilt `arm64-v8a` & `x86_64` `libunify_ffi.so` with `notify` 9.0.1 / `notify-debouncer-mini` 0.8.0!).
- **Directly Integrated Upstream Crate Tests:**
  - `cargo test -p unify-plugin-host` (**`wasmi` 2.0.6**, MIT/Apache-2.0): **5/5 passed** (`0.02s`) — verified real WASM binary execution (`add(19, 23) = 42`), deterministic fuel metering, infinite-loop `OutOfFuel` trap (`UnifyError::Quota`), and oversized linear-memory rejection (`2 MiB > 1 MiB cap`).
  - `cargo test -p unify-sync` (**`notify-debouncer-mini` 0.8.0** + `notify` 9.0.1, MIT/Apache-2.0 & CC0-1.0): **4/4 passed** (`0.23s`) — verified real OS `ReadDirectoryChangesW` debounced event detection on `doc.txt`.
- **Multi-Case Release File Transfer Benchmarks (`cargo test --release -p unify-core --test p2p_ecosystem` — 5/5 passed, loopback mutual TLS 1.3 + SHA-256 + `sync_data()`):**
  - `BENCH_SMALL_4K`: **`42.49 ms`**
  - `BENCH_MED_1M`: **`13.13 MiB/s` (`76.16 ms`)**
  - `PIPELINED_16MIB_TRANSFER`: **`48.79 MiB/s` (`327.92 ms`)** under parallel test load (`110.44 MiB/s` solo)
  - `BENCH_BATCH_20x64K`: **`1.44 MiB/s` (`867.67 ms`, 20 files = `43.4 ms`/file)** — **confirmed bottleneck:** each file currently opens a fresh TCP + mutual-TLS 1.3 handshake; pooling multi-file batches over one TLS stream is the next LocalSend-matching optimization.
- **Extracted Windows Verification (`c30cfbc` outside repo):**
  - `smoke-windows-desktop.ps1`: **PASS** (PID `21472`, no dev server, DB `393,216` B, identity `2,020` B).
  - `smoke-windows-stability.ps1 -DurationSeconds 20`: **PASS** — `38.5–38.9 MB` RAM, `0.19–0.20s` CPU, `511–514` handles, `NotResponding=0`, `ForbiddenChildren=0`, `FfmpegProbes=0`, `Orphans=0`, `TOAST_AUMID_SHORTCUT_EXISTS=True`.
- **Android Emulator Verification (`Medium_Phone_API_37.0` / `emulator-5554` on `c30cfbc`):**
  - `smoke-android-app.ps1 -ApkPath AI\Unify-Android.apk -Serial emulator-5554`: **PASS** (`LaunchState: COLD`, `TotalTime: 2824 ms`, `org.unify.app` foreground & alive PID `5728` after `6s`, `logcat -b crash -d` empty / **0 crashes**).
- **Frontend & Android Builds (`c30cfbc`):** Windows `tsc --noEmit && vite build` **PASS** (`418.14 kB`), Android `:app:compileDebugKotlin` & `assembleDebug` **BUILD SUCCESSFUL**.

## Verified Matching Distribution & Regression Gate (`72e27e8`)
- **Distribution:** `tools/build/build-distribution.ps1 -AndroidSdk D:\AndroidStudio -JavaHome C:\Users\Nafees\.jdks\jbr-17.0.14` → **PASS** (`72e27e86a694215ee73f9e263fec16676db7198b`, 55s).
  - `AI/unify-windows-x64-portable.zip`: SHA-256 `18b2744c15942bcc6a2ad6c77b18f963bbbe4eee26e788eb62c37a5cff64a5e6` (`unify-desktop.exe`: `17,573,376` bytes; fixes duplicate header control bar & aligns default preset to `balanced` in `ScreenMirrorPanel.tsx`).
  - `AI/Unify-Android.apk`: SHA-256 `e90c5ae92af2fcda70ca8a11936cf1ab226a3c276bec41452204fd425ba97120` (byte-for-byte identical to the APK verified on `emulator-5554`: `COLD 2678 ms`, PID `5191`, **0 crashes**).
- **Extracted Windows Verification (`72e27e8` outside repo):**
  - `smoke-windows-desktop.ps1`: **PASS** (PID `33180`, no dev server, DB `393,216` B, identity `2,020` B).
  - `smoke-windows-stability.ps1 -DurationSeconds 15`: **PASS** — `t=4s` `38.6 MB / 0.20s / 513 handles` → `t=14s` `39.0 MB / 0.27s / 515 handles`, `NotResponding=0`, `ForbiddenChildren=0`, `FfmpegProbes=0`, `Orphans=0`, `TOAST_AUMID_SHORTCUT_EXISTS=True`.
- **Frontend Build (`72e27e8`):** `tsc --noEmit && vite build` → **PASS** (`417.13 kB`).

## Verified Matching Distribution, Benchmarks & Regression Gate (`eb4937b`)
- **Distribution:** `tools/build/build-distribution.ps1` → **PASS** (`eb4937b9171b503c59407638daa9c49922918e2f`).
  - `AI/unify-windows-x64-portable.zip`: `10,764,290` bytes, SHA-256 `fbacc49665372f57df322fa8e6a2d1e19dd537f9ac7f733eb6f07b9cbc6dec26` (`unify-desktop.exe`: `17,573,376` bytes).
  - `AI/Unify-Android.apk`: `61,123,424` bytes, SHA-256 `e90c5ae92af2fcda70ca8a11936cf1ab226a3c276bec41452204fd425ba97120`.
- **File Transfer Throughput Benchmark (`pipelined_16mib_file_transfer_throughput_and_integrity` — loopback mutual TLS 1.3 + per-chunk SHA-256 + full-file SHA-256 + `sync_data()` + atomic rename):**
  - Debug build (512 KiB window=8, pre-`staging.rs` handle fix): `11.26 MiB/s` (`1.421s`).
  - Release build (512 KiB window=8, pre-`staging.rs` handle fix): `97.51 MiB/s` (`164.09 ms`).
  - Release build (512 KiB window=8 + persistent open `File` handle + single `sync_data()`): **`110.44 MiB/s`** (`144.87 ms`, ~926 Mbps).
- **Packaged Windows Stability (`smoke-windows-desktop.ps1` + `smoke-windows-stability.ps1` outside repo on `eb4937b`):**
  - **PASS** — `38.5–39.0 MB` RAM, `0.11–0.19s` CPU, `509–513` handles, `NotResponding=0`, `ForbiddenChildren=0`, `FfmpegProbes=0`, `Orphans=0`.
  - Confirmed Start Menu AUMID shortcut (`%APPDATA%\Microsoft\Windows\Start Menu\Programs\Unify.lnk`) exists (`True`) for WinRT native toast banners & Notification Center.
- **Live PC Virtual Display Driver Health Check:**
  - `ROOT\DISPLAY\0001` (`Virtual Display Driver`, `MttVDD 26.12.3.103`): **`Status: OK`** (recovered from earlier Code 43 / Event `10112`).
  - `\\.\pipe\MTTVirtualDisplayPipe`: **`True`**.
- **Android Emulator Verification (`Medium_Phone_API_37.0` / `emulator-5554` on `eb4937b`):**
  - `smoke-android-app.ps1 -ApkPath AI\Unify-Android.apk -Serial emulator-5554`: **PASS** (`LaunchState: COLD`, `TotalTime: 2678 ms`, `org.unify.app` foreground & alive PID `5191` after `6s`).
  - `logcat -b crash -d`: **empty (0 crashes)**.
- **Automated Tests (`eb4937b`):** `unify-core` + `unify-discovery` **11/11 passed**, `unify-desktop` **8/8 passed** (includes `win_toast.rs`), Windows `tsc --noEmit && vite build` **PASS** (`418.02 kB`), Android `:app:compileDebugKotlin` & `assembleDebug` **BUILD SUCCESSFUL**.

## Verified Matching Distribution & Regression Gate (`9e8cc0b`)
- **Distribution:** `tools/build/build-distribution.ps1 -AndroidSdk D:\AndroidStudio -JavaHome C:\Users\Nafees\.jdks\jbr-17.0.14` → **PASS** (`9e8cc0b161266aa6e6fc7d061f501a268ec564cb`).
  - `AI/unify-windows-x64-portable.zip`: SHA-256 `2d9a89b8fdb7f0c75c5e74ad79eb753ff6f328057021ce190bba4ad7ef52a22f` (`unify-desktop.exe`: `17,626,112` bytes).
  - `AI/Unify-Android.apk`: SHA-256 `26cccd0b43b2bcd64dfe7bf68c60148e4c9ba0040621b546f77618cced241649` (includes freshly rebuilt `arm64-v8a` & `x86_64` `libunify_ffi.so` with pooled TLS 1.3 input streams).
- **Root Cause Proven Live on This PC:** `ROOT\DISPLAY\0001` (`MttVDD 26.12.3.103`) had **`DEVPKEY_Device_ProblemCode = 43`**, Event ID **`10112`** (*offline due to UMDF2 user-mode driver crash after reaching restart limit*). Fixed by removing `RELOAD_DRIVER` mid-session trigger and adding `pnputil /restart-device "ROOT\DISPLAY\0001"` UAC recovery in `System Components`.
- **Packaged Windows Stability (`smoke-windows-desktop.ps1` + 30s `smoke-windows-stability.ps1` outside repo on `9e8cc0b`):**
  - **PASS** — `35.6–36.0 MB` RAM, `0.17–0.25s` CPU, `452–455` handles, `NotResponding=0`, `ForbiddenChildren=0`, `FfmpegProbes=0`, `Orphans=0`.
- **Automated Tests (`9e8cc0b`):** `unify-core` + `unify-discovery` **11/11 passed**, `unify-desktop` **8/8 passed**, Windows `tsc --noEmit && vite build` **PASS** (`417.55 kB`), Android `:app:compileDebugKotlin` & `assembleDebug` **BUILD SUCCESSFUL**. Emulator launch of `9e8cc0b` APK not re-run in this pass (recorded honestly as `not_run` in `BUILD_INFO.json`).

## Verified Matching Distribution & Regression Gate (`d4dffa1`)
- **Distribution:** `tools/build/build-distribution.ps1 -AndroidSdk D:\AndroidStudio -JavaHome C:\Users\Nafees\.jdks\jbr-17.0.14` → **PASS** (`d4dffa11de301f7b85107f3c5af4707430f10a4a`).
  - `AI/unify-windows-x64-portable.zip`: SHA-256 `d81756d4edfb8a5391ddbc67d67ef21e7d482da8c8e66f0c9e39430c18492c36` (`unify-desktop.exe`: `17,562,112` bytes).
  - `AI/Unify-Android.apk`: SHA-256 `6cd7a31ac5b2e82c554f3eb3191721b0958a59c525a7e5c2a3dde6c28dc1a1c0`.
- **Packaged Windows Stability (`smoke-windows-desktop.ps1` + 30s `smoke-windows-stability.ps1` outside repo on `d4dffa1`):**
  - **PASS** — `NotResponding=0`, `ForbiddenChildren=0`, `FfmpegProbes=0`, `Orphans=0`.
  - Opened real user persistent DB (`389,120` bytes) cleanly. Samples: `t=4s` `35.8 MB / 0.23s / 458 handles` → `t=29s` `36.2 MB / 0.36s / 459 handles`.
- **Android Emulator Verification (`Medium_Phone_API_37.0` booted from `D:\AndroidAvd`):**
  - `smoke-android-app.ps1` (`d4dffa1`): **PASS** (`org.unify.app` foreground & alive, PID `4723`, `logcat -b crash` clean).
  - Visually inspected real rendered screenshots: `AI/android-screenshots/d4d-notifications-settings.png` (Notification Access, Forward all apps, Include previews, Interactive Control Accessibility) and `AI/android-screenshots/d4d-gamepad.png` (LT/LB/RB/RT, D-pad, Y/X/B/A, dual analog sticks L/R, Select/Home/Start).
- **Automated Tests (`d4dffa1`):** `unify-desktop` **8/8 passed** (`0.35s`), Windows `tsc --noEmit && vite build` **PASS** (`415.04 kB`), Android `:app:compileDebugKotlin` & `assembleDebug` **BUILD SUCCESSFUL**.

## Verified Matching Distribution & Regression Gate (`25bd47e` / `8cf5875` / `3e901c5` / `f216fde`)
- **Distribution:** `tools/build/build-distribution.ps1 -AndroidSdk D:\AndroidStudio -JavaHome C:\Users\Nafees\.jdks\jbr-17.0.14` → **PASS** (`25bd47e28c6dfdbb84f20da91dab828a73cb9f7d`).
  - `AI/unify-windows-x64-portable.zip`: SHA-256 `d7b21b45ee95f10b9874ac94a05c3caae0dc9193b75cf0306bf9146be81b80f6` (`unify-desktop.exe`: `17,519,104` bytes).
  - `AI/Unify-Android.apk`: SHA-256 `c8d8599e27c75aa553c6662d1e3519362bf2e35d8e3f8d1d7573c92dbdb64478` (adds native `ACTION_SEND` / `ACTION_SEND_MULTIPLE` file share target).
- **Packaged Windows Stability (`smoke-windows-desktop.ps1` + 30s `smoke-windows-stability.ps1` outside repo on `25bd47e`):**
  - **PASS** — `NotResponding=0`, `ForbiddenChildren=0`, `FfmpegProbes=0`, `Orphans=0`.
  - Samples: `t=4s` `35.3 MB / 0.14s / 457 handles` → `t=29s` `35.5 MB / 0.25s / 458 handles`.
- **Android Emulator Verification (`Medium_Phone_API_37.0` booted from `D:\AndroidAvd`):**
  - `smoke-android-app.ps1` (`25bd47e`): **PASS** (`org.unify.app` foreground & alive, PID `4487`, `logcat -b crash` clean; `ACTION_SEND` for `image/jpeg` resolved to `org.unify.app.MainActivity`).
  - Earlier screenshot inspection (`f216fde`): `AI/android-screenshots/f216-home.png` (*Finish permission setup* banner) and `f216-permissions-wizard.png` (OS permissions checklist, *Grant missing permissions*, *Open Android Settings*, *Diagnostics*).
- **Automated Test Suites (`3e901c5`):**
  - `cargo test --locked -p unify-core --test p2p_ecosystem extended_display_offer_registers_android_viewer_and_all_12_grants_work`: **PASS** (0.10s — real mutual-TLS `windows` → `tablet` `offer_extended_display`, all 12 `NATIVE_FEATURES` grant/revoke, `classify_error(PermissionRequired)` assertion).
  - `cargo test --locked -p unify-core -p unify-discovery`: **10/10 passed** (`unify-core` 2 unit + `e2e_flow` 1 + `p2p_ecosystem` 2 + `unify-discovery` 5).
  - `cargo test --locked --manifest-path apps/windows/src-tauri/Cargo.toml --bin unify-desktop`: **8/8 passed**.
  - `pnpm --dir apps/windows build` (`tsc --noEmit && vite build`): **PASS** (`dist/assets/index-49S60Fmf.js`, `411.12 kB`).
  - Android `:app:compileDebugKotlin` & `assembleDebug`: **BUILD SUCCESSFUL**.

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
