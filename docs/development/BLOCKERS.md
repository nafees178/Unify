# Granular Blockers and Restrictions

| Area | Condition | Independent engineering still required |
|---|---|---|
| Physical Windows/Android/Android LAN, alarm/camera/audio/touch/stylus | Hardware verification pending | Packaged application acceptance across PC + phone + tablet on real LAN. Emulator failures recorded separately. |
| M02 Virtual Display Driver | **RESOLVED on dev machine (`MttVDD 26.12.3`, MIT, SignPath-signed UMDF2 IddCx, Secure Boot + HVCI ON)** | `\\.\pipe\MTTVirtualDisplayPipe`, `SetDisplayConfig(EXTEND/INTERNAL)`, and live `h264_nvenc` capture/decode verified. Physical tablet `MediaCodec` rendering and touch/stylus return test pending. Production WHQL remains optional/external. |
| M11 Virtual Microphone | `VirtualDrivers/Virtual-Audio-Driver 25.7.14` (MIT, SignPath-signed SYSVAD, SHA-256 verified) downloaded to `AI/driver-staging/`, **not installed system-wide** (awaiting separate owner approval) | Non-WHQL kernel `.sys` may be blocked under Windows 11 HVCI/Secure Boot; evaluate WHQL-signed VB-CABLE alternative if blocked. In-app 48 kHz PCM receiver works without a driver. |
| M14 Virtual Gamepad | `nefarius/ViGEmBus v1.22.0` (DigiCert EV signed, archived EOL) downloaded to `AI/driver-staging/`, **not installed system-wide** (awaiting separate owner approval) | Evaluate VHF/WinUHid successor long-term. Standard touchpad, keyboard, and Windows Ink stylus (`PT_PEN`) work without a gamepad driver. |
| M10 Virtual Camera | Media Foundation COM virtual camera source (`MFCreateVirtualCamera`) registration pending | Complete COM MediaSource DLL, registration lifecycle, CameraX capture stream (`android_camera` session already registered in `PeerRuntime`), and Windows Camera app verification. |
| M02/M08/M10/M11/M12 libwebrtc | No pinned working libwebrtc distribution established | Authenticated H.264/PCM LAN transport is active and hardware `h264_nvenc` capture verified. Evaluate `algesten/str0m` (MIT) pure-Rust WebRTC upgrade per `ADR-0005`. |
| M06 SMS/Call Log | OS permission/role and installer restrictions | Native dialer/composer offers supported. HFP cellular audio on Windows remains unsupported via public host APIs. |
| M03 Android background clipboard | OS restricts clipboard access when unfocused | Explicit actionable notification/foreground clipboard workflow; no Accessibility/root bypass. |
| M04 system-wide Android input | OS/role restrictions | Authorized Android-to-Windows `SendInput` & `PT_PEN` stylus implemented; Android system-wide target input remains OS-restricted. |
| M21 hotspot | Platform/carrier tethering restrictions | User-guided system settings, metered policies and reconnection. |
| Distribution | Production signing credentials and installer integration pending | Matching local ZIP/APK, manifest/checksum and launch checks available; no release publication without authorization. |
