# Requirements Traceability

High-level traceability from `Unify-Product-Specification.md` §§4–5 to implemented code and tests.

| Req ID | Module | Files | Protocol | Tests | Status |
|---|---|---|---|---|---|
| F-SEC-01 | Auth & TLS | `unify-identity`, `unify-transport`, `unify-authz` | `PairHello..Commit` | `mutual_tls13_*`, `three_peer_offline_pairing_handshake`, `four_gate_authorization_*` | TESTED |
| F-DB-01 | Persistence | `migrations/0001_initial.sql`, `unify-db` | — | `migration_and_revocation_invariants` | TESTED |
| M01-R01..R10 | File transfer | `unify-transfer/src/{lib,staging}.rs`, `unify-ffi`, `MainActivity.kt` | `TransferOffer/ChunkData/Commit` | `staged_chunk_resume_and_commit`, live 300 KiB CLI test | TESTED |
| M03-R01..R08 | Clipboard | `unify-features/src/lib.rs`, `MainActivity.kt`, `App.tsx` | `ClipboardOffer` | `clipboard_dedup_private_mode_and_otp_filter` | TESTED |
| M05-R01..R09 | Notifications | `UnifyNotificationListener.kt`, `AndroidManifest.xml` | `NotificationEvent` | APK build verified; device test pending | IMPLEMENTED |
| M06-R01..R19 | Comms | `unify-features/src/r5.rs` | — | `m06_defaults_disable_restricted_call_audio_and_sms` | PLATFORM_RESTRICTED |
| M07-R04..R06 | Gallery backup | `unify-features/src/r3.rs` | — | `gallery_backup_filters_album_size_and_duplicates` | TESTED |
| M09-R01..R07 | Sync | `unify-sync/src/lib.rs` | — | `one_way_copy_*`, `causal_revision_conflict_detection` | TESTED |
| M13-R01..R02 | Handoff | `unify-features/src/{lib,r3}.rs`, `unify-ffi`, `MainActivity.kt` | `HandoffOffer` | `handoff_url_allowlist`, `handoff_validation_and_media_gating` | TESTED |
| M14-R01..R06 | Controller | `unify-features/src/r3.rs` | — | Compile verified | IMPLEMENTED |
| M15-R01..R02 | Media | `unify-features/src/r3.rs` | — | `handoff_validation_and_media_gating` | TESTED |
| M16-R01..R03 | Health | `unify-features/src/lib.rs`, `unify-ffi`, `MainActivity.kt` | `HealthSnapshot` | `health_staleness_and_low_battery_alert` | TESTED |
| M17-R01..R02 | Find my device | `unify-features/src/r3.rs`, `unify-ffi`, `MainActivity.kt` | `RingRequest` | `ring_cooldown_and_duration_clamping` | TESTED |
| M18-R01..R02 | Proximity lock | `unify-features/src/r5.rs`, `win_adapters.cpp` | — | `proximity_lock_debounces_warns_and_never_triggers_when_disabled` | TESTED |
| M19-R01..R02 | Scanner | `unify-features/src/r3.rs` | — | `scan_bundle_limits` | TESTED |
| M20-R01..R02 | Inbox | `unify-features/src/lib.rs`, `unify-ffi`, `MainActivity.kt`, `App.tsx` | `NoteSend/Ack` | `inbox_dedup_and_expiry` | TESTED |
| M22-R01..R02 | Stylus | `unify-features/src/r5.rs` | — | `stylus_sample_clamps_coordinates` | TESTED |
| M23-R01..R02 | Plugins | `unify-plugin-host/src/lib.rs` | — | `plugin_cannot_escalate_beyond_core_grants` | TESTED |
| M24-R01..R06 | Automation | `unify-automation/src/lib.rs`, `App.tsx` | — | `dag_validator_rejects_cycles`, `all_builtin_templates_validate_and_dry_run` | TESTED |
