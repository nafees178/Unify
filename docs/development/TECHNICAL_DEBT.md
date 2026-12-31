# Technical Debt and Engineering Gaps

- ~~Repeated CMD/PowerShell launches in System Components polling~~ — **RESOLVED**: all read-only hardware/driver/audio/camera/gamepad detection uses native Win32 APIs (`winmm`, `setupapi`, `advapi32`, `user32`), `OnceLock` encoder caching, and `CREATE_NO_WINDOW`.
- Secure identity protection (DPAPI/Android Keystore) and database protection/migration remain pending; existing certificate pins and per-peer grants stay enforced.
- Existing legacy host and invitation entry points remain in source; new input/stylus flows now use symmetric `PeerRuntime` (`NativeAction::Input` + `"input"` permission). Legacy scanner transfer references need final migration.
- Extended display capture currently relies on `ffmpeg.exe` (`h264_nvenc` → `h264_qsv` → `h264_mf` → `libx264`) for low-latency encoding; end-user installers should bundle or guide ffmpeg acquisition, or migrate to direct Windows Graphics Capture + Media Foundation MFT in-process.
- Virtual Display Driver (`MttVDD 26.12.3`) responds reliably to UTF-16LE `GETSETTINGS`; `PING` and `GETIDDCXFEATURES` replies require XML logging enabled (`SendLogsThroughPipe`). `SETDISPLAYCOUNT 0` retains the root monitor in `26.12.3`, so Unify cleanly detaches/restores via Win32 `SetDisplayConfig(SDC_APPLY | SDC_TOPOLOGY_INTERNAL)`.
- Virtual Microphone (SysVAD/VB-CABLE), Virtual Camera (Media Foundation COM source), and Virtual Gamepad (ViGEmBus/VHF) remain uninstalled/optional on this machine pending approval and WHQL compatibility checks.
- File transfer persistent resume, manual approval, cancellation, retry, and large concurrent transfer acceptance remain open.
- Scheduled automated gallery backup worker, full persistent folder-sync jobs/bidirectional reconciliation, and sandboxed WASM/process plugin runtime remain pending.
- Real-time LAN media uses bounded authenticated TLS packets with H.264/PCM. Head-of-line blocking, compressed audio (Opus), richer jitter management, and adaptive bitrate tuning remain open (`algesten/str0m` evaluation per `ADR-0005`).
- Android AGP 8.7.3 warns about compileSdk 36. Cargo warns about unused workspace dependencies (`unify-input-session`, `unify-media-session`).
- Emulator ADB intermittently hangs during force-stop/UI reads; physical 3-device LAN acceptance remains distinct from emulator and unit tests.
