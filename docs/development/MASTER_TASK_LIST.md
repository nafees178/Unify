# Master Task List — Active Remaining Work

Earlier foundational and contract tasks remain recorded in Git history. Current open groups are sourced from the requirements ledger.

## M01 — File sharing

Implemented: Authenticated bounded chunk staging, final SHA-256 verification, keep-both, history, native pickers and received-file actions.

- [ ] `M01-R01` Manual accept/reject
- [ ] `M01-R02` persistent byte-offset resume
- [ ] `M01-R03` interrupted recovery
- [ ] `M01-R04` cancel/retry
- [ ] `M01-R05` directory and multi-recipient transfer
- [ ] `M01-R06` drag/drop
- [ ] `M01-R07` receive location
- [ ] `M01-R08` speed/ETA
- [ ] `M01-R09` bandwidth caps
- [ ] `M01-R10` large-file/concurrent tests
- [ ] `M01-R11` native share and notification refinement

## M02 — Extended display

Implemented: VDD 26.12.3 installed (Secure Boot + HVCI ON), UTF-16LE `MTTVirtualDisplayPipe` adapter, exact `QueryDisplayConfig` topology snapshot/restore, live RTX 4060 `h264_nvenc` capture/decode, fullscreen Android `MediaCodec` viewer (`UnifyDisplayViewerActivity.kt`) with touch/stylus return.

- [x] `M02-R01` Functional virtual monitor lifecycle (verified `\\.\DISPLAY27`, restore checked)
- [x] `M02-R02` display modes, orientation, refresh, frame acquisition/encoding (verified `h264_nvenc` 1080p capture/decode)
- [ ] `M02-R03` physical tablet receiver rendering and touch/pen acceptance
- [x] `M02-R04` reused upstream MIT SignPath-signed `MttVDD 26.12.3` (no custom WDK build needed per ADR-0005)
- [x] `M02-R05` driver package & reproducible install/uninstall scripts (`tools/drivers/`)
- [ ] `M02-R06` production WHQL (optional) & physical hardware acceptance

## M03 — Universal clipboard

Implemented: Targeted native Windows/Android foreground text application, app-level Win32 `GetClipboardSequenceNumber()` auto-sync across views/minimization, OTP filtering, per-peer grant, and Private Pause.

- [ ] `M03-R01` Android actionable background queue
- [x] `M03-R02` Windows automatic monitoring (`App.tsx`)
- [ ] `M03-R03` direction, image/RTF support, and independent app paste tests

## M04 — Universal input and layout

Implemented: Geometry, adjacency, persisted layout editor, and authenticated `PeerRuntime` `NativeAction::Input` lease integration.

- [x] `M04-R01` PeerRuntime input integration (`NativeAction::Input`, `"input"` permission)
- [x] `M04-R02` interactive layout (`DisplayLayoutView.tsx` persisted drag editor)
- [ ] `M04-R03` pointer/keyboard cross-edge handoff
- [ ] `M04-R04` physical lock/disconnect/emergency stop verification and OS limits

## M05 — Notifications

Implemented: Authenticated opt-in forwarding, allowlist, update/dismissal records, filtering and in-app list.

- [ ] `M05-R01` Native Windows installer identity/toasts
- [ ] `M05-R02` RemoteInput replies
- [ ] `M05-R03` grouping/history/retention refinement
- [ ] `M05-R04` physical notification verification

## M06 — Communications

Implemented: Live contact query with Android READ_CONTACTS and per-peer grant; paged search; explicit dial/composer pending offer and Android notification; Windows/Android UI.

- [ ] `M06-R01` Native contact-provider and dial/composer acceptance
- [ ] `M06-R02` durable encrypted cache/sync/removal
- [ ] `M06-R03` supported incoming call alerts and replies
- [ ] `M06-R04` permitted history
- [ ] `M06-R05` HFP cellular audio and role/API restrictions investigation

## M07 — Gallery

Implemented: Authorized remote thumbnail catalog, filter/page search, one-shot original download, cross-page selection and persisted peer document grants with restart/revocation checks.

- [x] `M07-R01` Multiple named albums with provider permission (`MediaStore` + `gallery_scopes`)
- [x] `M07-R02` date organization (`GalleryScreen.kt` grouped by Today / Yesterday / Date)
- [x] `M07-R03` video thumbnails (`loadThumbnail` + duration badge)
- [ ] `M07-R04` full-quality preview/video (fullscreen photo preview added; inline video playback pending)
- [ ] `M07-R05` durable cache
- [x] `M07-R06` incremental/scheduled backup (`UnifyGalleryBackupWorker.kt`: `WorkManager`, Wi-Fi/charging/interval/dedup/history)
- [ ] `M07-R07` actual restart selection test

## M08 — Screen mirroring

Implemented: MediaProjection, foreground consent/service, MediaCodec AVC, authenticated stream, WebCodecs canvas, quality settings, Stop, fullscreen, congestion downshift.

- [ ] `M08-R01` Actual packaged Android capture and Windows rendering
- [ ] `M08-R02` dynamic orientation/resize, adaptive quality tuning, latency/jitter and resource metrics, Android viewer
- [ ] `M08-R03` protected-content test

## M09 — Folder sync

