# Unify — Current State

All 24 original modules remain in scope. See `AI/BUILD_INFO.json` and `AI/SHA256SUMS.txt` for the exact matching distribution commit (`e7386e8`) and SHA-256 checksums, [ADR-0007](../adr/ADR-0007-oss-integration-matrix.md) for the 24-module integration matrix, and [ADR-0008](../adr/ADR-0008-extended-display-repair-and-str0m-eval.md) for the P0 extended-display repair, upstream provenance correction (`SecondScrn` MIT `b696529`, `android-virtual-display` MIT `b8372a4`), and live `str0m` WebRTC impairment benchmark.

## P0 Extended Display Architectural Repair (`96e366c` / `e7386e8`)

- Fixed **clock-skew rejection** (`±5 min` tolerance + receiver-local expiry normalization) that caused `ERROR_CODE_INVALID_ARGUMENT` on Android-initiated Extend Display requests.
- Fixed **error classification & diagnostic loss** across all 17 `v1::ErrorCode` variants in `peer_runtime.rs`.
- Replaced premature monitor activation with a **coordinated state machine**: sends offer first, waits for authenticated `display_ready:<id>` from the owning viewer (`UnifyDisplayViewerActivity` after `MediaCodec.start()`), then activates virtual monitor & capture.
- Adapted `SecondScrn` MIT **`bitstream.rs`** (`b696529`) for SPS/PPS hygiene on every IDR frame, eliminated silent capture/EOF/stderr failures in `display_capture.rs`, and added live phase/stats + **Copy session diagnostics** in `DisplayLayoutView.tsx`.
- Retracted earlier `str0m` rejection after running `SecondScrn`'s live `str0m` impairment tests (**6/6 PASS**, `17.77 ms` RTT, `0` sender drops under random/burst loss); next architectural step is integrating `str0m` DTLS-SRTP/UDP video plane + zero-copy `WGC → MF` encoder.

## Direct Open-Source Integrations (`8551082` / `c30cfbc`)

- **`M23` — `wasmi` 2.0.6 (MIT/Apache-2.0):** Pure-Rust fuel-metered, memory-capped WebAssembly plugin sandbox (`crates/unify-plugin-host/src/wasm.rs`; 5/5 tests pass including `OutOfFuel` trap & OOM block).
- **`M09` — `notify-debouncer-mini` 0.8.0 + `notify` 9.0.1 (MIT/Apache-2.0 & CC0-1.0):** OS-native debounced `FolderWatcher` (`crates/unify-sync/src/watcher.rs`; 4/4 tests pass on Windows `ReadDirectoryChangesW`; cross-compiled cleanly with `inotify` for Android NDK).
- **`M02` — `ffmpeg` `ddagrab` + `SecondScrn` keyframe gate:** DXGI Desktop Duplication capture on primary origin (with `gdigrab` fallback for secondary offsets) + keyframe-gated `MediaCodec` decoder in `UnifyDisplayViewerActivity.kt`.
- **`M08` — `scrcpy` `SurfaceEncoder` tuning:** `/8*8` hardware encoder alignment, `BITRATE_MODE_CBR`, `100 ms` repeat, fixed inverted IDR recovery bug.
- **`M07` — Unlimited Gallery Pagination:** Removed 1,000-photo / 1,000-video caps (`GALLERY_MAX_ITEMS = 100_000`), lazy inline thumbnails (60/type), paged Android grid (`pageSize = 60` + **Load more (X of Y)**).
- **`M19` — Offline Document Scanner:** Pure-Kotlin Sobel edge detector + 4-corner quad finder + `Matrix.setPolyToPoly` perspective warp + contrast enhancement (zero Play Services / zero 35 MB OpenCV `.so`).
- **`M01` — File Transfer Cancel, Receive Folder & Benchmarks:** Added `cancel_file_transfer` + UI **Cancel**, persisted `choose_receive_folder`/`get_receive_folder`, and multi-case loopback TLS 1.3 benchmark (`4 KiB`: `42.5 ms`, `1 MiB`: `13.13 MiB/s`, `16 MiB`: `48.79 MiB/s` parallel / `110.44 MiB/s` solo, `20×64 KiB` batch: `1.44 MiB/s` highlighting per-file TLS handshake cost as next optimization).

## Open-Source-First Architectural Overhaul & Root-Cause Fixes

- **File Transfer Engine (`M01` — `peer_runtime.rs`, `staging.rs`, `UnifyPeerService.kt`, `UnifyDocuments.kt`):**
  - Replaced stop-and-wait 256 KiB ACK loop + per-chunk `open()+sync_data()` with **512 KiB pipelined sliding window (`8` in-flight)** + single persistent `File` handle and single `sync_data()` before atomic rename commit.
  - **Measured release benchmark (`pipelined_16mib_file_transfer_throughput_and_integrity`):** **`110.44 MiB/s`** (`144.9 ms` for 16 MiB over mutual TLS 1.3 + per-chunk SHA-256 + full-file SHA-256 + `sync_data()` + atomic rename!).
  - Auto-exports completed received files on Android to public **`Downloads/Unify/`** via `MediaStore.Downloads` (no longer hidden in `/Android/data/`!).
