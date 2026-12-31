# Test and Build Evidence

## Verified P0 Desktop Stability Test (Packaged `unify-desktop.exe` outside repo)
- **Command:** Live 30-second WMI parent-child process trace + responsiveness & resource sampling on isolated `%TEMP%\unify-p0-verify-*\unify-desktop.exe`
- **Results:**
  - `msedgewebview2.exe`: expected single child WebView2 host.
  - Forbidden console children (`cmd.exe`, `powershell.exe`, `pwsh.exe`, `where.exe`, `pnputil.exe`, `signtool.exe`): **0**.
  - `Not Responding` count: **0**.
  - Samples: `t=4s` `37.1 MB / 0.31s / 472 handles` → `t=29s` `37.2 MB / 0.33s / 471 handles`.
  - Orphaned children after exit: **0**.
- **Unit tests:** `cargo test --locked --manifest-path apps/windows/src-tauri/Cargo.toml --bin unify-desktop` → **4/4 passed** (`lease_expires_and_revokes_cleanly`, `splits_annexb_idr_and_delta_access_units`, `find_ffmpeg_does_not_panic_or_spawn_console`, `native_inspection_returns_all_four_components`).
- **Frontend build:** `pnpm build` (`tsc --noEmit && vite build`) → **passed** (`dist/assets/index-AfB3eecW.js` `395.96 kB`).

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
