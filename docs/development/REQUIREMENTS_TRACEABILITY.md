# Requirements Traceability (LEVEL 0–7)

Honest per-requirement traceability mapped from `Unify-Product-Specification.md` and `Unify-Master-Implementation-Plan.md`.
Maturity levels:
- `L0` Not started
- `L1` Data structures / interfaces / design
- `L2` Actual service implementation
- `L3` Native platform integration
- `L4` UI + protocol + service integrated end-to-end
- `L5` Automated functional verification
- `L6` Physical-device verification
- `L7` Production-ready packaging & documentation

Distribution target: **GitHub Releases only** (no Google Play / Microsoft Store dependency).

## Core Platform, Security & Distribution

| Req ID | Requirement | Level | Source Files | Tests / Evidence | Outstanding / Blocker |
|---|---|---|---|---|---|
| CORE-ID-01 | Persistent local device identity (SHA-256 SPKI PeerId) | L5 | `crates/unify-identity/src/lib.rs`, `crates/unify-core/src/lib.rs` | `identity_persists_and_single_use_invite_rejects_replay_and_expiry` | OS keystore/DPAPI wrapping pending |
| CORE-TLS-01 | Mutual TLS 1.3 with pin enforcement & no session resumption (`ADR-0002`) | L5 | `crates/unify-transport/src/lib.rs` | `mutual_tls13_accepts_pinned_and_rejects_unpinned_or_revoked` | `HARDWARE_VALIDATION_PENDING` (L6 multi-device) |
| CORE-PAIR-01 | Single-use expiring `InviteRegistry` + `PairHello..Commit` handshake | L5 | `crates/unify-identity/src/lib.rs`, `crates/unify-transport/src/pairing.rs`, `crates/unify-win-agent/src/main.rs` | `three_peer_offline_pairing_handshake`, `invite_registry_enforces_single_use_expiry_and_revocation` | QR visual scanner UI on Android pending |
| CORE-DB-01 | Persistent SQLite WAL DB (`0001_initial.sql`) on Windows & Android | L5 | `crates/unify-db/src/lib.rs`, `crates/unify-ffi/src/lib.rs`, `apps/android/app/.../MainActivity.kt` | `migration_and_revocation_invariants`, `persistent_sqlite_survives_reopen` | Android device reopen test pending (L6) |
| CORE-AUTHZ-01 | Default-deny 4-gate authorization & revocation epoch bump | L5 | `crates/unify-authz/src/lib.rs`, `crates/unify-db/src/lib.rs` | `four_gate_authorization_denies_by_default` | Full per-scope UI grant editor pending |
| CORE-WIN-01 | Tauri 2 desktop binary + tray + allowlisted IPC + agent lifecycle | L4 | `apps/windows/src-tauri/src/main.rs`, `apps/windows/src/App.tsx`, `useUnifyAgent.ts` | `cargo build` (`unify-desktop.exe`), `pnpm build` | NSIS installer signing & L6 testing |
| CORE-AND-01 | Android Compose app + `libunify_ffi.so` (`arm64-v8a` & `x86_64`) + NSD | L4 | `apps/android/app/...`, `apps/android/core-bridge/...`, `tools/build/build-android-ffi.ps1` | `assembleDebug` (`BUILD SUCCESSFUL`) | Release keystore signing & L6 testing |
| CORE-REL-01 | GitHub Releases workflow, checksums & update checker | L5 | `.github/workflows/release.yml`, `tools/release/check-update.ps1`, `docs/validation/WINDOWS_AND_ANDROID_INSTALL.md` | Workflow committed; dry-run pending tag | Release signing credentials (`EXTERNAL_CERTIFICATION_PENDING`) |

## Modules (M01–M24)

