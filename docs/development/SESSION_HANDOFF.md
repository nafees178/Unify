# Unify — Session Handoff

## Latest checkpoint — Monitor Overlap Fix, Per-Session Diagnostics, 3-Monitor VDD & Live UI Verification

- **Verified builds & tests:**
  - `pnpm --dir apps/windows build` (`tsc --noEmit && vite build`): **PASS** (0 errors).
  - `cargo test --bins --manifest-path apps/windows/src-tauri/Cargo.toml`: **25/25 PASS**.
  - `cargo build --release --manifest-path apps/windows/src-tauri/Cargo.toml`: **PASS**.
  - Android `assembleDebug`: **BUILD SUCCESSFUL** (25 s), installed & launched on both `OPPO CPH2729` (`192.168.0.105:44021`) and `OnePlus OPD2403` (`192.168.0.102:43119`).
- **Verified live through the frontend UI:**
  - `unify-desktop.exe` started cleanly with both `OPPO CPH2729` and `OnePlus OPD2403` online.
  - Confirmed zero stale `5190 enc / 5190 tx` / `Streaming live` / false `Device is offline or unreachable` on idle **Displays** page.
  - Tapped **Tools → Display → Request extended display (1920×1356)** on the OnePlus tablet UI → live Windows desktop streamed to tablet (`h264_nvenc`, `1860→2700 enc/tx`).
  - Clicked **Refresh** in **Windows monitor arrangement** → Display `1` (`1920×1080`) and Display `2` (`1920×1080`) rendered flush side-by-side with **zero overlap** (matching `\\.\DISPLAY1` + `\\.\DISPLAY16 Bounds={X=1920,Y=0,Width=1920,Height=1080}`).
  - Confirmed `edge_debug.log` now has **single** `WORKER_START` entries (no duplicate workers racing).
- **One-time user actions remaining (require Windows UAC):**
  - Click **Unlock 1920×1356 & 3rd monitor** (or **Advanced → Apply & restart driver**) once and accept the Windows UAC prompt so `MttVDD` reloads `C:\VirtualDisplayDriver\vdd_settings.xml` (`<count>2</count>` + `1920×1356` + `1920×864` + `1280×720`).
  - Click **Enable Unify Camera** in **Camera & Mic** once and accept the UAC `regsvr32` prompt (`unify_vcam.dll` is confirmed present beside `unify-desktop.exe`).

## Earlier checkpoint — Tablet Responsive Pass, Multi-Monitor Hub, Auto-Popup Display Approval & Remote Control Fixes

- **Verified builds:**
  - `pnpm --dir apps/windows build` (`tsc --noEmit && vite build`): **PASS** (2.91 s, 0 errors).
  - `cargo test -p unify-core --lib media`: **3/3 PASS**.
  - `cargo test --manifest-path apps/windows/src-tauri/Cargo.toml`: **24/24 PASS** (0 warnings).
  - `cargo build --release --manifest-path apps/windows/src-tauri/Cargo.toml`: **PASS** (40.77 s, 0 warnings); `unify_vcam.dll` present beside `unify-desktop.exe`.
  - Android `assembleDebug`: **BUILD SUCCESSFUL** (31 s).
- **Live 3-device checks (`LAPTOP-P8174E7M` + `OPPO CPH2729` USB + `OnePlus OPD2403` Wi-Fi ADB `192.168.0.102:34027`):**
  - Both Android devices paired with PC (12/12 grants each) and each other (`OPPO CPH2729` ↔ `OnePlus OPD2403` live heartbeat online); both have `UnifyAccessibilityService` enabled.
  - LAN TCP verified bidirectional (`PC:55359` reachable from phone & tablet; `Phone:38523` and `Tablet:46663` reachable from PC).
  - Real `OnePlus OPD2403` screenshots confirmed flagship 4-across Tools + 2-column groups + clean Settings without `Continuity` + `"Your devices"` Home card + 0 crashes.
- **Root causes fixed:**
  - Multi-session `MediaHub` (`HashMap`) + per-session `display_capture.rs` so extended display and wireless mic coexist and multiple virtual monitors can stream simultaneously.
  - Auto-popup `windows_display` / `windows_audio` approval modal in `App.tsx` (previously hidden silently in Request Center bell).
  - `DisplayLayoutView.tsx` & `ScreenMirrorPanel.tsx` Phone Link–style collapsible **Advanced** drawers.
  - Laptop-friendly `Ctrl+Alt+L` (Edge Lock) & `Ctrl+Alt+Esc` (panic escape) in `edge_control.rs`, plus `Linked edges` warning when `edge_layout.json` is empty (`[]`).
  - `UnifyDisplayViewerActivity.kt` handles `INFO_OUTPUT_FORMAT_CHANGED` so Android ↔ Android mirroring stops stretching.
  - `UnifyAccessibilityService.kt` maps `"move"`, `"right_click"`, `"double_click"`, trackpad `left_click (0,0)`, and `"key:*"` fixing Tablet → Phone remote control.
- **Honest open items (require user action on Windows/Android):**
  - Assign desired edges on Windows **Displays** canvas (`edge_layout.json` is currently `[]` after re-pairing).
  - Optional: click **Enable Unify Camera** (1-click UAC `regsvr32`) to register `unify_vcam.dll` (registry entry currently absent, DLL present beside exe).
  - Optional: set `<count>2</count>` (and add `1920x1356`) in `C:\VirtualDisplayDriver\vdd_settings.xml` + restart VDD driver to extend phone and tablet simultaneously.
  - Latest APK (`INFO_OUTPUT_FORMAT_CHANGED` + `UnifyAccessibilityService` action map + tablet UI) installed & launched cleanly on **both** Tablet (331 ms) and Phone (1060 ms).
  - Duplicate old `OnePlus OPD2403` peer entry (`760D4F31...`) remains in `unify.db` alongside newly paired `D7DEE745...` — revoke old offline duplicate from Devices view.

## Prior checkpoint — Full Redesign, Virtual Camera, Edge-Crossing, Inline Reply & Speaker Guard

- **Verified builds:**
  - `native/windows/virtual-camera/build/Release/unify_vcam.dll` (177 KB, 0 warnings) — staged next to `unify-desktop.exe`.
  - `pnpm --dir apps/windows build` (`tsc --noEmit && vite build`): **PASS** (2.92 s, 0 errors).
  - `cargo test --manifest-path apps/windows/src-tauri/Cargo.toml`: **24/24 PASS** (0 warnings).
  - Android `assembleDebug`: **BUILD SUCCESSFUL** (20 s).
