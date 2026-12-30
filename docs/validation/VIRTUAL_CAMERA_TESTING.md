# Virtual Camera Validation (M10 — MFCreateVirtualCamera)

## Prerequisites
- Windows 11 build 22000+ (`MFCreateVirtualCamera` API).
- Android phone with CameraX permission granted.

## Procedure
1. Register software camera via `native/windows/virtual-camera/` (current-user scope).
2. Confirm **Unify Camera** appears in Windows Camera app, OBS Studio, and a reference browser WebRTC test page.
3. Verify frames stop immediately and blank on phone stop, lock, or revocation — zero stale private frames.
4. Unregister cleanly on exit/uninstall.
