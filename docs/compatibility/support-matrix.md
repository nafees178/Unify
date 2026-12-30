# Unify Support & Compatibility Matrix

Honest status of every module per `docs/architecture/Unify-Master-Implementation-Plan.md`.
No gated, hardware-dependent, or driver-signed feature is advertised as shipping.

| Module | Name | Status | Implemented in Repo | Remaining Gate |
|---|---|---|---|---|
| M01 | File sharing | Available | Staged chunk writer, SHA-256 commit, traversal/reserved-name guard, live CLI transfer | Android SAF picker + Tauri drag-drop wiring |
| M02 | Extended display | Experimental | Quality profile, congestion adapt, broker CMake skeleton, signing gate doc | Signed `IddCx` UMDF driver (WHCP/HLK/HVCI) |
| M03 | Universal clipboard | Available | Dedup, private pause, OTP/key filter, UI views | Windows listener + Android foreground share |
| M04 | Universal input | Conditional | Input lease & coordinate clamp | SP09 HID role feasibility & consent UX |
| M05 | Notifications | Permission required | Capability gate & schema | Android `NotificationListenerService` opt-in |
| M06 | Calls, messages, contacts | Conditional | Policy-gated sub-capability defaults | Native dialer/compose + HFP/Play role gates |
| M07 | Gallery backup | Conditional | Exact-hash dedup one-way backup planner | MediaStore/SAF enumeration |
| M08 | Android mirror | Experimental | Media session state machine & disconnect stop | MediaProjection FGS + native WebRTC |
| M09 | Folder sync | Conditional | Non-destructive one-way diff & causal revision vectors | Filesystem watcher & conflict UI |
| M10 | Continuity camera | Conditional | Media session contract | SP07 `MFCreateVirtualCamera` & CameraX |
| M11 | Wireless microphone | Conditional | Media session contract | SP08 signed `SysVAD` virtual audio driver |
| M12 | Audio streaming | Conditional | Media session contract | WASAPI loopback & WebRTC Opus |
| M13 | Universal handoff | Available | Safe URL scheme validator (`http`/`https`) & expiry | Native share/URI launch |
| M14 | Wireless controller | Conditional | Typed `ControllerCommand` & `PresentationAction` | `SendInput` unlocked-desktop adapter |
| M15 | Media controls | Conditional | `NowPlayingState` action gating | GSMTC / `MediaSessionManager` adapter |
| M16 | Device health | Available | Staleness & low-battery alert rules | OS battery/storage probes |
| M17 | Find my device | Conditional | `RingRateLimiter` (15s cooldown, 60s max) | Audio/vibrate notification handler |
| M18 | Proximity PC lock | Conditional | Debounce/warning/cooldown lock-only rule | `LockWorkStation` interactive adapter |
| M19 | Document scanner | Conditional | `ScanBundle` validation & page limits | CameraX + OpenCV + PdfDocument |
| M20 | Personal inbox | Available | Dedup, expiry, cap, live CLI ACK, persisted UI | SQLite outbox sync across peers |
| M21 | Hotspot continuity | Conditional | Capability gate | Guided OS hotspot settings flow |
| M22 | Stylus bridge | Conditional | Clamped normalized stylus sample & pressure/tilt | SP09 synthetic pointer app compatibility |
| M23 | Plugin SDK | Disabled | Manifest validator & least-privilege subset check | WASI/worker sandbox runtime |
| M24 | Automation | Disabled | DAG cycle validator, dry-run, 4 built-in templates | Durable execution scheduler |