- **Key fixes delivered:**
  - Eliminated `mttvdd.dll` `0xc0000005` crash (`SETDISPLAYCOUNT 1` / `RELOAD_DRIVER` blocked).
  - Added `STOP_REQUESTED` eliminating false `"GPU encoder couldn't start"` error on close; cleared stale `"Waiting viewer ready"` / offline error when frames flow in `DisplayLayoutView.tsx`.
  - Built & wired `unify_vcam.dll` (`MFCreateVirtualCamera`, NV12-first) with 1-click UAC `"Enable Unify Camera"`, 7-level DLL lookup, and live `camera_flip` Front/Back switching.
  - Added `audio_guard.rs` (`IPolicyConfig::SetDefaultEndpoint`) auto-restoring real speakers on startup; verified live restoration of `eCommunications` → `Speakers (Realtek(R) Audio)`.
  - Built `edge_control.rs` (`WH_MOUSE_LL`/`WH_KEYBOARD_LL`, Per-Monitor DPI v2, `Ctrl+Alt+Home` panic escape, auto-start, live diagnostics) + Android `TYPE_ACCESSIBILITY_OVERLAY` floating cursor.
  - Added real Win32 `set_virtual_display_position` (`ChangeDisplaySettingsExW`), all 12 permissions ON by default on pairing, Automation CRUD, `SetCurrentProcessExplicitAppUserModelID("org.unify.desktop")`, Phone Link–style inline notification reply/mark-read/dismiss, persisted unread badge count, PC → Phone notification forwarding, and **Features** sidebar group moved out of Settings.
  - Redesigned both Windows and Android in **Obsidian Zinc + Signal Blue** with white-thumb spring switches, adaptive `unify.` Android launcher icon, spacious `Tools`, auto-popup pairing modal, and native Tauri 2 OS file drag-and-drop.
- **Open honest follow-ups:** Physical multi-device (Windows + Phone + Tablet) test of Edge-Crossing, Android-to-Android Mirror/Camera/Audio parity, dynamic native tablet aspect ratio matching (e.g. 7:5 OnePlus Pad 2) + multi-monitor concurrent virtual displays (`MttVDD` count > 1), Play Store signing / verified developer ID (for Play Protect warnings), and Android sanctioned foreground/IME clipboard options (no OS security bypasses).

## Prior checkpoint (`e7386e8` / `96e366c` — P0 Extended Display Repair & `str0m` Evaluation Verified)

- **Matching artifacts in `AI/` (`e7386e84988ea3d42ff044ebc8d9c049dcebeff6`):**
  - `AI/unify-windows-x64-portable.zip`: SHA-256 `1e55cf71ed477eb3919757672dcc08208d2027bd1042032f93061379b195cf3f` (`unify-desktop.exe`: `17,705,472` B).
  - `AI/Unify-Android.apk`: SHA-256 `7dfed1689e22c358503d0a4413af49edc2b69a751241e4203308afe2b37a9b6b`.
- **5 confirmed P0 Extended Display root causes fixed (`ADR-0008`):**
  1. Clock-skew rejection (`±5 min` tolerance + receiver-local expiry normalization in `media.rs`).
  2. Error classification & redacted diagnostic preservation across all 17 `v1::ErrorCode` variants (`peer_runtime.rs`).
  3. Coordinated state machine waiting for authenticated `display_ready:<id>` from owning Android viewer **before** activating virtual monitor/capture (`main.rs`, `peer_runtime.rs`).
  4. Zero silent capture failures + `SecondScrn` MIT `bitstream.rs` SPS/PPS hygiene + live phase/stats & **Copy session diagnostics** (`display_capture.rs`, `DisplayLayoutView.tsx`).
  5. Android `UnifyDisplayViewerActivity.kt` explicit `PENDING → STARTING → BUFFERING → ACTIVE → FAILED | STOPPED` states, `display_ready` ack, pre-first-frame error exit via new JNI exports, `25s` deadline, **Retry / Close**.
- **Provenance & `str0m` correction:** Cloned & inspected **`niposch/SecondScrn`** (MIT, `b696529`) and **`fahrulseptiana/android-virtual-display`** (MIT, `b8372a4`). Live `str0m` WebRTC impairment suite passed **6/6** (`17.77 ms` RTT, `0` sender drops under random/burst loss), retracting earlier `str0m` rejection.
- **Verification:** `unify-core --lib` **3/3**, `p2p_ecosystem` **6/6**, `unify-desktop` **9/9**, Windows launch **PASS** (`40.6–41.6 MB`, `0` NotResponding / ForbiddenChildren, `FfmpegProbes=1`), Android emulator cold launch **PASS** (`PID 6037`, **0 crashes**).

## Prior checkpoint (`c30cfbc` / `8551082` — Direct OSS Integrations & Matching Packages Verified)

- **Matching artifacts in `AI/` (`c30cfbc1bf4fdc12e5f9065f8fa617a9440be335`):**
  - `AI/unify-windows-x64-portable.zip`: SHA-256 `548d0d357873fd042cc3963f5ceaf4f56c9590c158b27a4ae8cb2210a71e56dd` (`unify-desktop.exe`: `17,624,576` B).
  - `AI/Unify-Android.apk`: SHA-256 `cf2d90b0b957085c1be7be7d6b45e9e89fa6b6b4d2025a636631fba32aae9b68` (includes freshly rebuilt `arm64-v8a` & `x86_64` `libunify_ffi.so` with `notify` 9.0.1).
- **Direct Upstream Components & Real Code Upgrades (`ADR-0007`):**
  - **`wasmi` 2.0.6** (MIT/Apache-2.0, `M23`): Real fuel-metered, memory-capped WebAssembly plugin sandbox (`crates/unify-plugin-host/src/wasm.rs`, 5/5 tests pass including infinite-loop `OutOfFuel` trap & 2 MiB OOM rejection).
  - **`notify-debouncer-mini` 0.8.0 + `notify` 9.0.1** (MIT/Apache-2.0 & CC0-1.0, `M09`): OS-native debounced `FolderWatcher` (`crates/unify-sync/src/watcher.rs`, 4/4 tests pass).
  - **`ddagrab` (DXGI Desktop Duplication, `M02`):** Integrated into `display_capture.rs` (auto-selected on primary origin, `gdigrab` fallback for secondary offsets) + `SecondScrn`/`scrcpy` SPS/PPS keyframe gate in `UnifyDisplayViewerActivity.kt`.
  - **`scrcpy` `SurfaceEncoder` tuning (`M08`):** `/8*8` hardware alignment, `BITRATE_MODE_CBR`, `100 ms` repeat, fixed delta-drop IDR recovery bug.
  - **Gallery unlimited pagination (`M07`):** Removed 1,000-photo / 1,000-video caps (`GALLERY_MAX_ITEMS = 100_000`), lazy inline thumbs (60/type), paged Android grid (`pageSize = 60` + **Load more (X of Y)**).
  - **Document Scanner (`M19`):** Pure-Kotlin Sobel edge scoring + 4-corner quad detector + `Matrix.setPolyToPoly` perspective warp + contrast enhancement (`UnifyScanner.kt`).
  - **File Sharing (`M01`):** `cancel_file_transfer` + UI **Cancel**, persisted configurable Windows receive folder (`choose_receive_folder`/`get_receive_folder`), plus multi-case release benchmark (`4 KiB`: `42.5 ms`, `1 MiB`: `13.13 MiB/s`, `16 MiB`: `48.79 MiB/s` parallel / `110.44 MiB/s` solo, `20×64 KiB` batch: `1.44 MiB/s` — exposed per-file TLS handshake cost as next optimization).
