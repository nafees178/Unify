# Implementation Status

Status vocabulary: `NOT_STARTED`, `IN_PROGRESS`, `IMPLEMENTED`, `TESTED`, `VERIFIED`, `BLOCKED`, `PLATFORM_RESTRICTED`.

| Module | Name | Status | Evidence / Notes |
|---|---|---|---|
| Foundation | Core, Protobuf, SQLite, mTLS 1.3, Pairing, Authz | TESTED | All 18 crates pass `cargo test --workspace`; revocation bypass fixed (ADR-0002) |
| M01 | Universal file sharing | TESTED | Live TCP/TLS 1.3 300 KiB transfer verified SHA-256 byte-for-byte; Android SAF picker wired |
| M02 | Extended display | BLOCKED | `media-broker` skeleton & `SIGNING-GATE.md` complete; true virtual monitor requires signed `IddCx` WHCP/HLK driver |
| M03 | Universal clipboard | TESTED | Core guard tested; Android foreground paste/send & Windows UI implemented |
| M04 | Universal mouse & keyboard | PLATFORM_RESTRICTED | HID peripheral role unverified on Windows→Android; lease contract implemented |
| M05 | Unified notification center | IMPLEMENTED | Opt-in Android `NotificationListenerService` + OTP/secret filter + Settings deep-link built into APK; live forwarding next |
| M06 | Calls, messages & contacts | PLATFORM_RESTRICTED | Sub-capability policy defaults implemented; full SMS/call log/HFP gated by Play policy & Windows HF API |
| M07 | Gallery & photo sync | TESTED | Exact-hash dedup one-way planner unit tested; MediaStore/SAF adapter pending |
| M08 | Android screen mirroring | BLOCKED | Session lifecycle tested; requires `MediaProjection` FGS + native `libwebrtc` |
| M09 | Folder sync | TESTED | Non-destructive one-way diff & causal `RevisionVector` tested; FS watcher pending |
| M10 | Continuity camera | BLOCKED | Requires SP07 `MFCreateVirtualCamera` & CameraX |
| M11 | Wireless microphone | BLOCKED | Requires SP08 signed `SysVAD` virtual audio driver |
| M12 | Audio streaming | BLOCKED | Requires WASAPI loopback & WebRTC Opus |
| M13 | Universal handoff | TESTED | Safe URL validator tested; live Android → PC `nativeSendHandoffUrl` compiled into APK |
| M14 | Controller/touchpad/presentation | IMPLEMENTED | Typed commands & presentation actions; Win32 `SendInput` adapter pending |
| M15 | Universal media controls | IMPLEMENTED | `NowPlayingState` action gating; GSMTC/`MediaSessionManager` pending |
| M16 | Device health monitoring | TESTED | Staleness/alert rules tested; live Android `BatteryManager` → PC TLS send compiled into APK |
| M17 | Find my device | TESTED | `RingRateLimiter` tested; live Android → PC `nativeSendRing` compiled into APK |
| M18 | Proximity PC lock | TESTED | Debounce/warning/cooldown rule tested; Win32 `LockWorkStation` adapter written |
| M19 | Document scanner | IMPLEMENTED | `ScanBundle` validator tested; CameraX + OpenCV + PdfDocument pending |
| M20 | Personal inbox / notes | TESTED | Dedup/expiry tested; live TLS send/ACK & locally persisted Windows UI |
| M21 | Hotspot continuity | PLATFORM_RESTRICTED | OS settings guidance planned; no silent tether/credential access |
| M22 | Stylus bridge | TESTED | Clamped normalized `StylusSample` tested; SP09 pressure/tilt hardware test pending |
| M23 | Plugin SDK | TESTED | Manifest validation & least-privilege `authorize_scope` tested; sandbox runtime pending |
| M24 | Cross-device automation | TESTED | DAG cycle validator, dry-run, 4 templates tested; Windows UI dry-run wired |
