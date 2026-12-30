# Bluetooth Compatibility Validation (M04 HID / M06 HFP)

- Test explicit OS Bluetooth pairing only; never bypass OS dialogs or locks.
- Verify whether the target Windows Bluetooth adapter exposes supported peripheral/HFP roles before enabling experimental switches.
- Document exact adapter chipset, Windows build, and Android OEM/OS version in results.
- Confirm fallback to native phone dialer/headset when HFP client role is unavailable.