- **Verification:** `unify-plugin-host` **5/5**, `unify-sync` **4/4**, `unify-core --release p2p_ecosystem` **5/5**, Windows stability gate **PASS** (`38.5–38.9 MB`, `0.19–0.20s` CPU, `0` NotResponding / ForbiddenChildren / FfmpegProbes / Orphans, `TOAST_AUMID_SHORTCUT_EXISTS=True`), Android emulator cold launch **PASS** (`2824 ms`, PID `5728`, **0 crashes**).

## Prior checkpoint (`72e27e8` — Duplicate Mirroring Toolbar Fixed & Matching Packages Verified)

- **Matching artifacts in `AI/` (`72e27e86a694215ee73f9e263fec16676db7198b`):**
  - `AI/unify-windows-x64-portable.zip`: SHA-256 `18b2744c15942bcc6a2ad6c77b18f963bbbe4eee26e788eb62c37a5cff64a5e6` (`unify-desktop.exe`: `17,573,376` B).
  - `AI/Unify-Android.apk`: SHA-256 `e90c5ae92af2fcda70ca8a11936cf1ab226a3c276bec41452204fd425ba97120` (byte-for-byte identical to `eb4937b` emulator-verified APK).
- **Fixes in `72e27e8`:** Removed duplicate `Back / Home / Recents / Type` control bar from `ScreenMirrorPanel.tsx` header, aligned default quality preset to `"balanced"` (`720p / 30 FPS / 2.5 Mbps`), and synced `REQUIREMENTS_LEDGER.json`, `ARCHITECTURE_DECISIONS.md` (`ADR-0006`), `BLOCKERS.md`, and `TECHNICAL_DEBT.md`.
- **Verified on `72e27e8`:** Extracted Windows desktop + 15s stability gate **PASS** (`38.6–39.0 MB`, `0.20–0.27s` CPU, `513–515` handles, `0` NotResponding / ForbiddenChildren / FfmpegProbes / Orphans, `TOAST_AUMID_SHORTCUT_EXISTS=True`), `tsc --noEmit && vite build` **PASS** (`417.13 kB`), and Android APK cold-launch smoke **PASS** (`2678 ms`, PID `5191`, **0 crashes**).

## Prior checkpoint (`eb4937b` — Open-Source-First Overhaul & Matching Packages Verified)

- **Matching artifacts in `AI/` (`eb4937b9171b503c59407638daa9c49922918e2f`):**
  - `AI/unify-windows-x64-portable.zip` (`10,764,290` B, SHA-256 `fbacc49665372f57df322fa8e6a2d1e19dd537f9ac7f733eb6f07b9cbc6dec26`)
  - `AI/Unify-Android.apk` (`61,123,424` B, SHA-256 `e90c5ae92af2fcda70ca8a11936cf1ab226a3c276bec41452204fd425ba97120`)
- **Key fixes delivered in `eb4937b` (plus `9e8cc0b` / `d4dffa1`):**
  - **File Transfer (`M01`):** 512 KiB chunks + 8-in-flight pipelined sliding window + persistent open `File` handle with single `sync_data()` before atomic rename → **`110.44 MiB/s`** (`144.87 ms` for 16 MiB loopback TLS 1.3 release benchmark; up from `11.26 MiB/s` debug / `97.51 MiB/s` pre-`staging.rs` release). Android now auto-exports completed received files to public **`Downloads/Unify/`** via `MediaStore.Downloads`.
  - **Extended Display (`M02`):** Confirmed `ROOT\DISPLAY\0001` (`MttVDD 26.12.3.103`) currently **`Status: OK`** and `\\.\pipe\MTTVirtualDisplayPipe` **`True`**. Removed mid-session `RELOAD_DRIVER` crash trigger (Event `10112`/Code 43), added `pnputil /restart-device` UAC recovery, Windows *Allow & extend* button, and auto-opening Android `UnifyDisplayViewerActivity`.
  - **Interactive Screen Mirroring (`M08`):** Fixed `objectFit: "contain"` letterbox coordinate bug (exact rendered video-rect math + black-bar guard) and wired full `tap`/`swipe`/`scroll`/`Back`/`Home`/`Recents`/`text` via opt-in `UnifyAccessibilityService`.
  - **Gallery (`M07`):** Fixed `break@outer` 500-photo cutoff that dropped ALL videos; now queries Images & Videos independently (`1000` each, `GALLERY_MAX_ITEMS = 2000`), adds `MediaMetadataRetriever` video thumbnails, and raises local grid cap `45 -> 250`.
  - **Native Windows Notifications (`M05`):** Pure-Win32 COM `IShellLinkW` + `IPropertyStore` registers `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Unify.lnk` (`org.unify.desktop`) on startup (`True` confirmed) so native Windows 11 toast banners & Action Center work even from the portable ZIP; fixed Android `VISIBILITY_PRIVATE` preview drop.
  - **Input & Stylus (`M04`/`M14`/`M22`):** Pooled persistent mutual-TLS 1.3 input streams, 60 Hz mouse drag batching, dual-stick analog gamepad, and polished 340 dp `UnifyStylusView`.
  - **OSS Audit (`ADR-0006`):** Documented all 24 modules in [ADR-0006](../adr/ADR-0006-open-source-first-subsystem-audit.md) with `AGPL-3.0-or-later` compatibility.
- **Verification completed:** `unify-core` + `unify-discovery` **11/11**, `unify-desktop` **8/8**, Windows `tsc --noEmit && vite build`, extracted Windows stability gate (`38.5–39.0 MB` RAM, `0.11–0.19s` CPU, `0` NotResponding / ForbiddenChildren / FfmpegProbes / Orphans, Start Menu shortcut `True`), and Android API 37 emulator cold-launch smoke (`Status: ok`, `2678 ms`, PID `5191`, **0 crashes**).
- **Remaining limitations (honestly open):** Physical 3-device LAN acceptance, optional owner-approved drivers (`VB-CABLE Pack 46`, `ViGEmBus 1.22.0`), Windows Media Foundation `MFCreateVirtualCamera` COM DLL, Opus/`str0m` realtime audio/video evaluation, `wasmtime` plugin sandbox, OpenCV edge-detection scanner, and production signing/installer tooling.

## Prior checkpoint (`f216fde` + `806b52b` + follow-up)

