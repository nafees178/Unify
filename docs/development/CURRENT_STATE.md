# Unify — Current State

Latest implemented work is on local `main`; exact distribution revision and hashes are in `AI/BUILD_INFO.json`. The 24-module scope is active and unfinished. This is a development handoff, with no GitHub release or push authorized.

## Implemented and evidenced

- Symmetric authenticated PeerRuntime, Android NSD and QR/SAS pairing, persistent endpoint hints, heartbeat recovery, per-peer permissions and native execution already verified through earlier emulator/core tests.
- Matching distribution command (`tools/build/build-distribution.ps1 -Verify`) builds Windows portable and Android debug APK and writes checksums and provenance. Native installer is outstanding.
- Gallery restores authorized selected media across restarts and supports native document permissions, filters and multi-page selection. Backup scheduling and restart acceptance remain open.
- Android SAF destination synchronization was exercised with a 2,097,183-byte file: copy, unchanged, keep-both conflict, unchanged conflict, revoke/deny, verified hashes. Windows and Android sending roles share the same core.
- Communications includes per-peer contact browsing and native call/message offers requiring phone user approval. Core and UI/packaging evidence exists; actual native contacts and dialer/composer acceptance remains open.
- Android screen capture uses MediaProjection foreground consent, MediaCodec AVC and a WebCodecs viewer over authenticated TLS. A 20-frame synthetic H.264 stream was transferred byte-for-byte and decoded. Real device screen mirroring remains to be validated.
- Windows playback source and Android audio playback/microphone adapters use consent-scoped PCM transport. Native compilation and transport tests are distinct from audible playback, which remains unverified.

See `IMPLEMENTATION_STATUS.md`, `REQUIREMENTS_LEDGER.json`, `TEST_RESULTS.md`, and `SESSION_HANDOFF.md` for evidence and exact remaining tasks. `docs/validation/PHYSICAL_DEVICE_TESTING.md` contains manual acceptance scenarios. OS-backed keys, true drivers, camera streaming, full sync/backup automation, complete UI/settings, and all production acceptance remain outstanding.
