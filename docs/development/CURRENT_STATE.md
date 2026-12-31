# Unify — Current State

All 24 original modules remain in scope. See `AI/BUILD_INFO.json` and `AI/SHA256SUMS.txt` for the exact matching distribution commit and SHA-256 checksums.

## P0 Desktop Regression — FIXED & VERIFIED

- **Root Cause Identified**: `App.tsx` polled `check_system_components` every 4 seconds; `system_components.rs` spawned 3× `powershell.exe` (`Get-PnpDevice`), `virtual_display.rs` spawned `powershell.exe` (`Get-CimInstance`), `display_capture.rs` spawned `where.exe` and 2–4× `ffmpeg.exe` synchronously with no caching and no `CREATE_NO_WINDOW`.
- **Permanent Fix**:
  - Replaced **all** status-detection subprocesses with native Win32 APIs: Registry (`advapi32`), `EnumDisplayDevicesW` / `QueryDisplayConfig` / `SetDisplayConfig` (`user32`), `waveInGetDevCapsW` (`winmm`), `SetupDiGetClassDevsW` (`setupapi`), pure-Rust `PATH` lookup, and `OnceLock`-cached encoder probe with `CREATE_NO_WINDOW`.
  - Built cached single-flight `SystemComponentsService` (`5 min` TTL, bounded background thread, non-blocking UI snapshot, manual refresh).
  - Saved exact pre-session Windows display topology via `QueryDisplayConfig` before extending and restored it safely on deactivation (`SetDisplayConfig(SDC_USE_SUPPLIED_DISPLAY_CONFIG)`), preserving external physical monitors.
  - Added in-flight guards and `document.hidden` pauses across all React polling hooks (`App.tsx`, `useUnifyAgent.ts`, `ControlView.tsx`, `AutomationExtensionsView.tsx`).
  - Added clean subprocess shutdown (`kill_active_capture()` + `release_all_inputs()`) on exit.
- **Verified Runtime Stability (30s live packaged test outside repo via `tools/test/smoke-windows-stability.ps1` on `eebffca`):**
  - Forbidden console children (`cmd.exe`, `powershell.exe`, `pwsh.exe`, `where.exe`, `pnputil.exe`, `signtool.exe`): **0**.
  - Recurring `ffmpeg.exe` probes: **0**.
  - `Not Responding` events: **0**.
  - RAM: **34.7–34.8 MB flat** · CPU: **0.30–0.33s total** · Handles: **442–443 steady** · Orphaned children on exit: **0**.
- **Android Continuity Upgrades (`eebffca`):**
  - Added persistent `WorkManager` incremental gallery backup engine (`UnifyGalleryBackupWorker.kt`) with Wi-Fi-only, charging-only, `15m`/`1h`/`6h`/`24h` schedule, deduplication manifest, manual `"Back up now"`, and run history wired into `GalleryScreen` **Backup** tab and `HomeScreen`.
  - Upgraded `Clipboard` (persistent history, copy, OTP block) and `Inbox` (search, sent history, open URL/copy) in `UnifyRedesignApp.kt`.
  - Updated Windows `Settings → System Components` with verified WHQL `VB-CABLE Pack 46 (v3.5.2.0)` recommendation.
- **Security & Extensions (`032d856`):**
  - Added Win32 DPAPI (`CryptProtectData`/`CryptUnprotectData`) helper in `dpapi.rs` and wired real `getSecurityStatus` (`dpapi_available`, `tls_resumption_disabled`) into `Settings → Privacy`.
  - Added scoped local plugin manifest loader (`plugins.rs`, `%LOCALAPPDATA%\Unify\plugins\*\plugin.json`) rejecting unrestricted permissions (`shell.exec`, `filesystem.all`) and wired into `Extensions`.
  - Added live transfer percentage & verified pills in `FilesView.tsx`.

## Complete Android Redesign (Concept `01`–`06`) — IMPLEMENTED & EMULATOR-VERIFIED

- Rebuilt the entire Android interface under `apps/android/app/src/main/java/org/unify/app/ui/redesign/` matching the exact graphite/indigo design tokens (`#101318`, `#151820`, `#1A1F28`, `#2B303B`, `#A5A6FA`, `#72D6AD`, `#F1F5F9`):
  - `UnifyIcons.kt` (custom 1.75-stroke vector icon set matching mockup SVGs)
  - `UnifyComponents.kt` (`UnifyTopBar`, `UnifyBackBar`, `UnifyDeviceCard` with 4 inline actions, `UnifyQuickTile`, `UnifyActionTile`, `UnifyStatusBanner`, `UnifySegmentedTabs`, `UnifySettingsGroup`, `UnifyBottomBar` with gesture-bar inset, tablet `UnifyTabletRail`)
  - `HomeScreen.kt` (`01 / HOME`), `DevicesAndDetailScreen.kt` (`02 / DEVICE DETAILS` + Devices list), `ActivityScreen.kt`, `ToolsScreen.kt` (`03 / TOOLS`), `GalleryScreen.kt` (`04 / GALLERY` real MediaStore 3-column photo grid + Albums + Backup), `RemoteControlScreen.kt` (`05 / REMOTE TOUCHPAD` dotted trackpad + Keyboard + Gamepad + sleek sensitivity slider), `SettingsScreen.kt` (`06 / SETTINGS`), `UnifyRedesignApp.kt`
- Implemented `UnifyCameraStreamService.kt` (Camera2 → MediaCodec H.264 Annex-B → `PeerRuntime` `android_camera`).
- Installed and visually inspected real rendered screenshots on `emulator-5554` (API 37, zero Unify crashes).