- Fixed Extended Display `ERROR_CODE_UNSUPPORTED` (`offer_extended_display`: Windows `source` -> Android `viewer`), exposed all 12 `NATIVE_FEATURES` grants on both platforms, added Android **Permissions setup** wizard + actionable notification/dialog deep links (`singleTop`, `onNewIntent`, `ACTION_DECLINE_MEDIA`), tuned screen mirroring latency + `View only`/`Interactive control`, fixed silent `"Sent 0 files"` errors, added exportable **redacted diagnostics report** on Windows & Android, and added active-sessions Stop controls to Windows `RequestCenterDrawer.tsx`.
- Verified `extended_display_offer_registers_android_viewer_and_all_12_grants_work`, extracted Windows 30s stability smoke (`35.5–35.6 MB` RAM, `0.17–0.28s` CPU, `NotResponding=0`, `ForbiddenChildren=0`, `FfmpegProbes=0`, `Orphans=0`), and Android API 37 emulator smoke (`f216-home.png`, `f216-permissions-wizard.png`, 0 crashes).
- Remaining open work: physical 3-device LAN acceptance, optional owner-approved drivers (`VB-CABLE Pack 46`, `ViGEmBus 1.22.0`), MF COM virtual webcam DLL, Opus/`str0m` realtime media evaluation, persistent transfer resume / folder-sync watchers / WASM plugin sandbox.

## Functional repair checkpoint (b2890a1)

- Clean starting checkout: `main` at `7a82631`. Previous QR work renders a QR image; no camera pairing scanner was found.
- PairHello now supplies the initiator listener port; incoming pairing no longer caches the ephemeral TCP source port. Note routing tests exercise both directions without manual endpoint assignment.
- Reconnection can authenticate fresh discovery endpoints against the specific peer certificate after both peers restart. Wrong-target trusted certificates are rejected. Trusted endpoint discoveries are omitted from nearby cards; discovery and reachability views expire.
- Android NSD is the discovery provider on Android. JNI runtime start/stop is serialized and repeated start reuses the listener. The startup banner tracks the service state. Alarm vibration permission and exception handling were added.
- Verified: `cargo test -p unify-core --test p2p_ecosystem` (2 passed), `cargo check -p unify-ffi`, Android FFI build for arm64 and x86_64, `assembleDebug` (success after the checkpoint).
- Physical device Logcat and bidirectional LAN testing are still pending. Initial emulator launch selected the wrong SDK root; retry using `ANDROID_HOME` and `ANDROID_SDK_ROOT` set to `D:\AndroidStudio`.
- Remaining repair priorities: native receiving dispatcher and correlated execution results; authenticated endpoint persistence and heartbeat; NSD resolution lifecycle; QR scanning; transfer staging and integrity; notification forwarding; remote clipboard/media; module-specific UI and full 24-module acceptance audit. None of these remaining items are considered complete.

## Follow-up checkpoints (e65eccb, c455b2a)

- Remote Find Device requests now use a bounded native execution queue. Android foreground service invokes its alarm controller and Windows uses a bounded repeated system alert sound. The sender waits for actual completion and receives a correlated failure when execution fails. Peer identity, request correlation, protocol version, and result checks were added to peer replies; unknown operations and missing transfers no longer receive successful acknowledgements.
- Direct file transfer now streams bounded chunks and uses the existing staged writer. Receivers verify the exact chunk position/length, chunk hash and whole-file hash before publishing a file, isolate transfer IDs by sender, and keep both versions on collisions. Persistent resume and cancellation still need integration.
- `cargo test -p unify-transfer -p unify-core`: 9 tests passed. This includes authenticated reconnect after port change, failed native execution, bidirectional note sending, staged integrity, and duplicate file names.
- Windows `npm run build`, `cargo build --release --manifest-path apps/windows/src-tauri/Cargo.toml`, and `tools/test/smoke-windows-desktop.ps1` all passed. Windows executable built from `c455b2a` is 13,621,760 bytes.
- Android FFI arm64 and x86_64 build and `assembleDebug` passed; smoke installation and launch of the latest APK on `emulator-5554` passed (API 37.0). Earlier on the same emulator, UI automation verified Home status `Available for nearby devices`, a running connected-device foreground service, granted VIBRATE permission, and survival of Test Local Alarm + Stop Alarm with no crash buffer entries.
- The next active work is to extend native execution to clipboard, URL handoff, media and notifications, implement user-facing per-peer module permissions, persist authenticated endpoint hints in the existing peer-route store, and verify regular heartbeats. Physical Windows/Android and Android/Android end-to-end operation results remain unverified. No hardware-dependent modules or the full product are declared complete.

## Native permissions, clipboard, discovery and QR checkpoints

- `88fa0d0`: per-peer receive permissions for clipboard and Find Device are stored in the existing grants table and checked before queuing and at execution. Permission toggles are available on both trusted-device screens. Clipboard pause is persistent and enforced by the shared runtime in both directions. Windows can target a chosen trusted peer; Android applies and verifies clipboard content only while its app is focused.
- `6385c7f`: Android DNS-SD resolution runs one request at a time, own interface addresses and service names are filtered, and NSD-present peers refresh the Rust discovery TTL. Emulator Home no longer lists its stale local endpoint.
- `1dac731` / `613abc5`: Android has CameraX preview and ZXing decoding plus an explicit QR image picker. QR v2 binds the endpoint to the exact certificate fingerprint and peer identity, validates expiry, and uses TLS-exporter-bound SAS; both users must confirm. Earlier app versions need updating together to use this new confirmation protocol.
- Automated: `cargo test -p unify-core -p unify-db` passed 7 tests; `cargo test -p unify-core -p unify-discovery` passed 8 tests. Wrong QR certificate and permission-denied/paused native actions were exercised. Windows release build and smoke passed; Android arm64/x86_64 FFI and APK build passed, including the new CameraX dependency. Latest APK with the image picker was installed and exercised on the emulator.
- Actual Android emulator integration: `cargo run -p unify-core --example emulator_peer_smoke -- AI/emulator-pairing-retry.json` (interactive terminal), generated a QR image, selected it using the Android image picker, compared identical SAS codes, confirmed both sides and saw one trusted peer in Android. With a temporary ADB port forward, clipboard was denied before granting; after grant the host received `Ok(())` and Android Paste from Clipboard showed `Unify emulator clipboard verification`. Private Pause Mode rejected another request. Remote ring/stop and note returned `Ok(())`; the received note appeared in Android Inbox. No fatal crash was recorded. The test peer was revoked and temporary port forwarding removed afterward.
- CameraX was granted camera access and displayed live emulator camera frames, but the emulator's image-file camera cut off the QR code. End-to-end decode was verified through the image picker; a full live-camera scan remains unverified. Real physical device LAN and audio playback are still pending.
- Next active work: complete persisted authenticated route hints and heartbeat/liveness, expand native execution to URL handoff, media and notification receipt/forwarding, add feature-specific acceptance flows and continue the full 24-module traceability audit. Android background clipboard needs a user-actionable queue. Transfer resume, operation history, UI redesign and hardware-dependent modules remain pending.

