# Unify — Current State

All 24 original modules remain in scope. See `AI/BUILD_INFO.json` and `AI/SHA256SUMS.txt` for the exact matching distribution commit and SHA-256 checksums.

## P0 Pairing, Discovery & QR Scanner Repair — FIXED (Pending Physical 3-Device LAN Verification)

- **Confirmed Root Causes Found & Fixed:**
  1. **Windows VPN/virtual IP selection & mDNS port 5353 conflict (`crates/unify-discovery/src/mdns.rs`)**: `detect_local_ipv4()` previously picked VPN/virtual adapters (`vgate0` `172.30.254.56`) via UDP connect heuristic, and `UdpSocket::bind(0.0.0.0:5353)` lacked `SO_REUSEADDR`, falling back to an ephemeral port that never received Android NSD multicasts. Fixed with native Win32 `GetAdaptersAddresses` ranking (excludes VPN/tunnel/link-local/`/32`), `SO_REUSEADDR` shared UDP 5353 bind, `join_multicast_v4` + `IP_MULTICAST_IF` pinned to the real LAN adapter (`Wi-Fi 192.168.0.103` verified live on this PC!), and immediate RFC 6762 query responder replies.
  2. **Android missing `MulticastLock` & permanent NSD failure (`UnifyDiscovery.kt`)**: Added `WifiManager.MulticastLock`, API 34+ `registerServiceInfoCallback`, self-ID filtering, and `UnifyPeerService.restartDiscovery()`.
  3. **Android camera permission & silent QR decoding (`QrScannerPanel.kt`, `UnifyRedesignApp.kt`)**: Added automatic runtime `CAMERA` permission prompt + resume-from-Settings re-check, rotation-aware YUV luminance decoding, `HybridBinarizer`/`GlobalHistogramBinarizer`/inverted fallback, viewfinder reticle, live status feedback, torch toggle, haptic confirm, image-picker fallback, and preserved decoded QR for **Retry connection**.
  4. **Confusing Add Device & silent Windows `Pair` errors (`UnifyRedesignApp.kt`, `DevicesAndDetailScreen.kt`, `DevicesView.tsx`, `QrCodeCard.tsx`)**: Replaced stacked QR view with 4-tab Android **Add device** hub (`Scan QR`, `My QR`, `Address`, `Details`), always-visible **Nearby devices** section with empty state/Refresh/Troubleshooter, fixed Windows `Pair` button silently writing errors into the closed modal, increased Windows QR quiet zone (`margin: 3`) with `host:port` copy, and added `get_connection_details`, `restart_listener`, and `diagnose_endpoint` (bounded TCP check) IPCs + **Connection troubleshooting** on both platforms.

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