Implemented: Non-destructive authenticated compare/copy, Windows folder plus Android SAF destination, persisted selected source/destination, deterministic conflicts, progress.

- [ ] `M09-R01` Persistent full jobs/manifests
- [ ] `M09-R02` automatic schedules and watchers
- [ ] `M09-R03` offline reconciliation
- [ ] `M09-R04` causal bidirectional edits/deletion policies
- [ ] `M09-R05` history/restore, exclusions, metered and bandwidth limits, interruption/retry
- [ ] `M09-R06` actual packaged Windows UI and Android-to-Android hardware

## M10 — Continuity camera

Implemented: `android_camera` session type in `PeerRuntime`, `UnifyCameraStreamService.kt` (Camera2 → MediaCodec AVC foreground service), Windows Continuity Camera viewer, and SetupAPI camera detection in `System Components`.

- [x] `M10-R01` Camera2 capture service (front/rear toggle & consent FGS)
- [ ] `M10-R02` Media Foundation virtual camera COM DLL, registration, reference app & hardware tests

## M11 — Wireless microphone

Implemented: Explicit Android RECORD_AUDIO permission/foreground microphone capture, PCM mono transport, Windows in-app audio receiver and gain/mute.

- [ ] `M11-R01` Actual mic capture/playback and latency tests
- [ ] `M11-R02` codec/processing/output improvements
- [x] `M11-R03` WHQL-signed `VB-CABLE Pack 46 (v3.5.2.0)` verified & staged (donationware, not bundled/installed per owner choice); native `waveInGetDevCapsW` detection of `CABLE Output`

## M12 — Audio streaming

Implemented: WASAPI shared-mode default-render-endpoint capture, fixed 48 kHz stereo signed 16-bit PCM, Android AudioTrack receiver, foreground consent, gain/mute/buffer/Stop.

- [ ] `M12-R01` Actual loopback audio playback on physical phones and latency/jitter tests
- [ ] `M12-R02` compressed codec (Opus), output selection, reconnect/quality/latency tuning
- [ ] `M12-R03` source-initiated push option

## M13 — Handoff

Implemented: Authenticated expiring URL offers with Open/Decline and native handling.

- [ ] `M13-R01` Document handoff, browser share, history, supported continuity integrations

## M14 — Remote controller

Implemented: Legacy native controller and contracts.

- [ ] `M14-R01` Migrate to PeerRuntime, touchpad/keyboard/scroll/drag/presentation, custom profiles, authorized visible leases, emergency stop, gamepad driver/test

## M15 — Media controls

Implemented: Authenticated target-specific native media and volume commands.

- [ ] `M15-R01` GSMTC/MediaSession selection and metadata/artwork, supported seeking, physical playback and source identity tests

## M16 — Device health

Implemented: Native battery/charging/storage, heartbeat RTT, stale state, per-peer automatic sharing.

- [ ] `M16-R01` Low-battery alerts/history, richer connection metrics, real automation trigger, physical tests

## M17 — Find Device

Implemented: Targeted ring/Stop, timeout and native execution result, Android vibration and Windows alert.

- [ ] `M17-R01` Physical audible playback, vibration/volume, timeout and emergency Stop acceptance

## M18 — Proximity lock

Implemented: Warning/debounce/cooldown lock-only contract, live `PeerEvent` presence monitor and Win32 `LockWorkStation()` adapter (`proximity_automation.rs`).

- [x] `M18-R01` Supported presence feed, debounce/cooldown, warnings/lock integration
- [x] `M18-R02` strict lock-only policy (no auto-unlock)

## M19 — Document scanner

Implemented: Image-to-multipage PDF helper and picker UI; some legacy transfer references.

- [ ] `M19-R01` CameraX preview, edge detection/crop/perspective, compression/OCR, authenticated direct send and manual verification

## M20 — Personal inbox

Implemented: Durable bidirectional SQLite text notes over authenticated runtime.

- [ ] `M20-R01` Attachments, offline queue/delivery states, reminders, expiry cleanup, search and recipient-specific UI refinement

## M21 — Hotspot continuity

Implemented: OS-guided hotspot settings.

- [ ] `M21-R01` Network change handling, metered policies, supported tethering guidance and physical carrier/OEM validation

## M22 — Stylus

Implemented: Pressure/tilt normalized samples and Android stylus surface.

- [ ] `M22-R01` Authenticated pen transport, hover/eraser/calibration, Windows pen integration, latency/lease and physical testing

## M23 — Plugin SDK

Implemented: Manifest/scope/lifecycle contracts and in-process tests.

- [ ] `M23-R01` Isolated WASM/process runtime, resource limits and sandbox, event routing, management and SDK examples

## M24 — Automation

Implemented: DAG validation, dry-run templates and execution contracts.

- [ ] `M24-R01` Real module events/actions, schedules, conditions/branches, retries/cooldown/cancel/history/offline policies, consent and isolation

## Cross-cutting

- [ ] OS-backed identity and database protection, secure migration, privacy/security audit.
- [ ] Full persistent settings and cohesive Windows, phone and tablet UI/UX.
- [ ] Installer registration, package signing, native driver build/sign/certification and release checks.
- [ ] Actual packaged GUI and emulator/physical LAN, lifecycle, performance and regression evidence.
- [ ] Full original specification and settings audit.