## Earlier session evidence

- **Last Verified Branch/Repo:** `main` (`e0832b0`, `https://github.com/nafees178/Unify.git`)
- **Commit Author Policy:** `Nafees Ansari <70885999+nafees178@users.noreply.github.com>` (zero AI attribution)
- **Artifacts:**
  - Android debug APK: `apps/android/app/build/outputs/apk/debug/app-debug.apk` (`38,827,410` bytes, SHA-256 `15F051248797E001D420A1F16CD27A9250F598BD2E921C98464F488373D84F2A`) — **VERIFIED on Android 17 (API 37.0) emulator (`emulator-5554`)**
  - Windows portable ZIP (gitignored): `AI/unify-windows-x64-portable.zip` (SHA-256 `68DD3713CBDFB127A5C2635245771215AAA13D1A0E535F1811552DF6A0E6C1F6`) — **VERIFIED via `tools/test/smoke-windows-desktop.ps1`**

## Recent Commits
- `e0832b0` — `fix(android): resolve Android 14+ connectedDevice FGS crash, DB init race, and add FFI panic guard` (+ `tools/test/smoke-android-app.ps1`).
- `7a91785` — `feat(android): wire Tools tab URL handoff and Find Device directly to paired PeerRuntime peers`.
- `0716947` — `chore(lock): sync Cargo.lock for unify-discovery tokio dependency`.
- `b847e34` — `feat(p2p): add actionable error classification and QR bootstrap IPC/JNI`.
- `1a6680b` — `feat(core): add per-pair capability matrix and restart/endpoint-change reconnect test`.
- `37e56c6` — `feat(p2p): add QR bootstrap validation, direct Android Clip/Inbox send, and sync handoff docs`.
- `8402123` — `feat(discovery): add pure-Rust RFC 6762 mDNS advertisement/discovery and direct multi-peer file send`.
- `9c43eec` — `feat(p2p): wire symmetric PeerRuntime, bidirectional Android NSD/PeerService, SAS pairing, and auto-start Windows UI`.
- `bb2f4a7` — `feat(core): add symmetric multi-peer PeerRuntime with SAS pairing and direct Android-to-Android tests`.

## Exact Verification Commands
- Core & mDNS tests: `cargo test -p unify-core -p unify-discovery` (`8/8` passed)
- Android FFI: `powershell -ExecutionPolicy Bypass -File tools\build\build-android-ffi.ps1`
- Android APK: `$env:JAVA_HOME='C:\Users\Nafees\.jdks\jbr-17.0.14'; $env:ANDROID_HOME='D:\AndroidStudio'; cd apps\android; .\gradlew.bat assembleDebug --no-daemon`
- Android runtime smoke test: `powershell -ExecutionPolicy Bypass -File tools\test\smoke-android-app.ps1` (**PASSED** on `emulator-5554` / API 37.0)
- Windows smoke test: `powershell -ExecutionPolicy Bypass -File tools\test\smoke-windows-desktop.ps1 -ExePath apps\windows\src-tauri\target\release\unify-desktop.exe` (**PASSED**)

## Exact Next Task
1. Confirm the fixed APK runs cleanly on the user's physical Android phone & tablet and test real multi-device LAN discovery/pairing/transfer (`L6`).
2. Add visual QR code rendering + Android CameraX QR scanner wired to `get_qr_bootstrap` / `nativeGetQrBootstrap` → `request_pairing`.
3. Continue remaining external/hardware-dependent module work (`M02`/`M11` WDK/WHCP driver signing, `libwebrtc` native binaries, release signing keys).

## Route recovery and native integration checkpoints

- `b8a6fdb` persists authenticated route hints using an identity-derived encryption key, verifies reachability by authenticated heartbeat, expires routes and restores connectivity after listener restart. OS-backed key protection remains pending.
- `cb915b3` adds encrypted durable pending URL offers with per-peer permission and explicit Open/Decline on both platforms. Emulator verified denial, permission grant, foreground and background notification, decline and explicit Chrome launch.
- `df5598b` adds remote media commands and notification forwarding through the trusted runtime. Emulator verified music-stream volume 5→6→5; notification opt-in, allowlist, metadata delivery, OTP filtering and dismissal. Android active-session playback and physical Windows media effects remain unverified.
- `78d7824` adds durable transfer history, native multi-file selection, staged incoming files with explicit peer auto-accept permission, Android Open/Share/Save copy and notification. Bidirectional Android-emulator/host transfer of the 42-byte synthetic fixture verified SHA-256 `EC495FEF68558613A960F6C436E2E9FF8B9F0AECA6910DE5F9D52152C6587A29`; Android Save copy preserved the hash. Native Windows notifications require an installed app. Resumable offsets, manual approvals, cancellation/retry, directories and real Windows GUI file exchange remain pending.
- `2887010` integrates M16 native battery, charging, storage and authenticated heartbeat latency with per-peer receive and automatic-share controls. `cargo test -p unify-core --test p2p_ecosystem` passed both tests, including permission denial and opt-in automatic sharing after reconnect. Windows release build and launch smoke passed (15,380,480-byte binary). Android arm64/x86_64 FFI, debug APK and smoke passed. On emulator API 37, QR pairing with matching SAS was verified; receiving health before permission was denied; after approval the Home card showed synthetic 68% charging and latency. Android Send Health delivered actual 100% charging, 8,112,918,528 free bytes of 10,411,143,168 total and 5 ms RTT to the isolated host. Test peer revoked and port forwarding removed. Low-battery alerts, richer quality metrics and physical device testing remain pending.
- Next active work is the authorized remote gallery, followed by actual folder synchronization and communications. Full 24-module completion and UI overhaul are still outstanding.

## Remote gallery checkpoints

- `be31703` implements authenticated per-peer MediaStore/SAF-selected metadata and thumbnail catalogues, bounded 32-item pages, photo/video counts, search, album filters, and Android and Windows browse views. A gallery selection is scoped to one peer and held only for the runtime session. Revocation clears its entries. Emulator verified an explicitly selected synthetic document (9,894 bytes) with a 12,732-character JPEG thumbnail and denial before/after sharing; Android browsed the synthetic host catalogue. Windows release and Android debug builds passed launch smoke.
- `8c5293f` adds one-shot authenticated original requests, allowing only the specifically requested transfer without granting general incoming-file permission. The source rechecks its gallery selection and sends through the staged SHA-256 file transfer, with a 512 MB original staging bound. Transfer history records awaiting, transferring, completed/failed/expired/interrupted states, Windows has original download and page multi-selection, Android stages only the chosen URI and supports original download. Automated ecosystem tests passed, including duplicate download rejection and regular-file denial while a requested gallery original succeeded. `cargo check -p unify-ffi -p unify-cli` passed; Windows release build and smoke passed (15,583,232 bytes); arm64/x86_64 Android FFI, APK build and smoke passed. On the Android emulator, both directions transferred the 9,953-byte synthetic PNG, with Android Save copy and host received file matching SHA-256 `6910FDE87B20D388ACA47F87BE916E52DE96148820BD4E3969139663534AFC8C`. Test peer revoked and port forwarding/test public fixtures removed afterward. Actual Windows GUI original browsing/download, video thumbnails, multiple albums, persistent gallery backup/incremental jobs, and physical devices remain pending.
- M09 cross-device synchronization is the next active implementation. The current local backup uses `fs::copy` and can overwrite a conflicting target despite the non-destructive wording, so that must also be repaired.