- **Interactive Screen Mirroring Letterbox Fix (`M08` — `ScreenMirrorPanel.tsx`):** Fixed `objectFit: "contain"` coordinate shift where clicking a portrait phone inside a wide PC window missed app icons; added exact video-rect math, letterbox guard, swipe, wheel scroll, Back/Home/Recents, and text input.
- **Gallery Video Cutoff Fix (`M07` — `UnifyGallery.kt`, `GalleryScreen.kt`, `peer_runtime.rs`):** Removed `break@outer` at 500 images (which prevented querying `MediaStore.Video.Media` at all!); now queries Images and Videos independently (`1000` each, `GALLERY_MAX_ITEMS = 2000`), adds `MediaMetadataRetriever` video thumbnail fallback, and raises local grid cap `45 -> 250`.
- **Native Windows Notifications (`M05` — `win_toast.rs`, `main.rs`):** Pure-Win32 COM `IShellLinkW` + `IPropertyStore` registers `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Unify.lnk` (`System.AppUserModel.ID = org.unify.desktop`) on startup so native Windows 11 toast banners & Action Center entries work even from the portable ZIP!
- **Pooled TLS 1.3 Input (`M04`/`M14`/`M22` — `peer_runtime.rs`, `UnifyStylusView.kt`):** Reuses one persistent TLS 1.3 stream per peer (cutting latency ~30×–100×) and overhauls Stylus pad with smooth connected `Path` strokes, live pressure bar, Undo/Clear, hover ring, and contact-release.
- **VDD Health (`M02` — `virtual_display.rs`, `system_components.rs`):** Confirmed `ROOT\DISPLAY\0001` is currently **`Status: OK`** and `\\.\pipe\MTTVirtualDisplayPipe` is **`True`** on this PC. Removed `RELOAD_DRIVER` mid-session crash trigger (previous Event `10112`/Code 43 root cause), added `pnputil /restart-device` UAC recovery, and auto-opens Android `UnifyDisplayViewerActivity` when phone initiates Extended Display.

## P0 Permissions, Request Workflows, Extended Display & Mirroring Latency — FIXED (`f216fde`, Pending Physical Re-Test)

- **Confirmed Root Causes Found & Fixed:**
  1. **Extended Display `ERROR_CODE_UNSUPPORTED` (`media.rs`, `main.rs`)**: `register_media_request` previously required `desktop|laptop|windows` for incoming `windows_display` requests, rejecting Android receivers, and Windows `start_extended_display` registered itself as `viewer` instead of `source`. Added `offer_extended_display` so Windows registers as `source` and Android (`phone|tablet|android`) registers as `viewer`.
  2. **Missing Per-Device Grants & bare `ERROR_CODE_PERMISSION_REQUIRED` (`DevicesView.tsx`, `DevicesAndDetailScreen.kt`, `peer_runtime.rs`)**: Exposed all 12 exact `NATIVE_FEATURES` (`files`, `clipboard`, `input`, `gallery`, `notifications`, `media`, `health`, `health_share`, `contacts`, `communications`, `handoff`, `ring`) on **both** Windows and Android (marking sensitive ones), added an actionable Android **Permissions Setup Wizard** (reachable from dismissible **Home** banner and **Settings → Permissions & privacy**), and clarified `PeerRuntime::classify_error`.
  3. **Broken Android Actionable Notifications & Auto-Activation (`AndroidManifest.xml`, `UnifyPeerService.kt`, `MainActivity.kt`, `UnifyRedesignApp.kt`)**: Added `singleTop` + `onNewIntent` deep-link handling, specific notification titles + **Accept/Open** & **Decline** actions (`ACTION_DECLINE_MEDIA`) for `android_camera`, `wireless_mic`, `android_mirror`, and `windows_display`, plus a global in-app approval dialog shown on **any** tab that automatically requests OS permission/consent and launches capture/viewer services.
  4. **Screen Mirroring Lag & View-only (`UnifyScreenCaptureService.kt`, `ScreenMirrorPanel.tsx`, `DisplayLayoutView.tsx`, `App.tsx`)**: Added low-latency `MediaCodec` hints and a bounded `ArrayBlockingQueue(4)` sender thread with delta-frame dropping; switched Windows pump to `4–10 ms`, `desynchronized: true`, backlog reset `12`, **Low Latency / Balanced / High Quality** presets, Queue readout, and **View only** (default) / **Interactive control** toggle (Android honestly returns an OS Accessibility/HID restriction notice).
  5. **File Sharing `"Sent 0 files"` (`main.rs`, `UnifyRedesignApp.kt`, `FilesView.tsx`)**: Moved Windows picker to `spawn_blocking`, handled cancellation cleanly, surfaced exact per-file classified errors on both Windows and Android, and fixed `FilesView` error styling.
  6. **Redacted Diagnostics & Android Disk Hygiene**: Added **Copy redacted report** in Android Advanced Diagnostics; reclaimed `23.76 GB` on `C:` and relocated AVD to `D:\AndroidAvd` (`25+ GB` free on `C:`, `50+ GB` free on `D:`).

## P0 Pairing, Discovery & QR Scanner Repair — FIXED (`d5224d5`, Pending Physical 3-Device LAN Verification)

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
