# Technical Debt and Engineering Gaps

- Secure identity protection (DPAPI/Android Keystore) and database protection/migration remain pending; existing certificate pins and per-peer grants stay enforced.
- Existing legacy host and invitation entry points remain in the source; ordinary production feature flows must migrate to symmetric PeerRuntime. Scanner and legacy input paths need particular review.
- File transfer persistent resume, manual approval, cancellation, retry, failure cleanup and larger concurrent transfer acceptance remain open.
- Android clipboard foreground restriction requires explicit action queue and privacy controls; contact and album caching/backup need secure durable configuration.
- Full persistent folder jobs, watcher/scheduler, causal reconciliation and version restoration are pending. SAF source staging retains a 512 MB bound and provider commit needs rename support.
- Real-time LAN media uses bounded authenticated TLS packets with H.264/PCM. Head-of-line blocking, compressed audio, richer jitter management, adaptive bitrate tuning, capture orientation, native output selection and actual latency/CPU/battery measurements remain open. Native virtual display/camera/microphone drivers are independent pending engineering.
- Android AGP 8.7.3 warns about compileSdk 36. Cargo warns about unused workspace/contract dependencies. Track toolchain updates independently from feature changes.
- Emulator ADB intermittently goes offline or hangs during force-stop and UI hierarchy reads. The bounded smoke command now records a failure and preserves correctly generated artifacts. Physical LAN and native playback acceptance remain distinct.
- Tauri native binary, Android persisted SQLite notes, native notification forwarding and symmetric discovery are already integrated; historical debt items about their absence are closed for the implemented scope.
- Read `REQUIREMENTS_LEDGER.json` for 24-module feature gaps and `BLOCKERS.md` for actual external restrictions.