## Phase stop — folder synchronization and physical-device handoff

- `9d0460b` repairs local backup overwrite behavior. Verified staging, collision-preserving copies, hash deduplication, overlapping-folder rejection, and native folder selection. `1a112c9` implements authenticated one-way cross-device folder synchronization with separately authorized receive roots, encrypted persisted root handles in `resource_roots`, per-peer grants, SHA-256 per-path comparison, staged transfer, nested folder paths, deterministic conflict copies and transfer history. Windows can select a source and authorize a receive folder; Android can select a source document tree, synchronize to a configured PC, pause after a file and rerun to compare again. The Android source stages one document at a time with a 512 MB per-file bound. Android destination SAF integration is still pending.
- Final verification at code commit `1a112c9`: 2 ecosystem tests, 3 sync tests, 4 transfer tests passed, including deny-before-grant, nested transfer, no general file grant required, unchanged detection, conflict copies and count, preserved destination-only files, revoke and encrypted receive-folder restoration across restart. `cargo check -p unify-ffi -p unify-cli` passed. Windows production UI and release executable build passed launch smoke without a dev server. Android arm64/x86_64 FFI and debug APK built, installed and passed emulator launch smoke with zero fatal crashes. The final cross-device folder flow has core integration coverage and UI build/launch coverage; a full Android SAF-to-Windows GUI or physical LAN sync has not yet been exercised.
- Latest Windows executable: `apps/windows/src-tauri/target/release/unify-desktop.exe`, 15,818,240 bytes, SHA-256 `2F70FC967ABD075B6172C1558F64B8DA2FF2EBB95B0B2DD739702AF14DBFEDCE`.
- Latest Android debug APK: `apps/android/app/build/outputs/apk/debug/app-debug.apk`, 59,896,687 bytes, SHA-256 `E1612424537E20BB23350B8CA8FE4262CCF36039E2560DDB5597C2F5D03BDB5E`.

### Physical test checklist

1. Use the two latest builds on the same Wi-Fi. Pair through Windows QR and Android Scan Pairing QR or Choose Pairing QR Image, compare SAS, confirm both. Restart both apps and check the trusted peer reconnects and is not duplicated in Nearby.
2. Enable the relevant incoming permission on the receiving device. Send a note both ways, send clipboard while Android is active, ring and stop, and offer a URL, then accept/decline. Test with permission disabled and clipboard pause enabled.
3. Transfer a small synthetic file both ways, confirm progress, history and Open/Save copy, compare content. Windows native toast delivery requires installed-app support. Android media volume and notification forwarding (explicit notification access and app allowlist) can be exercised independently.
4. Enable health reports on the receiver and share health on its peer; check battery, charging, storage, latency and stale data indicators. Use Tools Send Health for a manual report.
5. Android Tools > Gallery > Select media to share, select only synthetic photos/videos for the chosen PC. Windows Gallery & Files > Remote Gallery, choose the phone and Browse. Search and download originals, inspect Transfers, and verify Stop sharing blocks new queries. Android can browse compatible peer catalogues as well.
6. For folder sync, Windows Gallery & Files > Folder synchronization > select Android peer > Choose receive folder. Android Files > Folder synchronization > Choose source folder using the system picker > Synchronize selected folder. Use small test folders with nested files. Re-run, verify unchanged items skip, modify the same filename on both ends and confirm a conflict copy is created while the destination original survives. Choose Stop receiving and verify later sync requests fail. Two Windows peers can configure sender and receiver similarly. Android receiving a folder sync is not implemented yet.

### Remaining work and restart point

- Physical Windows/Android and Android/Android LAN and lifecycle verification, actual live QR camera scan, notification/media-session hardware behavior, Windows native GUI transfer/gallery/sync end-to-end, packaging and signing.
- M01 persistent byte resume, cancellation/failure cleanup/retries, manual approval, directory/multi-target/general drag-drop; M03 Android background clipboard user-action queue; M16 alerts/richer health metrics; OS-backed identity and database protection.
- M07 persistent album/backup configuration, richer album/date organization, quality/fullscreen original preview, video validation and automated incremental backups. M09 Android SAF destination and Android-to-Android, persistent job/manifests, scheduling/watchers, bidirectional revision/conflict reconciliation, version history/restore, bandwidth/metered/exclusion policy, robust pause/retry and offline reconciliation.
- Next implementation phase after user resumes: finish remaining gallery/sync gaps and build actual M06 communications (authorized contacts, dialer/message offers and supported notification actions), then continue remaining M02/M04/M08/M10–M12/M14/M18/M19/M21–M24 hardware/session/automation/layout and UI work using the full original specification. Release acceptance for all 24 modules remains outstanding.
- User requested a pause at this phase checkpoint. Do not start the next phase automatically; review this handoff and the user's test results when they resume. No remote push or release publication performed.

## Resumed distribution, gallery and Android sync (3aa69b2)

- `612c52f` creates the matching distribution with `tools/build/build-distribution.ps1 -Verify`, checked source revision, locked dependencies, portable ZIP, APK and checksum/provenance manifests. Windows installer remains pending. `fdd92cc` adds per-peer persistent Android selected-document grants, opaque stable item IDs, restore and revocation handling, gallery filters and cross-page original selection. Both packages built and launched.
- `3aa69b2` adds persistent Android source/receive folder selections and a document-provider branch to the existing authenticated sync protocol. The receiver compares SHA-256 under its explicit grant, verifies the incoming staged file, creates a provider temporary document, verifies readback, publishes with rename and checks the resulting contents. It reports conflict copies rather than overwriting. The native provider rechecks grant, deadline and persisted read/write permission throughout operations. Providers lacking safe rename support return failure. The sender waits for successful publication.
- Tests: `cargo test -p unify-core --test p2p_ecosystem --locked` passed 2 tests, including a 2,097,183-byte provider transfer through the existing TLS protocol, native completion correlation and revocation. Windows packaged launch and Android arm64/x86_64 build, debug APK installation, launch smoke passed at the same commit. Android was independently force-stopped and cold-launched into Available state.
- Actual Android API 37 emulator test: isolated synthetic Rust peer QR image pairing with matching SAS, explicit SAF selection of `/sdcard/Download/UnifySyncAcceptance`, then `sync`, `sync`, `sync-change`, `sync` returned Copied, Unchanged, ConflictCopy, Unchanged. Two 2,097,183-byte documents were present. Original SHA-256 `e4fc9d36ce58bb10a92f03a1fa03dc2c7cf9d97c2ba29c7e31022803e73345c9`; conflict SHA-256 `6ee24e317f535d11e376ed671d75cfe12e816606af70754e80cb553bac004da8`, matching the changed source. Stop receiving caused permission denial. No crash buffer entries. Temporary emulator peer, forwarding and synthetic public fixtures removed. This is an actual Android provider integration test against an isolated host runtime; full packaged Windows GUI and physical Android-to-Android tests remain pending.
- Latest package provenance: `AI/BUILD_INFO.json`, commit `3aa69b2692c6253f11a738b8e621a36826d0d64e`, ZIP SHA-256 `580f5dd640ff106814ddd90df782df0934f73b886c32d5c0e61f8bb03ebea9ab`, APK SHA-256 `c3d77f92cf16d30856ef70c156187c7f4f373284e712cf0d77dccc9c68b1d95c`.
- Continue with persistent media/album backup scheduling, complete sync jobs/revision reconciliation, actual M06 contacts and call/message offers, then real media subsystem. All original 24-module requirements still active. No remote publication performed.

