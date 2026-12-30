# Unify — Current State

- **Updated:** 2026-12-30
- **Distribution:** GitHub Releases only (`https://github.com/nafees178/Unify`, `AGPL-3.0-or-later`)
- **Latest Verified Commit:** `e0832b0` (`main`)
- **Latest Architecture Decision:** `ADR-0003` — Symmetric Decentralized Peer-to-Peer Runtime (`PeerRuntime`)

## Working & Verified Now
- **Android Startup Crash Fix (`e0832b0`) — VERIFIED ON ANDROID 17 (API 37.0) EMULATOR (`emulator-5554` / `sdk_gphone64_x86_64`):**
  - Added `CHANGE_NETWORK_STATE`, `CHANGE_WIFI_STATE`, and `CHANGE_WIFI_MULTICAST_STATE` to `AndroidManifest.xml` (required prerequisites for `foregroundServiceType="connectedDevice"` on Android 14–17; resolves fatal `SecurityException`).
  - Hardened `UnifyPeerService.kt` to pass `ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE` on API 29+, enter foreground on both `ACTION_START` and `ACTION_RESUME`, guard foreground/notification exceptions into recoverable UI errors, and serialize `PeerRuntime` startup with `AtomicBoolean`.
  - Removed concurrent `nativeInitStorage` race from `MainActivity.kt` so `UnifyPeerService` is the single owner of `unify.db` / `identity.json`, and added non-blocking `POST_NOTIFICATIONS` request on Android 13+.
  - Wrapped `nativeStartPeerRuntime` in `std::panic::catch_unwind` in `crates/unify-ffi/src/lib.rs`.
  - **Live emulator evidence (`tools/test/smoke-android-app.ps1`):**
    - `adb install -r`: `Success`
    - First cold launch: `Status: ok`, `TotalTime: 3345ms`, alive (`PID 3727`) after 6s with **zero fatal crashes**.
    - Force-stop + relaunch after granting `POST_NOTIFICATIONS`: `Status: ok`, `TotalTime: 1757ms`, alive (`PID 3923`), **zero fatal crashes**.
    - Foreground service verified: `isForeground=true foregroundId=4201 types=0x00000010` (`connectedDevice`).
    - Persistent storage verified: `identity.json` (`2,106` bytes), `unify.db` (`4,096` bytes), `unify.db-wal` (`383,192` bytes).
    - Compose UI hierarchy verified via `uiautomator dump`: `Available`, `Paused`, `Offline`, `Nearby Devices`, `Trusted Ecosystem`, `Files`, `Clip`, `Inbox`, `Tools`, `Settings`.
  - **APK:** `apps/android/app/build/outputs/apk/debug/app-debug.apk` (`38,827,410` bytes, SHA-256 `15F051248797E001D420A1F16CD27A9250F598BD2E921C98464F488373D84F2A`).
- **Shared Symmetric `PeerRuntime` (`bb2f4a7`, `1a6680b`, `b847e34`):** Multi-peer mutual-TLS 1.3 listener, `AvailabilityMode::{Available, Paused, Offline}`, transcript-derived 6-digit SAS pairing confirmation, persistent SQLite trust/pinning, immediate revocation, per-pair capability matrix, actionable error classification, and direct `NoteSend`, `ClipboardOffer`, chunked `TransferOffer/TransferChunkData/TransferCommit`, `HandoffOffer`, `RingRequest`, and `NotificationEvent`.
- **Native RFC 6762/6763 mDNS (`8402123`) & QR Bootstrap (`37e56c6`, `b847e34`):** Pure-Rust `_unify._tcp.local.` announcer & browser with `TTL=0` goodbye packets; `QrBootstrapPayload` exposed via `get_qr_bootstrap` / `nativeGetQrBootstrap`.
- **Windows Standalone App (`9c43eec`, `8402123`, `b847e34`):** Auto-starts `PeerRuntime` + RFC 6762 mDNS on launch (`AI/unify-windows-x64-portable.zip`, SHA-256 `68DD3713CBDFB127A5C2635245771215AAA13D1A0E535F1811552DF6A0E6C1F6`).

## Next Priorities
1. Confirm updated APK on physical Android phone & tablet (plus multi-device LAN validation across PC, phone, and tablet — `L6`).
2. Add visual QR code rendering (Windows/Android) and Android CameraX QR scanner wired to `decode_qr_bootstrap` → `nativeRequestPairing`.
3. Continue remaining module integrations (`M02`/`M11` WDK/WHCP driver signing, `libwebrtc` native binaries, release signing keys).
