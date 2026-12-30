# Blockers

Genuine external, hardware, or platform-policy blockers that cannot be resolved solely in code inside this environment:

1. **WHCP/HLK Driver Signing (`M02` `IddCx`, `M11` `SysVAD`, `M14` `VHF`):**
   - Requires EV certificate, Microsoft Partner Center eligibility, WDK lab machine, and Secure Boot/HVCI qualification. Consumer test-signing is prohibited by the spec.
2. **`MFCreateVirtualCamera` & `libwebrtc` Hardware Validation (`M02`, `M08`, `M10`, `M12`):**
   - Requires prebuilt/source-built native `libwebrtc`, GPU encoder probes, and real reference meeting/camera apps on physical hardware.
3. **Android Restricted Roles & Windows HFP Client (`M06`):**
   - Full SMS/Call Log requires Google Play default handler role or companion exception approval. Public Windows HF-client call-audio API is not established.
4. **Windows→Android Native Input Injection (`M04`):**
   - Android `BluetoothHidDevice` makes Android a peripheral, not a generic LAN input receiver. Requires OS-paired HID role validation; Accessibility bypasses are prohibited.
5. **Physical Device Testing:**
   - Real Wi-Fi LAN multi-device testing (Windows PC + Android phone + tablet) requires physical hardware on the same routable LAN.
