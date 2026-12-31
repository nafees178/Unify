# Granular Blockers and Restrictions

| Area | Condition | Independent engineering still required |
|---|---|---|
| Physical Windows/Android/Android LAN, alarm/camera/audio | Hardware verification pending | Packaged application acceptance, larger/interrupted transfer and native feature tests. Emulator failures are recorded separately. |
| M02 IddCx, M11 SysVAD, M14 VHF | WDK/driver source and build work pending; signing and certification are external | Complete the driver source, compile with WDK, package and verify on supported hardware. Production EV/WHCP credentials required for signed distribution; never bypass signing/HVCI/Secure Boot. |
| M10 Virtual camera | Source/media integration pending | Complete Media Foundation source and lifecycle, capture/preview, application compatibility tests. |
| M02/M08/M10/M11/M12 libwebrtc | No pinned working libwebrtc distribution established | Real secure H.264/PCM LAN stream is implemented independently of libwebrtc. Evaluate native WebRTC integration and low-latency transport alternatives, pin reproducible dependencies. |
| M06 SMS/Call Log | OS permission/role and installer restrictions | Native dialer/composer offers supported. Investigate legitimate OS roles/API access and permitted history. Google Play approval is not a project distribution requirement. |
| M06 Windows HFP | Public general-purpose host-side cellular audio integration not established | Evaluate documented Windows Bluetooth APIs and supported alternatives; complete other contacts/call/message features. |
| M03 Android background clipboard | OS restricts clipboard access when unfocused | Explicit actionable notification/foreground clipboard workflow; no Accessibility/root bypass. |
| M04 system-wide Android input | OS/role restrictions | Supported authorized Android-to-Windows input, HID where applicable, in-app fallback. |
| M21 hotspot | Platform/carrier tethering restrictions | User-guided system settings, metered policies and reconnection. |
| Distribution | Production signing credentials and installer integration pending | Matching local ZIP/APK, manifest/checksum and launch checks available; no release publication without authorization. |

Engineering gaps in the canonical ledger are actionable and are not external blockers. No full module is marked complete solely because a contract or skeleton builds.
