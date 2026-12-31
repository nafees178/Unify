# Unify — Current State

All 24 modules remain in scope. See `AI/BUILD_INFO.json` and `AI/SHA256SUMS.txt` for the exact matching distribution commit and SHA-256 checksums.

## Newly Implemented & Verified in This Execution Pass

- **Virtual Display Driver (`M02`) — INSTALLED & HARDWARE-VERIFIED on this Windows 11 PC**:
  - Downloaded, SHA-256 verified (`9238068c6288e05445381e7bfb111d71e1a554d44f5f9293d5156d181c83c066`), and Authenticode-verified `VirtualDrivers/Virtual-Display-Driver 26.12.3` (MIT, SignPath Foundation UMDF2 IddCx, `signtool verify /pa` 0 errors/0 warnings).
  - Installed cleanly with owner approval (**Secure Boot ON, HVCI ON**, no reboot required) via reproducible [install-vdd.ps1](../../tools/drivers/install-vdd.ps1) / [uninstall-vdd.ps1](../../tools/drivers/uninstall-vdd.ps1).
  - Fixed a critical **UTF-16LE wire protocol bug** in [virtual_display.rs](../../apps/windows/src-tauri/src/virtual_display.rs) discovered by reading upstream `MttVDD/Driver.cpp` (`GETSETTINGS` returns UTF-16LE `SETTINGS DEBUG=false LOG=false`).
  - Verified real monitor creation (`\\.\DISPLAY27`, 1920×1080 @ `(1920,0)`) via Win32 `SetDisplayConfig(SDC_APPLY | SDC_TOPOLOGY_EXTEND)`, **live NVIDIA RTX 4060 `h264_nvenc` capture + decode (`91,252` bytes, exit code `0`)**, and safe restore via `SDC_TOPOLOGY_INTERNAL`.
  - Added [display_capture.rs](../../apps/windows/src-tauri/src/display_capture.rs) (`h264_nvenc` → `h264_qsv` → `h264_mf` → `libx264` auto-probe, Annex-B AU splitter) and fullscreen Android hardware `MediaCodec` viewer [UnifyDisplayViewerActivity.kt](../../apps/android/app/src/main/java/org/unify/app/media/UnifyDisplayViewerActivity.kt) with touch/stylus return channel.
- **System Components Manager (`Settings → System Components`)**:
  - Added [system_components.rs](../../apps/windows/src-tauri/src/system_components.rs) with real PnP/endpoint/version/signature/encoder detection for Virtual Display, Virtual Microphone, Virtual Camera, and Virtual Gamepad plus UAC-guided Install/Uninstall for VDD.
  - Staged and signature-verified `VirtualDrivers/Virtual-Audio-Driver 25.7.14` and `nefarius/ViGEmBus v1.22.0` under `AI/driver-staging/` (not installed system-wide pending separate owner approval).
- **Authenticated `PeerRuntime` Remote Input & Windows Ink Stylus (`M04`/`M14`/`M22`)**:
  - Added `NativeAction::Input` (`"input"` permission), `InputCommand` handling, and `send_input_command` in `crates/unify-core/src/peer_runtime.rs`.
  - Added `nativeSendPeerInput`, `nativeRequestExtendedDisplay`, and `nativeTakeScreenPackets` in `crates/unify-ffi/src/lib.rs` and `UnifyCoreBridge.kt`.
  - Implemented [remote_input.rs](../../apps/windows/src-tauri/src/remote_input.rs) using Win32 `SendInput` and `CreateSyntheticPointerDevice(PT_PEN)` (pressure, tilt, hover, eraser, auto-release on disconnect/revoke/expiry) and wired live stylus streaming from Android `MainActivity.kt`.
- **Proximity Lock (`M18`) & Live Automation Rules (`M24`)**:
  - Implemented [proximity_automation.rs](../../apps/windows/src-tauri/src/proximity_automation.rs) subscribing to real `PeerEvent`s (`peer_connected`, `file_received`, `peer_disconnected`) with lock-only `LockWorkStation()` monitor (never auto-unlocks) and wired it into `AutomationExtensionsView.tsx`.
- **Screen Mirroring (`M08`) Hardening**:
  - Copied `EncodedVideoChunk` payloads into standalone `Uint8Array` buffers in `ScreenMirrorPanel.tsx` alongside `binaryIpc.ts`.
  - Added `windows_display` and `android_camera` session types to `crates/unify-core/src/peer_runtime/media.rs`.
