# Physical Device Validation Guide

Use synthetic test files and consenting test accounts/devices only.

## Topology
1. Windows PC + Android phone on same Wi-Fi LAN (no client isolation).
2. Optional Android tablet for direct phone↔tablet verification with PC powered off.

## Checks
- [ ] **Discovery & Pairing:** Scan `_unify._tcp` on Android **Home**, or enter `<PC_IP>:42420` + paste Pairing Invite JSON. Confirm peer IDs match.
- [ ] **M01 File Transfer:** Send a 300 KiB+ file and a multi-GB file via SAF picker. Verify matching SHA-256 hashes in `AI\received\`.
- [ ] **M03 Clipboard:** Send explicit text/URL; enable Private Pause and verify sending is blocked; verify OTP code warning.
- [ ] **M05 Notifications:** Enable M05 switch in **Privacy**, grant OS Notification Access, post a synthetic notification; confirm OTP text is filtered out.
- [ ] **M13 Handoff:** Send `https://github.com/nafees178/Unify` from **Tools** tab; verify safe URL received on PC and `javascript:` rejected.
- [ ] **M16 Health:** Tap **Send Health**; verify real battery % & charging state printed on PC.
- [ ] **M17 Ring:** Tap **Ring PC (5s)**; verify cooldown prevents spam within 15s.
- [ ] **M20 Inbox:** Send a note; verify `ok:note_acked` on phone and `[M20 NOTE]` on PC.