## Communications, screen mirroring, audio and user-requested pause

- `64fe952`: per-peer contact query and native dial/message offers with separate Android READ_CONTACTS permission, explicit local offer approval, filtered telephone number format, pending request notification, Android and Windows UI. Core automated tests and both app builds passed. Native contact-provider/dialer/composer acceptance pending; a synthetic emulator contact named Unify Synthetic Contact remains available for testing.
- `4426730` / `37856e2`: consent-scoped realtime H.264 transport using pinned PeerRuntime TLS; MediaProjection/MediaCodec capture FGS, WebCodecs binary IPC viewer, controls, bounded frame queue, cancellation/disconnect cleanup. Synthetic actual encoded stream test decoded 20 frames (49,610 bytes) byte-for-byte. Windows package launch and Android build/install passed; intermittent ADB hang prevented native screen acceptance. Record source/receiver performance and orientation behavior during physical testing.
- `3016618` and follow-up: 48 kHz stereo PCM Windows WASAPI loopback source and Android AudioTrack receiver with buffer, volume and mute. Reverse mono AudioRecord capture, explicit Android microphone consent/foreground service and Windows in-app WebAudio playback. Core authenticated transport regression passed, Windows native/UI check and Android Kotlin build passed. Real audible playback, virtual microphone device and driver integration remain open.
- Current continuation scope: user requested pause after current audio/native work, current distribution and docs. Resume only when user requests it. Prefer actual device acceptance of screen/audio/contacts as documented, then continue all open 24-module feature, driver, security, extensibility and UI/settings requirements. No remote push/release performed. Latest artifact provenance is in `AI/BUILD_INFO.json`; exact launch verification recorded there. Read the current status and ledger, not historical phase pauses/checkpoints.

## Redesign, binary IPC, error diagnostics, clipboard auto-sync & MediaStore gallery checkpoints

- `f0a5b7e`: Added `apps/windows/src/lib/binaryIpc.ts` (`normalizeBinaryResponse`, `parseMediaPacketBatch`, `6/6` Node unit tests passing) fixing the `DataView` constructor error in `ScreenMirrorPanel.tsx` and `AudioStreamingPanel.tsx`. Added `UnifyMediaControl.executeRemoteDetailed(...)` & `getCurrentSessionInfo(...)`. Fixed `tools/test/smoke-android-app.ps1` `Start-Process` exit-code handling via `System.Diagnostics.Process`. Rebuilt Windows UI with graphite/indigo design system (`#101318`, `#151820`, `#1D222C`, `#818CF8`, `#F1F5F9`, `#69D6A3`), `lucide-react`, Dark/Light/System themes, global `RequestCenterDrawer`, and dedicated feature views. Added `UnifyTheme.kt` for Android.
- `22b1484` / `91c6e9e`: Added adaptive Android `NavigationBar`/`NavigationRail` (`>= 600dp`), `My ecosystem` header with live status dot, 3×2 Quick Actions grid, and removed technical IDs/ports/IPs from Android `HomeTab`.
- `f267353`: Preserved `redacted_context` for `PermissionRequired` and `OsRestricted` in `crates/unify-core/src/peer_runtime.rs`. Added Win32 `GetClipboardSequenceNumber()` IPC (`get_clipboard_sequence`) in `apps/windows/src-tauri/src/main.rs` and persistent **Auto-sync PC copies** toggle with loop/OTP suppression in `ClipboardView.tsx`.
- Current checkpoint: Wired `nativeCompleteActionWithReason` through `crates/unify-ffi/src/lib.rs`, `UnifyCoreBridge.kt`, and `UnifyPeerService.kt` so exact Android failure reasons (media, clipboard, ring, gallery) reach Windows. Added `READ_MEDIA_IMAGES` / `READ_MEDIA_VIDEO` / `READ_MEDIA_VISUAL_USER_SELECTED` permissions and real `MediaStore` full-library & album-bucket sharing (`shareMediaStore`, `listDeviceAlbums`, `hasMediaStorePermission`) in `UnifyGallery.kt` and `RemoteGalleryPanel.kt`. Recorded verified upstream reuse-first findings in `docs/adr/ADR-0005-reuse-first-drivers-and-media.md`.
- Next work: Physical Windows + Android phone/tablet LAN acceptance testing (screen mirroring, audio, MediaStore gallery, auto-sync clipboard, detailed remote media errors), automated incremental gallery backup scheduling, remaining Android dedicated screen extraction, and optional user-authorized Virtual Display Driver integration.

## Virtual Display Driver install, hardware capture, input/stylus & System Components checkpoint

- Verified machine environment: Windows 11 Home Build `26300` x64, i7-13620H, Intel UHD + NVIDIA RTX 4060 Laptop GPU, Secure Boot `True`, HVCI `Running: 2`, VBS `2`, Android SDK at `D:\AndroidStudio` (NDK `30.0.16248370`), Rust `1.101.0`, `ffmpeg` with `h264_nvenc`/`h264_qsv`/`h264_mf`/`libx264`.
- Installed owner-approved `VirtualDrivers/Virtual-Display-Driver 26.12.3` (`oem210.inf`, SHA-256 `9238068c6288e05445381e7bfb111d71e1a554d44f5f9293d5156d181c83c066`, SignPath Foundation UMDF2 IddCx, `RebootRequired=False`). Fixed UTF-16LE pipe bug in `apps/windows/src-tauri/src/virtual_display.rs`. Verified real `\\.\DISPLAY27` (`1920x1080 @ (1920,0)`), live `h264_nvenc` capture/decode (`91,252` bytes, exit `0`), and safe restore via `SetDisplayConfig(SDC_TOPOLOGY_INTERNAL)`.
- Staged and signature-verified `VirtualDrivers/Virtual-Audio-Driver 25.7.14` and `nefarius/ViGEmBus v1.22.0` under `AI/driver-staging/` (uninstalled pending separate owner approval).
- Implemented `display_capture.rs`, `system_components.rs`, `remote_input.rs` (`SendInput` + `CreateSyntheticPointerDevice(PT_PEN)`), `proximity_automation.rs` (event-driven rules + lock-only `LockWorkStation()`), `NativeAction::Input` in `unify-core`, JNI exports (`nativeSendPeerInput`, `nativeRequestExtendedDisplay`, `nativeTakeScreenPackets`), `UnifyDisplayViewerActivity.kt` (hardware `MediaCodec` + touch/stylus return), live Android stylus streaming, and upgraded `DisplayLayoutView.tsx`, `SettingsView.tsx`, `ControlView.tsx`, and `AutomationExtensionsView.tsx`.
- Verified `p2p_ecosystem` (2/2), `unify-desktop` unit tests (2/2), `pnpm build`, `binaryIpc` smoke, `build-android-ffi.ps1` (`arm64-v8a` + `x86_64`), and Android `assembleDebug` (29s).

