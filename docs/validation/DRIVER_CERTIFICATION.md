# Driver Certification Guide (WHCP / HLK)

Covers `native/windows/iddcx-driver/`, `native/windows/virtual-audio/`, and `native/windows/virtual-input/`.

## Non-Negotiable Rules
- Never instruct end users to enable Test Signing, disable Secure Boot, or disable HVCI.
- Keep unsigned lab builds strictly isolated from retail release installers.

## Qualification Steps
1. Verify Microsoft Partner Center Hardware Dashboard eligibility and EV code-signing certificate.
2. Build Release x64 driver packages with matching WDK/SDK.
3. Run Windows Hardware Lab Kit (HLK) tests on dedicated clean hardware with Secure Boot & HVCI enabled.
4. Submit `.hlkx` package to Microsoft Partner Center for production WHCP signature.
5. Verify clean install, upgrade, sleep/wake, GPU reset, and uninstall (zero orphan monitors/endpoints).
