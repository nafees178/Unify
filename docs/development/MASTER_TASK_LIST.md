# Master Task List

Derived from `docs/architecture/Unify-Master-Implementation-Plan.md` and `Unify-Product-Specification.md`.

## R0 — Foundation
- [x] `F01` Repository structure & governance (`LICENSE` AGPL-3.0-or-later, `SECURITY.md`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`)
- [x] `F02` Toolchain verification (Rust 1.101, JDK 17, MSVC 2022, Android SDK/NDK `D:\AndroidStudio`, Node/pnpm)
- [x] `F03` 18-crate Rust workspace, CI workflow, ADR-0001
- [x] `F06` Protobuf v1 wire schema (`protocol/schemas/unify_v1.proto`) & framing limits (`MAX_FRAME_BYTES = 1 MiB`)
- [x] `F07` `unify-core` orchestrator, EventBus, 24-module capability catalog
- [x] `F08` SQLite v1 migrations (`migrations/0001_initial.sql`, WAL, FK, revocation)
- [x] `F09` `unify-ffi` Android cross-compile (`arm64-v8a` & `x86_64`) via `tools/build/build-android-ffi.ps1`

## R1 — Trust, Pairing, Discovery, Authorization
- [x] `F11` Android `NsdManager` `_unify._tcp.` discovery + manual IP fallback + QR invite JSON schema
- [x] `F12` Mutual TLS 1.3 `PinStore`, session resumption disabled (ADR-0002), `PairHello → PairCommit` handshake
- [x] `F13` Trust pin persistence & revocation epoch increment
- [x] `F14` Negative pairing & unpinned/revoked peer tests
- [x] `F18` Four-gate default-deny authorization (`unify-authz`)

## R2 — Core Ecosystem (M01, M03, M16, M20, M05)
- [x] `M01-T01..T03` Disk-backed chunked transfer, SHA-256 verify, path traversal & reserved-name guard, collision policy
- [x] `M01-LIVE` Live TLS 1.3 transfer via `unify-cli`, `unify-win-agent --host`, and Android SAF picker (`nativeSendFile`)
- [ ] `M01-T04..T05` Multi-recipient queue UI, remote folder browsing, persistent chunk resume DB
- [x] `M03-T01..T04` `ClipboardGuard` (dedup, private pause, OTP filter) + live Android paste/send + Windows UI
- [x] `M05-T01` Opt-in Android `NotificationListenerService` with OTP/ongoing/secret filtering & Settings deep-link
- [ ] `M05-T02..T03` Live NLS → TLS forwarding, Windows native toast, `RemoteInput` reply actions
- [x] `M16-T01..T03` `HealthStatus`, staleness, low-battery alert, live Android `BatteryManager` → PC TLS send
- [x] `M20-T01..T02` `InboxDedup`, expiry, live TLS send/ACK, locally persisted Windows Inbox UI

## R3 — Ecosystem Expansion (M07, M09, M13, M14, M15, M17, M19)
- [x] `M07-CORE` Exact-hash dedup one-way gallery backup planner (`plan_gallery_backup`)
- [x] `M09-CORE` Non-destructive one-way sync diff (`plan_one_way_copy`) & causal `RevisionVector`
- [x] `M13-LIVE` Safe URL scheme validator (`http`/`https`), expiry, live Android → PC `nativeSendHandoffUrl`
- [x] `M14-CORE` Typed `ControllerCommand` & `PresentationAction` enums
- [x] `M15-CORE` `NowPlayingState` action gating
- [x] `M17-LIVE` `RingRateLimiter` (15s cooldown, 60s max), live Android → PC `nativeSendRing`
- [x] `M19-CORE` `ScanBundle` validator & page limits
- [ ] `M07/M09/M14/M15/M19-LIVE` Native MediaStore/FS watcher/SendInput/GSMTC/CameraX adapters

## R4–R6 — Display, Media, Comms, Input, Automation, Plugins
- [x] `M02-GATE` `media-broker` C++20 CMake skeleton, `IddCx` WHCP/HLK/HVCI signing gate doc, `QualityProfile` adaptation
- [ ] `M02/M08/M10/M11/M12-HW` Signed drivers, `MFCreateVirtualCamera`, native `libwebrtc` (blocked on WDK/signing/hardware)
- [x] `M06-GATE` Policy-gated sub-capability defaults (native dialer/compose first; SMS/call log/HFP gated)
- [x] `M18-CORE` `ProximityLockRule` debounce/warning/cooldown + Win32 `LockWorkStation` adapter
- [x] `M22-CORE` Normalized clamped `StylusSample`
- [x] `M23-CORE` `PluginManifest` validation & least-privilege `authorize_scope`
- [x] `M24-CORE` DAG cycle validator, `dry_run_workflow`, 4 built-in templates, Windows UI dry-run panel