| Module / ID | Feature | Level | Source Files | Tests / Evidence | Outstanding / Blocker |
|---|---|---|---|---|---|
| M01 | Universal File Sharing (chunked SHA-256 staging, SAF picker, TLS host) | L5 | `crates/unify-transfer/src/{lib,staging}.rs`, `crates/unify-ffi/src/lib.rs`, `MainActivity.kt`, `unify-win-agent` | `staged_chunk_resume_and_commit`, live 300 KiB CLI SHA-256 verified | Multi-GB stress test, resume UI, drag-and-drop shell integration, L6 |
| M02 | Extended Display (`IddCx` driver source, INF, IPC header) | L1 | `native/windows/iddcx-driver/{unify_iddcx.inf,include/frame_ipc.hpp,src/driver.cpp}` | Source & INF present | `BUILD_DEPENDENCY_PENDING` (WDK), `EXTERNAL_CERTIFICATION_PENDING` (WHCP/EV), `libwebrtc` |
| M03 | Universal Clipboard (dedup, private pause, OTP filter, Win32 Unicode write) | L4 | `crates/unify-features/src/lib.rs`, `crates/unify-win-agent/src/win_native.rs`, `native/windows/adapters/src/clipboard_win.cpp`, `MainActivity.kt`, `App.tsx` | `clipboard_dedup_private_mode_and_otp_filter`, `unify_win_adapters.lib` built | Add live `AddClipboardFormatListener` outbound loop; image/RTF formats |
| M04 | Universal Mouse & Keyboard (layout geometry, edge handoff, lease) | L2 | `crates/unify-input-session/src/lib.rs`, `native/windows/adapters/src/win_adapters.cpp` | `edge_handoff_detects_right_adjacent_tablet` | `PLATFORM_RESTRICTED` (system-wide Android input without HID/OS support) |
| M05 | Notification Center (`NotificationListenerService`, opt-in toggle, OTP filter, WinRT Toast) | L4 | `UnifyNotificationListener.kt`, `MainActivity.kt`, `crates/unify-ffi/src/lib.rs`, `crates/unify-win-agent/src/win_native.rs` | `escape_xml_neutralizes_tags_and_quotes`, APK built, WinRT Toast wired | Per-app allowlist UI & L6 real notification verification |
| M06 | Calls, Messages & Contacts (native dialer/SMS compose intents) | L3 | `UnifyComms.kt`, `crates/unify-features/src/r5.rs`, `MainActivity.kt` | `m06_defaults_disable_restricted_call_audio_and_sms` | `PLATFORM_RESTRICTED` (Windows HFP cellular audio / restricted SMS/CallLog roles) |
| M07 | Gallery (`MediaStore` reader + runtime permission + backup planner) | L3 | `UnifyGallery.kt`, `crates/unify-features/src/r3.rs`, `MainActivity.kt` | `gallery_backup_filters_album_size_and_duplicates`, APK built | Remote thumbnail/album browser & live backup worker upload |
| M08 | Screen Mirroring (codec negotiation & signaling model) | L1 | `crates/unify-media-session/src/lib.rs`, `native/windows/media-broker/` | `codec_negotiation_prefers_h264_then_vp8`, `unify_media_broker.lib` built | `BUILD_DEPENDENCY_PENDING` (`libwebrtc`), Android `MediaProjection` live streamer |
| M09 | Folder Synchronization (SHA-256 `scan_directory` + `execute_one_way_sync`, conflict vectors, Win32 watcher) | L5 | `crates/unify-sync/src/lib.rs`, `native/windows/adapters/src/fs_watcher.cpp`, `UnifySyncWorker.kt` | `one_way_copy_is_non_destructive_and_incremental`, `causal_revision_conflict_detection`, `one_way_sync_copies_changes_and_preserves_target_files` | Wire watcher events into cross-device TLS sync job runner |
| M10 | Continuity Camera (`MFCreateVirtualCamera` C++ source) | L2 | `native/windows/virtual-camera/virtual_camera.cpp` | `unify_virtual_camera.lib` built (Release x64) | Android CameraX streamer, `libwebrtc`, third-party meeting app validation (L6) |
| M11 | Wireless Microphone (`AudioRecord` UI + `PcmRingBuffer`) | L3 | `UnifyMicCapture.kt`, `MainActivity.kt`, `native/windows/media-broker/` | APK built with runtime `RECORD_AUDIO` consent | Authenticated audio transport + `SysVAD` virtual mic driver (`EXTERNAL_CERTIFICATION_PENDING`) |
| M12 | Universal Audio Streaming (`AudioTrack` helper) | L2 | `UnifyAudioPlayback.kt`, `native/windows/media-broker/` | Compile verified | WASAPI loopback capture + live streaming transport |
| M13 | Universal Handoff (`https`/`http` allowlist, TLS send/receive, Android UI) | L4 | `crates/unify-features/src/lib.rs`, `crates/unify-ffi/src/lib.rs`, `MainActivity.kt` | `handoff_url_allowlist`, `handoff_validation_and_media_gating` | Windows confirmed browser-open toast/dialog |
| M14 | Remote Controller (`InputCommand` TLS proto, Android touchpad drag surface + D-pad + clicks/slides, Win32 `SendInput`) | L4 | `protocol/schemas/unify_v1.proto`, `crates/unify-ffi/src/lib.rs`, `crates/unify-win-agent/src/{main,win_native}.rs`, `MainActivity.kt` | `cargo test --workspace`, `build-android-ffi.ps1`, `assembleDebug`, `unify-win-agent` release | Virtual gamepad driver (`VHF` / `ViGEm`) + L6 |
| M15 | Media Controls (`MediaCommand` TLS proto, Android local+remote keys, Win32 `SendInput`) | L4 | `protocol/schemas/unify_v1.proto`, `crates/unify-ffi/src/lib.rs`, `crates/unify-win-agent/src/{main,win_native}.rs`, `UnifyMediaControl.kt`, `MainActivity.kt` | `cargo test --workspace`, `build-android-ffi.ps1`, `assembleDebug`, `unify-win-agent` release | Windows GSMTC metadata/artwork readout + L6 |
| M16 | Device Health (battery snapshot JNI, staleness & low-battery rules) | L4 | `crates/unify-features/src/lib.rs`, `crates/unify-ffi/src/lib.rs`, `MainActivity.kt` | `health_staleness_and_low_battery_alert` | Dashboard live display + history chart |
| M17 | Find My Device (rate limiter, ring request JNI, local alarm/vibrator + Win32 chime) | L4 | `crates/unify-features/src/r3.rs`, `crates/unify-win-agent/src/win_native.rs`, `UnifyAlarm.kt`, `MainActivity.kt` | `ring_cooldown_and_duration_clamping`, APK built | Add continuous timed Windows alert UI cancellation |
| M18 | Proximity Lock (debounce/warning/lock-only state machine) | L2 | `crates/unify-features/src/r5.rs`, `native/windows/adapters/src/win_adapters.cpp` | `proximity_lock_debounces_warns_and_never_triggers_when_disabled` | Live RSSI/presence feed wired to `LockWorkStation` |
| M19 | Document Scanner (multi-page PDF + camera-to-PDF capture + transfer send) | L4 | `UnifyScanner.kt`, `crates/unify-features/src/r3.rs`, `MainActivity.kt` | `scan_bundle_limits`, APK built | CameraX live preview + OpenCV edge detection/deskew |
| M20 | Personal Inbox (persistent SQLite on Windows & Android + TLS `NoteSend/Ack`) | L5 | `crates/unify-db/src/lib.rs`, `crates/unify-ffi/src/lib.rs`, `unify-win-agent`, `MainActivity.kt`, `App.tsx` | `inbox_dedup_and_expiry`, `persistent_sqlite_survives_reopen` | Attachments & expiry cleanup worker |
| M21 | Hotspot Continuity (guided OS tethering settings shortcut) | L3 | `UnifyHotspot.kt`, `MainActivity.kt` | APK built | Metered-network auto-pause & reconnect detection |
| M22 | Stylus Bridge (`UnifyStylusPad` pressure/tilt/eraser UI) | L3 | `UnifyStylusView.kt`, `crates/unify-features/src/r5.rs`, `MainActivity.kt` | `stylus_sample_clamps_coordinates`, APK built | Low-latency UDP/TLS pen transport & Windows Ink injection |
| M23 | Plugin SDK (`PluginHost` runtime: lifecycle, scope enforcement, revocation, panic isolation) | L5 | `crates/unify-plugin-host/src/lib.rs` | `plugin_cannot_escalate_beyond_core_grants`, `plugin_host_enforces_lifecycle_revocation_and_isolation` | Out-of-process WASM/IPC sandbox & extension management UI |
| M24 | Automation Engine (`WorkflowExecutor` dedup, cooldown, consent halt) | L4 | `crates/unify-automation/src/lib.rs`, `App.tsx` | `dag_validator_rejects_cycles`, `all_builtin_templates_validate_and_dry_run`, `executor_dedups_enforces_cooldown_and_halts_for_consent` | Connect live core `EventBus` events to executor + SQLite execution log |
