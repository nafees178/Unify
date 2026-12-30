use std::collections::{BTreeMap, HashSet};
use unify_authz::{evaluate_request, AuthzRequest};
use unify_automation::{builtin_templates, dry_run_workflow};
use unify_core::UnifyCore;
use unify_db::{GrantRecord, PeerRecord};
use unify_features::r3::{plan_gallery_backup, MediaEntry, RingRateLimiter};
use unify_features::r5::{default_m06_enabled, CallSubCapability, ProximityDecision, ProximityLockRule};
use unify_features::{is_safe_handoff_url, ClipboardGuard, InboxDedup, InboxNote, NoteDeliveryState};
use unify_plugin_host::PluginManifest;
use unify_sync::{plan_one_way_copy, CausalRelation, RevisionVector, SyncEntry};
use unify_transfer::{sanitize_relative_path, sha256_bytes};
use unify_types::{GrantEpoch, OperationId, PeerId, TrustState};

#[test]
fn end_to_end_r0_through_r6_security_and_domain_invariants() {
    // R0: Core + SQLite schema v1 + 24 module capability catalog
    let core = UnifyCore::init_in_memory("e2e-pc").unwrap();
    assert_eq!(core.db.schema_version().unwrap(), 1);
    assert_eq!(core.capabilities.len(), 24);

    // R1: Trust peer, grant scoped capability, verify default-deny + revocation
    let peer = PeerId([42u8; 32]);
    core.db
        .upsert_peer(&PeerRecord {
            peer_id: peer,
            public_key: vec![1u8; 32],
            alias: Some("E2E Phone".into()),
            reported_name: "Pixel".into(),
            device_type: "phone".into(),
            trust_state: TrustState::Trusted,
            grant_epoch: GrantEpoch(1),
            paired_at: Some(100),
            last_seen: Some(200),
        })
        .unwrap();
    core.db
        .insert_grant(&GrantRecord {
            grant_id: OperationId::new(),
            peer_id: peer,
            scope: "m01.transfer".into(),
            resource_id: None,
            operations: "send".into(),
            approved_at: 100,
            expires_at: None,
            epoch: GrantEpoch(1),
        })
        .unwrap();

    let req = AuthzRequest {
        peer_id: peer,
        scope: "m01.transfer",
        resource_id: None,
        operation: "send",
        os_permission_granted: true,
        capability_supported: true,
        requires_fresh_consent: false,
        has_fresh_consent: false,
    };
    assert_eq!(evaluate_request(&core.db, &req).unwrap(), GrantEpoch(1));

    // Revocation immediately invalidates access
    let new_epoch = core.db.revoke_peer(&peer).unwrap();
    assert_eq!(new_epoch, GrantEpoch(2));
    assert!(evaluate_request(&core.db, &req).is_err());

    // R2: Transfer path guard, clipboard OTP/dedup, inbox dedup/expiry
    assert!(sanitize_relative_path("../evil.exe").is_err());
    assert!(sanitize_relative_path("CON.log").is_err());
    assert_eq!(sha256_bytes(b"ok").len(), 32);

    let mut clip = ClipboardGuard::new();
    assert!(clip.prepare_send(peer, "123456", false).unwrap().is_none());
    assert!(clip.prepare_send(peer, "hello", true).unwrap().is_some());
    assert!(clip.prepare_send(peer, "hello", true).unwrap().is_none());

    let mut inbox = InboxDedup::default();
    let note = InboxNote {
        message_id: OperationId::new(),
        origin_id: peer,
        body_text: "Offline note".into(),
        created_at_ms: 100,
        expires_at_ms: 1000,
        state: NoteDeliveryState::Queued,
    };
    assert!(inbox.accept(&note, 200).unwrap());
    assert!(!inbox.accept(&note, 300).unwrap());

    // R3: Gallery dedup, one-way non-destructive sync, handoff URL check, ring cooldown
    let allowed: HashSet<String> = ["camera".into()].into_iter().collect();
    let backup = plan_gallery_backup(
        &[MediaEntry {
            media_id: "p1".into(),
            album_id: "camera".into(),
            content_hash: [7u8; 32],
            size_bytes: 500,
            captured_at_ms: 1,
        }],
        &HashSet::new(),
        &allowed,
        10_000,
    );
    assert_eq!(backup.len(), 1);

    let mut src = BTreeMap::new();
    let mut dst = BTreeMap::new();
    src.insert("doc.txt".into(), SyncEntry { path_key: "doc.txt".into(), content_hash: [2u8; 32], size_bytes: 10 });
    dst.insert("keep.txt".into(), SyncEntry { path_key: "keep.txt".into(), content_hash: [9u8; 32], size_bytes: 10 });
    assert_eq!(plan_one_way_copy(&src, &dst).len(), 1);

    let mut rv_a = RevisionVector::default();
    rv_a.bump("pc");
    let mut rv_b = rv_a.clone();
    rv_a.bump("pc");
    rv_b.bump("phone");
    assert_eq!(rv_a.compare(&rv_b), CausalRelation::ConcurrentConflict);

    assert!(is_safe_handoff_url("https://unify.local"));
    assert!(!is_safe_handoff_url("javascript:alert(1)"));

    let mut ring = RingRateLimiter::default();
    assert!(ring.allow_ring(peer, 30, 1_000).is_ok());
    assert!(ring.allow_ring(peer, 30, 2_000).is_err());

    // R5: Policy-gated M06 & lock-only M18 debounce
    assert!(!default_m06_enabled(CallSubCapability::FullSmsAccess));
    let mut prox = ProximityLockRule::new(peer, 0);
    prox.enabled = true;
    assert_eq!(prox.evaluate(20_000), ProximityDecision::ShowWarning);
    assert_eq!(prox.evaluate(35_000), ProximityDecision::LockWorkstation);

    // R6: Automation templates dry-run & plugin least-privilege subset
    for tpl in builtin_templates() {
        assert!(!dry_run_workflow(&tpl).unwrap().is_empty());
    }
    let plugin = PluginManifest {
        plugin_id: "org.unify.sample".into(),
        name: "Sample".into(),
        version: "0.1.0".into(),
        license: "AGPL-3.0-or-later".into(),
        publisher_hash: "abcdef0123456789abcdef0123456789".into(),
        requested_scopes: vec!["m20.inbox".into()],
        trusted_native: false,
    };
    let core_scopes: HashSet<String> = ["m20.inbox".into()].into_iter().collect();
    assert!(plugin.authorize_scope("m20.inbox", &core_scopes).is_ok());
    assert!(plugin.authorize_scope("m01.transfer", &core_scopes).is_err());
}