## P0 desktop stability repair, complete Android redesign (`01`–`06`), and emulator screenshot verification

- **P0 Fix Verified**: Eliminated all recurring subprocesses (`powershell.exe` ×4, `where.exe`, repeated `ffmpeg.exe` probes) from `system_components.rs`, `virtual_display.rs`, and `display_capture.rs` using native Win32 APIs (`advapi32`, `user32`, `winmm`, `setupapi`, pure-Rust `PATH` lookup, `OnceLock` cached encoder probe with `CREATE_NO_WINDOW`), cached single-flight `SystemComponentsService`, `QueryDisplayConfig` pre-session topology snapshot/restore, React `inFlight` + `document.hidden` polling guards, and `kill_active_capture()` on exit.
- **30s Live Desktop Verification**: `0` `cmd.exe`/`powershell.exe`/`where.exe` spawns, `0` `Not Responding`, `37.2 MB` flat RAM, `0.33s` CPU, `0` orphans. `unify-desktop` unit tests **4/4 passed**.
- **Android Redesign Implemented & Visually Verified**: Modular `ui/redesign/` (`UnifyIcons.kt`, `UnifyComponents.kt`, `HomeScreen.kt`, `DevicesAndDetailScreen.kt`, `ActivityScreen.kt`, `ToolsScreen.kt`, `GalleryScreen.kt`, `RemoteControlScreen.kt`, `SettingsScreen.kt`, `UnifyRedesignApp.kt`) + `UnifyCameraStreamService.kt` matching exact concept mockup palette (`#101318`, `#151820`, `#1A1F28`, `#2B303B`, `#A5A6FA`, `#72D6AD`, `#F1F5F9`). Cold launched on `emulator-5554` (`Status: ok`, `3809 ms`, 0 crashes) and inspected rendered screenshots across all screens; fixed gesture-bar bottom inset, offline Control banner title, and slider styling.
- **Disk Hygiene**: Cleaned 1.6 GB of stale `%TEMP%\unify-dist-*` folders and updated `build-distribution.ps1` to auto-clean staging dirs.

## Final Verified Checkpoint (`7df4174` / `b0ca786`) — Ready for Physical Testing

- **Windows (`7df4174`):** Added Win32 DPAPI helper (`dpapi.rs`) wired into `Settings → Privacy`, scoped local plugin manifest loader (`plugins.rs`) wired into `ExtensionsView`, live transfer percentage/status pills in `FilesView.tsx`, persisted stylus pressure curve (`soft`/`balanced`/`firm`) wired into `PT_PEN` injection (`remote_input.rs` + `ControlView.tsx`), persistent automation/proximity JSON (`automation.json`) + `Dry run` action (`proximity_automation.rs` + `AutomationExtensionsView.tsx`), permanent P0 regression script `tools/test/smoke-windows-stability.ps1` wired into `build-distribution.ps1 -Verify`, and verified WHQL VB-CABLE Pack 46 guidance in `system_components.rs`.
- **Android (`7df4174` / `eebffca` / `32e9ffb` / `032d856`):** Added Gallery multi-select batch send + fullscreen photo preview, `WorkManager` incremental gallery backup (`UnifyGalleryBackupWorker.kt` with Wi-Fi-only, charging-only, `15m`/`1h`/`6h`/`24h`, dedup manifest, run history), persistent `Clipboard` (OTP suppression, copy, clear) and `Inbox` (search, open URL, copy, clear) history, clickable `UnifySettingsRow` toggle rows, Light-theme-aware `UnifyStatusBanner`, and neutral offline backup icon.
- **WHQL Virtual Mic Evaluation:** Downloaded & verified `VB-CABLE Driver Pack 46` (`v3.5.2.0`, `Microsoft Windows Hardware Compatibility Publisher`, SHA-256 `bc44e8974191a5a2427d6c979e2dab08dbb09925f3f435dfa2f0ba3e45b6eb90`, `signtool verify /pa /v`: 0 warnings/0 errors) into `AI/driver-staging/vbcable/` — **not bundled** (donationware forbids bundling) and **not installed** per owner choice.
- **Verified Packages (`AI/BUILD_INFO.json`, `AI/SHA256SUMS.txt`):**
  - `AI/unify-windows-x64-portable.zip` (SHA-256 `83fc1910645ff62cbc34cd1e4a96fad9f6ea0e529119a2c70f2a82a18cf6ad5b`): extracted `unify-desktop.exe` (`17,337,856` B) passed `smoke-windows-desktop.ps1` + 30s `smoke-windows-stability.ps1` (`34.8 MB` RAM flat, `0.14–0.23s` CPU, `443–445` handles, `NotResponding=0`, `ForbiddenChildren=0`, `FfmpegProbes=0`, `Orphans=0`).
  - `AI/Unify-Android.apk` (SHA-256 `47678e5989e8d8ff6a4aeef2d532b155be0648e7749d24afde95953f87a6030d`): compiled cleanly (`assembleDebug` + arm64/x86_64 FFI). Previous emulator verification on `032d856` passed `smoke-android-app.ps1` with 4 inspected screenshots; `C:` currently `1.68 GB` free (below AVD disk gate).
- **Automated Tests:** `unify-desktop` **8/8 passed** · `unify-core --test p2p_ecosystem` **2/2 passed** · core crates (`transfer`/`sync`/`input-session`/`automation`/`plugin-host`) **14/14 passed** · `pnpm build` **passed**.
- **Restart / Next Action:** Follow `docs/validation/PHYSICAL_DEVICE_TESTING.md` on physical Windows PC + phone + tablet. Remaining external items: user-initiated VB-CABLE install + reboot (or ViGEmBus approval), Media Foundation COM virtual camera DLL, NSIS/WiX installer tooling, production signing keys. No remote push or release publication performed.


