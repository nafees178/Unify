# Granular Blocker & Pending Gate Matrix

Blockers are classified at the **individual requirement / subtask** level, never used to mark an entire module unimplementable.

Status vocabulary:
- `IMPLEMENTATION_PENDING`
- `BUILD_DEPENDENCY_PENDING`
- `BUILD_VERIFICATION_PENDING`
- `HARDWARE_VALIDATION_PENDING`
- `EXTERNAL_CERTIFICATION_PENDING`
- `DISTRIBUTION_APPROVAL_PENDING`
- `PLATFORM_RESTRICTED`
- `VERIFIED`

| Area / Subtask | Status | What Can Be Built / Tested Now | What Specifically Remains External |
|---|---|---|---|
| **M02** `IddCx` UMDF source, INF, lifecycle, IPC header | `BUILD_VERIFICATION_PENDING` | Complete UMDF driver source, INF, shared-frame protocol header, detection & teardown logic | WDK MSBuild compilation on WDK-provisioned host |
| **M02** `IddCx` retail signing & Secure Boot / HVCI | `EXTERNAL_CERTIFICATION_PENDING` | Unsigned lab build config & certification docs | EV certificate, Microsoft Partner Center, WHCP/HLK |
| **M02** Physical tablet extended desktop latency | `HARDWARE_VALIDATION_PENDING` | Adaptive bitrate/FPS unit tests & simulated frame stats | Physical Windows GPU + tablet glass-to-glass camera test |
| **M10** `MFCreateVirtualCamera` software source | `BUILD_VERIFICATION_PENDING` | C++20 COM media source skeleton, session-scoped registration, capability probe | Windows SDK/MSVC build & consumer app test (OBS/Teams) |
| **M11** `SysVAD`-derived virtual microphone source | `BUILD_VERIFICATION_PENDING` | WDM/ring-buffer source, INF template, silence-on-stop guard | WDK compilation & WHCP/HLK signing |
| **M14** `VHF` virtual gamepad device | `BUILD_VERIFICATION_PENDING` | Virtual HID report descriptor & driver skeleton | WDK compilation & WHCP/HLK signing |
| **M02/M08/M10/M11/M12** `libwebrtc` native binary | `BUILD_DEPENDENCY_PENDING` | Signaling, peer-connection state machine, ICE/codec negotiation, jitter/AV-sync contracts, fetch/build script | Pinned `libwebrtc` source/prebuilt artifact acquisition |
| **M06** Contacts, native dialer, incoming alerts, SMS compose | `HARDWARE_VALIDATION_PENDING` | Full Android ContactsContract/dialer/compose intents & UI | Physical phone test with consenting test contacts/calls |
| **M06** Full SMS / Call Log permissions on Google Play | `DISTRIBUTION_APPROVAL_PENDING` | Conditional manifest/build-flavor gating | Play Store default-handler / companion exception review |
| **M06** Windows HFP cellular call audio (HF client) | `PLATFORM_RESTRICTED` | Capability interface & fallback to native dialer/headset | No public general-purpose Windows HF-client audio API established |
| **M04** Device layout editor, adjacency, coordinate math, M14 | `VERIFIED` | Pure math, layout graph, session leases, emergency stop, held-key release | — |
| **M04** Windows→Android system-wide input injection | `PLATFORM_RESTRICTED` | Explicit capability gate & fallback to in-app / M14 | `BluetoothHidDevice` is peripheral-only; Accessibility bypass prohibited |
| **M21** Guided hotspot flow | `VERIFIED` (contract) / `HARDWARE_VALIDATION_PENDING` | OS settings deep-link, metered warning, route-change reconnect | Carrier/OEM tethering validation |
| **M21** Silent hotspot activation / credential reading | `PLATFORM_RESTRICTED` | Disabled by design | OS authorization & provisioning restrictions |
