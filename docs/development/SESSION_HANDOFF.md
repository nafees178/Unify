# Unify — Session Handoff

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
