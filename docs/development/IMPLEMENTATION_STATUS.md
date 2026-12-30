# Implementation Status (Maturity Levels 0–7)

Distribution model: **GitHub Releases only** (no Google Play Store or Microsoft Store publication requirement).

Maturity levels:
- `L0`: Not started
- `L1`: Data structures, interfaces, or design implemented
- `L2`: Actual service implementation
- `L3`: Native platform integration
- `L4`: UI, protocol, and service integrated end-to-end
- `L5`: Automated functional verification
- `L6`: Physical-device verification
- `L7`: Production-ready packaging and documentation

| Module | Name | Maturity | Evidence | Outstanding Work |
|---|---|---|---|---|
| Foundation | Identity, SQLite, mTLS 1.3, Pairing, Authz | **L5** | Persistent identity + SQLite WAL + restart test + TLS revocation test (ADR-0002) + single-use `InviteRegistry` | Physical multi-device LAN test (L6) |
| M01 | Universal file sharing | **L5** (core/CLI) / **L4** (Android) | Live TCP/TLS 1.3 multi-chunk SHA-256 transfer verified; Android SAF picker wired | Multi-recipient queue UI, remote folder browsing, multi-GB physical test (L6) |
| M02 | Extended display | **L1** (driver/broker) / **L2** (quality/signaling) | `unify_iddcx.inf`, `frame_ipc.hpp`, `driver.cpp`, `QualityProfile`, `WebRtcSignal` | WDK compilation, `libwebrtc` binary, frame encoder/decoder, WHCP signing |
| M03 | Universal clipboard | **L4** | Android foreground paste/send + Private Pause + Windows UI + OTP filter | Windows `AddClipboardFormatListener`, image/HTML formats, shared history DB |
| M04 | Universal mouse & keyboard | **L2** (layout/leases) | `LayoutRect`, `find_edge_handoff`, `InputLease` expiry/epoch tests | Win/Android layout editor UI; OS-paired HID role (`PLATFORM_RESTRICTED`) |
| M05 | Notification center | **L3/L4** | Android `UnifyNotificationListener` + OTP/secret filter + opt-in Privacy switch → TLS 1.3 → PC | Native Windows toast, `RemoteInput` replies, dismissal sync |
| M06 | Calls, messages & contacts | **L1** | Policy-gated sub-capability defaults | Contacts/dialer/compose Android UI + live sync; HFP HF-client (`PLATFORM_RESTRICTED`) |
| M07 | Gallery & photo sync | **L2** | Hash-dedup one-way backup planner | Android `MediaStore`/SAF album browser & thumbnail cache |
| M08 | Android screen mirroring | **L1/L2** | Media session lifecycle & disconnect stop | `MediaProjection` FGS + native `libwebrtc` |
| M09 | Folder sync | **L2** | Non-destructive one-way diff & causal `RevisionVector` | FS watcher (`ReadDirectoryChangesW`), SAF poll, conflict UI |
| M10 | Continuity camera | **L1/L2** | `MFCreateVirtualCamera` C++ controller skeleton & CMake | Full `IMFMediaSource`, CameraX capture, `libwebrtc` |
| M11 | Wireless microphone | **L1/L2** | Bounded `PcmRingBuffer` (silence on underrun/mute) | `AudioRecord` capture, Opus stream, `SysVAD` WDK build |
| M12 | Audio streaming | **L1** | Media session & codec contracts | WASAPI loopback capture & Android `AudioTrack` |
| M13 | Universal handoff | **L4** | Safe `http`/`https` validator + live Android **Tools** → TLS 1.3 → PC | Auto-offer browser launch & document ref handoff |
| M14 | Remote controller | **L2** | Typed `ControllerCommand`, `PresentationAction`, VHF `GamepadReport` | Win32 `SendInput` unlocked desktop + Android touchpad UI |
| M15 | Media controls | **L2** | `NowPlayingState` action gating | Windows GSMTC + Android `MediaSessionManager` |
| M16 | Device health | **L4** | Live Android `BatteryManager` → TLS 1.3 → PC; staleness & alerts | Live dashboard cards + storage/thermal polling |
| M17 | Find my device | **L4** | `RingRateLimiter` + live Android **Tools** → TLS 1.3 → PC | Actual alarm audio/vibration playback + local stop |
| M18 | Proximity PC lock | **L2/L3** | `ProximityLockRule` debounce + Win32 `LockWorkStation()` adapter | Live agent presence loop |
| M19 | Document scanner | **L1** | `ScanBundle` validator & limits | CameraX + OpenCV + `PdfDocument` export |
| M20 | Personal inbox | **L4/L5** | SQLite `inbox_messages` persistence, restart test, live TLS send/ACK | Bidirectional sync + attachments + reminders |
| M21 | Hotspot continuity | **L1** | Capability gate | Guided OS hotspot settings deep-link |
| M22 | Stylus bridge | **L2** | Clamped normalized `StylusSample` | Android `MotionEvent` stylus surface + Win32 synthetic pen |
| M23 | Plugin SDK | **L2** | Manifest validation & least-privilege `authorize_scope` | Worker/WASI sandbox runtime |
| M24 | Automation engine | **L2** | DAG cycle validator, dry-run, 4 templates, Windows UI Dry Run | Durable event-driven workflow executor |
