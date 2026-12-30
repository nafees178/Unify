# IddCx Virtual Display Driver — Signing & Qualification Gate (SP01 / R4)

Status: **Experimental / Not Shipped**

Per `docs/architecture/Unify-Master-Implementation-Plan.md` §2 & §11.1:

- A true Windows extended display requires a UMDF **Indirect Display Driver (`IddCx`)** signed through Microsoft's qualified production route (**WHCP / HLK**).
- Consumers must **never** be asked to enable Test Signing, disable Secure Boot, or weaken HVCI.
- Mirroring via Windows Graphics Capture (WGC) is a **distinct mode** and must never be labeled as an extended display.
- Pre-release checklist before enabling `M02` in production:
  - [ ] WDK/SDK matching target Windows 11 servicing builds installed on dedicated lab machine.
  - [ ] EV certificate / Microsoft Partner Center eligibility verified.
  - [ ] Single virtual monitor arrival/departure, sleep/wake, GPU reset, and clean uninstall verified with no orphan display.
  - [ ] HVCI + Secure Boot enabled during qualification.
