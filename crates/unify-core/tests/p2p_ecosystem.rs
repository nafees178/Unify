use std::fs;
use std::time::Duration;
use unify_core::{AvailabilityMode, DiscoveredPeer, NativeAction, PairingDirection, PeerEvent, PeerRuntime};

async fn wait_for_incoming_pairing(rx: &mut tokio::sync::broadcast::Receiver<PeerEvent>) -> (String, String) {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(PeerEvent::PairingRequested { pairing }) = rx.recv().await {
                if matches!(pairing.direction, PairingDirection::Incoming) {
                    return (pairing.request_id, pairing.sas_code);
                }
            }
        }
    })
    .await
    .expect("timed out waiting for incoming pairing request")
}

#[tokio::test]
async fn three_peer_symmetric_ecosystem_phone_tablet_without_pc() {
    let base = std::env::temp_dir().join(format!("unify_p2p_eco_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let pc_dir = base.join("pc");
    let phone_dir = base.join("phone");
    let tablet_dir = base.join("tablet");

    let pc = PeerRuntime::open_in_memory("Windows PC", "desktop", pc_dir.clone()).unwrap();
    let phone = PeerRuntime::open_in_memory("Android Phone", "phone", phone_dir.clone()).unwrap();
    let tablet = PeerRuntime::open_in_memory("Android Tablet", "tablet", tablet_dir.clone()).unwrap();

    let pc_port = pc.start("127.0.0.1:0").await.unwrap();
    let phone_port = phone.start("127.0.0.1:0").await.unwrap();
    let tablet_port = tablet.start("127.0.0.1:0").await.unwrap();

    assert_ne!(pc_port, 0);
    assert_ne!(phone_port, 0);
    assert_ne!(tablet_port, 0);

    // 1. Phone discovers & pairs DIRECTLY with Tablet (PC is not involved at all).
    let mut tablet_rx = tablet.subscribe();
    let qr = tablet.qr_bootstrap_json("127.0.0.1", 300).unwrap();
    let mut wrong = serde_json::from_str::<serde_json::Value>(&qr).unwrap();
    wrong["certificate_fingerprint"] = serde_json::Value::String("00".repeat(32));
    assert!(phone.request_pairing_from_qr(&wrong.to_string()).await.is_err());
    let (phone_view, phone_pair_task) = phone
        .request_pairing_from_qr(&qr)
        .await
        .unwrap();
    let (tablet_req_id, tablet_sas) = wait_for_incoming_pairing(&mut tablet_rx).await;
    assert_eq!(phone_view.sas_code.len(), 6);
    assert_eq!(phone_view.sas_code, tablet_sas, "both peers must display matching SAS code");

    phone.accept_pairing(&phone_view.request_id).unwrap();
    tablet.accept_pairing(&tablet_req_id).unwrap();
    let paired_tablet_id = phone_pair_task.await.unwrap().unwrap();
    assert_eq!(paired_tablet_id, tablet.local_peer_id());

    // 2. Phone sends a note AND a file directly to Tablet.
    phone.send_note(tablet.local_peer_id(), "hello tablet direct").await.unwrap();
    tablet.set_native_permission(phone.local_peer_id(), "files", true).unwrap();
    let sample_file = base.join("direct.txt");
    fs::write(&sample_file, b"direct phone to tablet payload").unwrap();
    let sent_bytes = phone.send_file(tablet.local_peer_id(), &sample_file, "direct.txt").await.unwrap();
    assert_eq!(sent_bytes, 30);

    tokio::time::sleep(Duration::from_millis(100)).await;
    let tablet_notes = tablet.list_notes(10).unwrap();
    assert_eq!(tablet_notes.len(), 1);
    assert_eq!(tablet_notes[0].body, "hello tablet direct");
    assert_eq!(fs::read(tablet_dir.join("direct.txt")).unwrap(), b"direct phone to tablet payload");
    // A second transfer of the same name keeps the existing file intact.
    fs::write(&sample_file, b"second version").unwrap();
    phone.send_file(tablet.local_peer_id(), &sample_file, "direct.txt").await.unwrap();
    assert_eq!(fs::read(tablet_dir.join("direct.txt")).unwrap(), b"direct phone to tablet payload");
    assert_eq!(fs::read(tablet_dir.join("direct (1).txt")).unwrap(), b"second version");
    assert!(tablet.snapshot().transfers.iter().all(|t| t.state == "completed" && t.saved_path.is_some()));
    assert!(phone.snapshot().transfers.iter().all(|t| t.state == "completed"));
    assert!(phone.send_file(tablet.local_peer_id(), &sample_file, "../escape.txt").await.is_err());

    // Cross-device sync requires a separately authorized destination, not file auto-accept.
    let source_folder = base.join("sync-source");
    let target_folder = base.join("sync-target");
    fs::create_dir_all(source_folder.join("nested")).unwrap();
    fs::create_dir_all(&target_folder).unwrap();
    fs::write(source_folder.join("nested/data.txt"), b"synchronized source").unwrap();
    fs::write(target_folder.join("keep.txt"), b"keep this").unwrap();
    tablet.set_native_permission(phone.local_peer_id(), "files", false).unwrap();
    assert!(phone.sync_folder_to_peer(tablet.local_peer_id(), &source_folder).await.is_err());
    tablet.set_sync_destination(phone.local_peer_id(), Some(&target_folder)).unwrap();
    let first = phone.sync_folder_to_peer(tablet.local_peer_id(), &source_folder).await.unwrap();
    assert_eq!(first.copied_files, 1);
    assert_eq!(fs::read(target_folder.join("nested/data.txt")).unwrap(), b"synchronized source");
    assert_eq!(phone.sync_folder_to_peer(tablet.local_peer_id(), &source_folder).await.unwrap().skipped_unchanged, 1);
    fs::write(source_folder.join("nested/data.txt"), b"source update").unwrap();
    fs::write(target_folder.join("nested/data.txt"), b"target update").unwrap();
    let changed = phone.sync_folder_to_peer(tablet.local_peer_id(), &source_folder).await.unwrap();
    assert_eq!(changed.copied_files, 1);
    assert_eq!(changed.conflict_copies, 1);
    assert_eq!(fs::read(target_folder.join("nested/data.txt")).unwrap(), b"target update");
    assert_eq!(fs::read(target_folder.join("keep.txt")).unwrap(), b"keep this");
    let target_entries = unify_sync::scan_directory(&target_folder).unwrap();
    let conflict = target_entries.keys().find(|path| path.starts_with("nested/data (conflict ")).unwrap();
    assert_eq!(fs::read(target_folder.join(conflict)).unwrap(), b"source update");
    assert_eq!(phone.sync_folder_to_peer(tablet.local_peer_id(), &source_folder).await.unwrap().skipped_unchanged, 1);
    tablet.set_sync_destination(phone.local_peer_id(), None).unwrap();
    assert!(phone.sync_folder_to_peer(tablet.local_peer_id(), &source_folder).await.is_err());
    // Document providers participate in the same authenticated comparison and verified transfer.
    let provider_root = "content://synthetic.documents/tree/authorized";
    tablet.set_sync_provider(phone.local_peer_id(), Some(provider_root)).unwrap();
    assert!(tablet.sync_provider_authorized(phone.local_peer_id(), provider_root));
    let source = source_folder.join("nested/data.txt");
    let payload = vec![0x51; 2 * 1024 * 1024 + 31];
    fs::write(&source, &payload).unwrap();
    let sender = phone.clone();
    let recipient = tablet.local_peer_id();
    let document_sync = tokio::spawn(async move { sender.sync_staged_file(recipient, &source, "nested/data.txt".into()).await });
    let probe = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(action) = tablet.try_take_native_action() { break action; }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }).await.unwrap();
    assert!(matches!(probe.action, NativeAction::SyncProviderProbe { ref root, ref relative_path, size_bytes, .. }
        if root == provider_root && relative_path == "nested/data.txt" && size_bytes == payload.len() as u64));
    assert!(tablet.complete_native_action_value(&probe.request_id, Ok("needed".into())));
    let commit = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Some(action) = tablet.try_take_native_action() { break action; }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }).await.unwrap();
    let NativeAction::SyncProviderCommit { root, staged_path, relative_path, size_bytes, .. } = commit.action else { panic!("expected provider commit"); };
    assert_eq!(root, provider_root);
    assert_eq!(relative_path, "nested/data.txt");
    assert_eq!(size_bytes, payload.len() as u64);
    assert_eq!(fs::read(&staged_path).unwrap(), payload);
    assert!(!document_sync.is_finished());
    assert!(tablet.complete_native_action_value(&commit.request_id, Ok("conflict".into())));
    assert_eq!(document_sync.await.unwrap().unwrap(), unify_sync::CopyOutcome::ConflictCopy);
    assert!(!std::path::Path::new(&staged_path).exists());
    tablet.set_sync_provider(phone.local_peer_id(), None).unwrap();
    assert!(!tablet.sync_provider_authorized(phone.local_peer_id(), provider_root));
    assert!(phone.sync_folder_to_peer(tablet.local_peer_id(), &source_folder).await.is_err());
    tablet.set_native_permission(phone.local_peer_id(), "files", true).unwrap();

    let gallery: Vec<_> = (0..35).map(|i| unify_protocol::v1::GalleryItem {
        item_id: format!("photo-{i}"), display_name: format!("Photo {i}.jpg"), album: "Selected".into(),
        mime_type: "image/jpeg".into(), size_bytes: 1000, added_at_ms: i, ..Default::default()
    }).collect();
    assert!(phone.set_shared_gallery(tablet.local_peer_id(), gallery.clone()).is_err());
    assert!(tablet.browse_gallery(phone.local_peer_id(), 0, String::new(), String::new(), String::new()).await.is_err());
    phone.set_native_permission(tablet.local_peer_id(), "gallery", true).unwrap();
    phone.set_shared_gallery(tablet.local_peer_id(), gallery).unwrap();
    let page = tablet.browse_gallery(phone.local_peer_id(), 0, String::new(), "Selected".into(), "image/".into()).await.unwrap();
    assert_eq!(page.total, 35);
    assert_eq!(page.items.len(), 32);
    assert_eq!(page.items[0].item_id, "photo-34");
    assert_eq!(page.photos, 35);
    assert!(page.has_more);
    let second = tablet.browse_gallery(phone.local_peer_id(), page.next_offset, String::new(), "Selected".into(), "image/".into()).await.unwrap();
    assert_eq!(second.items.len(), 3);
    assert!(!second.has_more);
    let filtered = tablet.browse_gallery(phone.local_peer_id(), 0, "photo 34".into(), String::new(), "image/".into()).await.unwrap();
    assert_eq!(filtered.items.len(), 1);
    tablet.set_native_permission(phone.local_peer_id(), "files", false).unwrap();
    assert!(phone.send_file(tablet.local_peer_id(), &sample_file, "unrequested.txt").await.is_err());
    let selected = filtered.items[0].clone();
    let downloader = tablet.clone();
    let source_id = phone.local_peer_id();
    let request = tokio::spawn(async move { downloader.request_gallery_download(source_id, selected).await });
    let action = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Some(action) = phone.try_take_native_action() { break action; }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }).await.unwrap();
    let NativeAction::GalleryDownload { item_id, download_id } = action.action else { panic!("expected gallery action"); };
    assert_eq!(item_id, "photo-34");
    assert!(phone.complete_native_action(&action.request_id, Ok(())));
    request.await.unwrap().unwrap();
    let original = base.join("gallery-original.jpg");
    let original_bytes = vec![42; 1000];
    fs::write(&original, &original_bytes).unwrap();
    let download_id = hex::decode(download_id).unwrap();
    assert_eq!(phone.send_gallery_file(tablet.local_peer_id(), &item_id, download_id.clone(), &original).await.unwrap(), 1000);
    assert_eq!(fs::read(tablet_dir.join("Photo 34.jpg")).unwrap(), original_bytes);
    assert!(phone.send_gallery_file(tablet.local_peer_id(), &item_id, download_id, &original).await.is_err());
    tablet.set_native_permission(phone.local_peer_id(), "files", true).unwrap();
    phone.set_native_permission(tablet.local_peer_id(), "gallery", false).unwrap();
    assert!(tablet.browse_gallery(phone.local_peer_id(), 0, String::new(), String::new(), String::new()).await.is_err());
    phone.set_native_permission(tablet.local_peer_id(), "gallery", true).unwrap();
    assert_eq!(tablet.browse_gallery(phone.local_peer_id(), 0, String::new(), String::new(), String::new()).await.unwrap().total, 0);


    // Contacts are queried only from an explicitly authorized source peer.
    let phone_id = phone.local_peer_id();
    let tablet_id = tablet.local_peer_id();
    assert!(tablet.browse_contacts(phone_id, "Synthetic".into(), 0).await.is_err());
    phone.set_native_permission(tablet_id, "contacts", true).unwrap();
    let requester = tablet.clone();
    let query = tokio::spawn(async move { requester.browse_contacts(phone_id, "Synthetic".into(), 0).await });
    let request = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Some(action) = phone.try_take_native_action() { break action; }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }).await.unwrap();
    assert!(matches!(request.action, NativeAction::ContactQuery { ref search, offset: 0 } if search == "Synthetic"));
    let page = unify_protocol::v1::ContactPage { entries: vec![unify_protocol::v1::ContactEntry { display_name: "Synthetic Contact".into(), phone_number: "+1 202 555 0100".into() }], next_offset: 1, has_more: false };
    assert!(phone.complete_native_action_value(&request.request_id, Ok(serde_json::to_string(&page).unwrap())));
    assert_eq!(query.await.unwrap().unwrap().entries, page.entries);
    phone.set_native_permission(tablet_id, "contacts", false).unwrap();
    assert!(tablet.browse_contacts(phone_id, String::new(), 0).await.is_err());
    assert!(tablet.offer_communication(phone_id, "dial".into(), "+1 202 555 0100".into(), String::new()).await.is_err());
    phone.set_native_permission(tablet_id, "communications", true).unwrap();
    assert!(tablet.offer_communication(phone_id, "dial".into(), "*123#".into(), String::new()).await.is_err());
    tablet.offer_communication(phone_id, "dial".into(), "+1 202 555 0100".into(), String::new()).await.unwrap();
    let offer = phone.snapshot().pending_communications.pop().unwrap();
    assert_eq!(offer.from_peer, tablet_id.to_hex());
    assert_eq!(offer.action, "dial");
    assert_eq!(phone.take_communication_offer(&offer.offer_id, true).unwrap().phone_number, "+1 202 555 0100");
    assert!(phone.take_communication_offer(&offer.offer_id, true).is_err());
    tablet.offer_communication(phone_id, "message".into(), "+1 202 555 0100".into(), "Synthetic draft".into()).await.unwrap();
    let offer = phone.snapshot().pending_communications.pop().unwrap();
    phone.set_native_permission(tablet_id, "communications", false).unwrap();
    assert!(phone.take_communication_offer(&offer.offer_id, true).is_err());
    assert!(phone.snapshot().pending_communications.is_empty());

    // A viewer must explicitly request the exact authenticated source session before packets flow.
    assert!(phone.start_screen_source("00000000000000000000000000000000", 640, 480).await.is_err());
    let media_id = tablet.request_screen_mirror(phone_id, 640, 480, 20, 1000).await.unwrap();
    assert_eq!(phone.snapshot().media_sessions[0].state, "pending");
    assert!(tablet.take_screen_packets(&media_id).is_empty());
    phone.start_screen_source(&media_id, 640, 480).await.unwrap();
    phone.send_screen_packet(&media_id, 0, 1000, true, vec![1, 2, 3, 4]).await.unwrap();
    phone.send_screen_packet(&media_id, 1, 2000, false, vec![5, 6, 7]).await.unwrap();
    let packets = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if tablet.snapshot().media_sessions[0].frames == 2 { break tablet.take_screen_packets(&media_id); }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }).await.unwrap();
    assert_eq!(packets.len(), 2);
    assert_eq!(packets[0].encoded, vec![1, 2, 3, 4]);
    assert_eq!(packets[1].sequence, 1);
    tablet.stop_media_session(&media_id);
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if phone.snapshot().media_sessions[0].state == "stopped" { break; }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }).await.unwrap();
    assert!(phone.send_screen_packet(&media_id, 2, 3000, false, vec![8]).await.is_err());

    // Native permissions require receiving-device approval.
    assert!(phone.send_ring(tablet.local_peer_id(), true).await.is_err());
    tablet.set_native_permission(phone.local_peer_id(), "ring", true).unwrap();
    // Ring completion waits for the actual platform executor.
    let sender = phone.clone();
    let target_id = tablet.local_peer_id();
    let ring = tokio::spawn(async move { sender.send_ring(target_id, true).await });
    let request = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Some(request) = tablet.try_take_native_action() { break request; }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }).await.unwrap();
    assert!(matches!(request.action, NativeAction::Ring { duration_seconds: 30, .. }));
    assert!(!ring.is_finished());
    assert!(tablet.complete_native_action(&request.request_id, Ok(())));
    ring.await.unwrap().unwrap();
    let sender = phone.clone();
    let failed_ring = tokio::spawn(async move { sender.send_ring(target_id, true).await });
    let request = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Some(request) = tablet.try_take_native_action() { break request; }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }).await.unwrap();
    assert!(tablet.complete_native_action(&request.request_id, Err(unify_types::UnifyError::OsRestricted("test native error".into()))));
    assert!(failed_ring.await.unwrap().is_err());


    assert!(phone.send_clipboard(target_id, "clipboard test").await.is_err());
    tablet.set_native_permission(phone.local_peer_id(), "clipboard", true).unwrap();
    tablet.set_clipboard_paused(true).unwrap();
    assert!(phone.send_clipboard(target_id, "clipboard test").await.is_err());
    tablet.set_clipboard_paused(false).unwrap();
    let sender = phone.clone();
    let clip = tokio::spawn(async move { sender.send_clipboard(target_id, "clipboard test").await });
    let request = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Some(request) = tablet.try_take_native_action() { break request; }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }).await.unwrap();
    assert!(matches!(request.action, NativeAction::Clipboard { ref text } if text == "clipboard test"));
    assert!(!clip.is_finished());
    assert!(tablet.complete_native_action(&request.request_id, Ok(())));
    clip.await.unwrap().unwrap();
    tablet.set_native_permission(phone.local_peer_id(), "clipboard", false).unwrap();
    assert!(phone.send_clipboard(target_id, "clipboard test").await.is_err());

    assert!(phone.send_handoff_url(target_id, "https://example.com").await.is_err());
    tablet.set_native_permission(phone.local_peer_id(), "handoff", true).unwrap();
    assert!(phone.send_handoff_url(target_id, "file:///etc/passwd").await.is_err());
    phone.send_handoff_url(target_id, "https://example.com/unify").await.unwrap();
    let offer = tablet.snapshot().pending_handoffs.pop().unwrap();
    assert_eq!(tablet.handoff_url(&offer.activity_id).unwrap(), "https://example.com/unify");
    tablet.resolve_handoff(&offer.activity_id, false).unwrap();
    assert!(tablet.snapshot().pending_handoffs.is_empty());
    assert!(tablet.handoff_url(&offer.activity_id).is_err());

    assert!(phone.send_media_command(target_id, "vol_up").await.is_err());
    tablet.set_native_permission(phone.local_peer_id(), "media", true).unwrap();
    assert!(phone.send_media_command(target_id, "unknown").await.is_err());
    let sender = phone.clone();
    let media = tokio::spawn(async move { sender.send_media_command(target_id, "vol_up").await });
    let request = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Some(request) = tablet.try_take_native_action() { break request; }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }).await.unwrap();
    assert!(matches!(request.action, NativeAction::Media { ref command } if command == "vol_up"));
    assert!(!media.is_finished());
    assert!(tablet.complete_native_action(&request.request_id, Ok(())));
    media.await.unwrap().unwrap();

    let mut notification = unify_protocol::v1::NotificationEvent {
        notification_id: vec![5; 16], revision: 1, app_label: "Test app".into(),
        title: "Test notification".into(), preview_text: "A test preview".into(), ..Default::default()
    };
    assert!(phone.send_notification(target_id, notification.clone()).await.is_err());
    tablet.set_native_permission(phone.local_peer_id(), "notifications", true).unwrap();
    phone.send_notification(target_id, notification.clone()).await.unwrap();
    assert_eq!(tablet.snapshot().forwarded_notifications[0].title, "Test notification");
    notification.revision = 2;
    notification.title = "Updated notification".into();
    phone.send_notification(target_id, notification.clone()).await.unwrap();
    notification.revision = 1;
    notification.title = "Stale notification".into();
    phone.send_notification(target_id, notification.clone()).await.unwrap();
    assert_eq!(tablet.snapshot().forwarded_notifications[0].title, "Updated notification");
    notification.revision = 3;
    notification.removed = true;
    phone.send_notification(target_id, notification).await.unwrap();
    assert!(tablet.snapshot().forwarded_notifications.is_empty());

    phone.update_local_health(Some(63), true, Some((10_000, 20_000)));
    assert!(phone.publish_local_health(target_id).await.is_err());
    tablet.set_native_permission(phone.local_peer_id(), "health", true).unwrap();
    phone.publish_local_health(target_id).await.unwrap();
    let health = tablet.snapshot().trusted_peers[0].health.clone().unwrap();
    assert_eq!(health.battery_percent, Some(63));
    assert_eq!(health.charging, Some(true));
    assert_eq!(health.storage_free_bytes, Some(10_000));
    tablet.set_native_permission(phone.local_peer_id(), "health", false).unwrap();
    assert!(tablet.snapshot().trusted_peers[0].health.is_none());

    // 3. Pair PC with Phone and Tablet simultaneously.
    let mut pc_rx = pc.subscribe();
    let (p_pc_view, p_pc_task) = phone.request_pairing(format!("127.0.0.1:{pc_port}")).await.unwrap();
    let (pc_req_id, pc_sas) = wait_for_incoming_pairing(&mut pc_rx).await;
    assert_eq!(p_pc_view.sas_code, pc_sas);
    phone.accept_pairing(&p_pc_view.request_id).unwrap();
    pc.accept_pairing(&pc_req_id).unwrap();
    let _ = p_pc_task.await.unwrap().unwrap();

    let (t_pc_view, t_pc_task) = tablet.request_pairing(format!("127.0.0.1:{pc_port}")).await.unwrap();
    let (pc_req_id2, pc_sas2) = wait_for_incoming_pairing(&mut pc_rx).await;
    assert_eq!(t_pc_view.sas_code, pc_sas2);
    tablet.accept_pairing(&t_pc_view.request_id).unwrap();
    pc.accept_pairing(&pc_req_id2).unwrap();
    let _ = t_pc_task.await.unwrap().unwrap();

    assert_eq!(pc.snapshot().trusted_peers.len(), 2);

    // Audio uses its own negotiated sample format on the same secure stream transport.
    let audio_id = tablet.request_audio(pc.local_peer_id(), false).await.unwrap();
    assert!(pc.start_audio_source(&audio_id, 1).await.is_err());
    pc.start_audio_source(&audio_id, 2).await.unwrap();
    assert!(pc.send_audio_packet(&audio_id, 0, 0, vec![0; 100]).await.is_err());
    let stereo: Vec<u8> = (0..960).flat_map(|sample| {
        let value = ((sample as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 5000.0) as i16;
        [value.to_le_bytes(), value.to_le_bytes()].concat()
    }).collect();
    pc.send_audio_packet(&audio_id, 0, 0, stereo.clone()).await.unwrap();
    let received = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let packets = tablet.take_audio_packets(&audio_id);
            if !packets.is_empty() { break packets; }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }).await.unwrap();
    assert_eq!(received[0].encoded, stereo);
    tablet.cancel_media_session(&audio_id).await;
    let mic_id = pc.request_audio(phone.local_peer_id(), true).await.unwrap();
    phone.start_audio_source(&mic_id, 1).await.unwrap();
    let mono = vec![0x12; 1920];
    phone.send_audio_packet(&mic_id, 0, 0, mono.clone()).await.unwrap();
    let received = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let packets = pc.take_audio_packets(&mic_id);
            if !packets.is_empty() { break packets; }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }).await.unwrap();
    assert_eq!(received[0].encoded, mono);
    pc.cancel_media_session(&mic_id).await;

    // A cached endpoint can point to another trusted peer after a network change.
    phone.set_peer_endpoint(pc.local_peer_id(), format!("127.0.0.1:{tablet_port}"));
    assert!(phone.send_note(pc.local_peer_id(), "wrong recipient").await.is_err());
    assert_eq!(tablet.list_notes(10).unwrap().len(), 1);
    phone.set_peer_endpoint(pc.local_peer_id(), format!("127.0.0.1:{pc_port}"));

    // 4. Stop Windows PC completely — confirm Phone <-> Tablet continues working!
    pc.stop().await;
    assert_eq!(pc.availability(), AvailabilityMode::Offline);
    assert_eq!(tablet.snapshot().trusted_peers.iter().find(|p| p.peer_id == phone.local_peer_id().to_hex()).unwrap().last_endpoint.as_deref(), Some(format!("127.0.0.1:{phone_port}").as_str()));
    tablet.send_note(phone.local_peer_id(), "tablet reply while pc offline").await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let phone_notes = phone.list_notes(10).unwrap();
    assert_eq!(phone_notes[0].body, "tablet reply while pc offline");

    // 5. Revoke Phone on Tablet — Phone's next message MUST be rejected immediately!
    tablet.revoke_peer(&phone.local_peer_id()).unwrap();
    let err = phone.send_note(tablet.local_peer_id(), "should be rejected").await;
    assert!(err.is_err(), "revoked peer must not be able to send messages");

    // 6. Reject a pairing request — no trust persisted.
    let rogue = PeerRuntime::open_in_memory("Rogue Device", "phone", base.join("rogue")).unwrap();
    let _ = rogue.start("127.0.0.1:0").await.unwrap();
    let (r_view, r_task) = rogue.request_pairing(format!("127.0.0.1:{tablet_port}")).await.unwrap();
    let (t_rogue_req, _) = wait_for_incoming_pairing(&mut tablet_rx).await;
    rogue.accept_pairing(&r_view.request_id).unwrap();
    tablet.reject_pairing(&t_rogue_req).unwrap();
    assert!(r_task.await.unwrap().is_err());

    phone.stop().await;
    tablet.stop().await;
    rogue.stop().await;
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn persistent_peer_reconnects_after_restart_and_endpoint_change() {
    let base = std::env::temp_dir().join(format!("unify_p2p_reconn_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let phone_db = base.join("phone").join("unify.db");
    let tablet_db = base.join("tablet").join("unify.db");

    let phone = PeerRuntime::open(&phone_db, "Phone", "phone", base.join("phone_rx")).unwrap();
    let tablet = PeerRuntime::open(&tablet_db, "Tablet", "tablet", base.join("tablet_rx")).unwrap();
    let _ = phone.start("127.0.0.1:0").await.unwrap();
    let tablet_port_1 = tablet.start("127.0.0.1:0").await.unwrap();

    // Pair once
    let mut t_rx = tablet.subscribe();
    let (p_view, p_task) = phone.request_pairing(format!("127.0.0.1:{tablet_port_1}")).await.unwrap();
    let (t_req, t_sas) = wait_for_incoming_pairing(&mut t_rx).await;
    assert_eq!(p_view.sas_code, t_sas);
    phone.accept_pairing(&p_view.request_id).unwrap();
    tablet.accept_pairing(&t_req).unwrap();
    let tablet_id = p_task.await.unwrap().unwrap();

    // Verify capability matrix for Android <-> Android excludes Windows-only features
    let caps = phone.snapshot().trusted_peers[0].supported_features.clone();
    assert!(caps.contains(&"file_transfer".to_string()));
    assert!(!caps.contains(&"extended_display_host_experimental".to_string()));

    // Route hints are stored encrypted and expire independently of trust.
    let route_db = unify_db::Database::open(&phone_db).unwrap();
    let now = chrono::Utc::now().timestamp_millis();
    let encrypted = route_db.authenticated_route(&tablet_id, now).unwrap().unwrap();
    let plain = format!("127.0.0.1:{tablet_port_1}");
    assert!(!encrypted.windows(plain.len()).any(|bytes| bytes == plain.as_bytes()));
    assert!(route_db.authenticated_route(&tablet_id, now + 8 * 24 * 60 * 60 * 1000).unwrap().is_none());
    drop(route_db);

    tablet.set_native_permission(phone.local_peer_id(), "handoff", true).unwrap();
    phone.send_handoff_url(tablet_id, "https://example.com/persist").await.unwrap();
    let handoff_id = tablet.snapshot().pending_handoffs[0].activity_id.clone();
    let sync_target = base.join("persisted-target");
    fs::create_dir_all(&sync_target).unwrap();
    tablet.set_sync_destination(phone.local_peer_id(), Some(&sync_target)).unwrap();
    let encrypted_target = unify_db::Database::open(&tablet_db).unwrap().sync_destination(&phone.local_peer_id()).unwrap().unwrap();
    let clear_target = sync_target.canonicalize().unwrap().to_string_lossy().into_owned();
    assert!(!encrypted_target.windows(clear_target.len()).any(|bytes| bytes == clear_target.as_bytes()));

    // Restart BOTH devices; Tablet binds a DIFFERENT port (simulating IP/port change)
    phone.stop().await;
    tablet.stop().await;
    drop(phone);
    drop(tablet);

    let phone2 = PeerRuntime::open(&phone_db, "Phone", "phone", base.join("phone_rx")).unwrap();
    let tablet2 = PeerRuntime::open(&tablet_db, "Tablet", "tablet", base.join("tablet_rx")).unwrap();
    assert_eq!(phone2.snapshot().trusted_peers[0].last_endpoint.as_deref(), Some(format!("127.0.0.1:{tablet_port_1}").as_str()));
    assert!(!phone2.snapshot().trusted_peers[0].online);
    assert_eq!(tablet2.handoff_url(&handoff_id).unwrap(), "https://example.com/persist");
    assert_eq!(tablet2.snapshot().trusted_peers[0].sync_destination.as_deref(), Some(clear_target.as_str()));
    tablet2.resolve_handoff(&handoff_id, false).unwrap();
    let _ = phone2.start("127.0.0.1:0").await.unwrap();
    let tablet_port_2 = tablet2.start("127.0.0.1:0").await.unwrap();
    assert_ne!(tablet_port_1, tablet_port_2);

    // A fresh untrusted discovery hint is authenticated against the stored certificate.
    phone2.register_discovered(DiscoveredPeer {
        temp_id: "restarted-tablet".into(),
        display_name: "Tablet".into(),
        device_type: "tablet".into(),
        host: "127.0.0.1".into(),
        port: tablet_port_2,
        last_seen_ms: chrono::Utc::now().timestamp_millis(),
        protocol_major: 1,
    });
    tokio::time::timeout(Duration::from_secs(12), async {
        loop {
            let snapshot = phone2.snapshot();
            if snapshot.trusted_peers[0].online && snapshot.trusted_peers[0].last_endpoint.as_deref() == Some(format!("127.0.0.1:{tablet_port_2}").as_str()) { break; }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }).await.expect("automatically authenticate discovered peer after restart");
    phone2.set_native_permission(tablet_id, "health_share", true).unwrap();
    tablet2.set_native_permission(phone2.local_peer_id(), "health", true).unwrap();
    phone2.update_local_health(Some(75), false, None);
    phone2.send_note(tablet_id, "survived restart and port change").await.unwrap();
    let sync_source = base.join("persisted-source");
    fs::create_dir_all(&sync_source).unwrap();
    fs::write(sync_source.join("persist.txt"), b"persistent sync destination").unwrap();
    assert_eq!(phone2.sync_folder_to_peer(tablet_id, &sync_source).await.unwrap().copied_files, 1);
    assert_eq!(fs::read(sync_target.join("persist.txt")).unwrap(), b"persistent sync destination");
    tokio::time::timeout(Duration::from_secs(25), async {
        loop {
            if tablet2.snapshot().trusted_peers[0].health.as_ref().is_some_and(|h| h.battery_percent == Some(75)) { break; }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }).await.expect("automatic health sharing after opting in");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(tablet2.list_notes(10).unwrap()[0].body, "survived restart and port change");
    assert!(phone2.snapshot().discovered_peers.is_empty());

    phone2.revoke_peer(&tablet_id).unwrap();
    assert!(unify_db::Database::open(&phone_db).unwrap().authenticated_route(&tablet_id, chrono::Utc::now().timestamp_millis()).unwrap().is_none());
    phone2.stop().await;
    tablet2.stop().await;
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn extended_display_offer_registers_android_viewer_and_all_12_grants_work() {
    let base = std::env::temp_dir().join(format!("unify-extdisp-{}", uuid::Uuid::new_v4()));
    let pc_dir = base.join("pc");
    let tab_dir = base.join("tab");
    fs::create_dir_all(&pc_dir).unwrap();
    fs::create_dir_all(&tab_dir).unwrap();

    let pc = PeerRuntime::open(&pc_dir.join("unify.db"), "Synthetic PC", "windows", pc_dir.join("rx")).unwrap();
    let tablet = PeerRuntime::open(&tab_dir.join("unify.db"), "Synthetic Tablet", "tablet", tab_dir.join("rx")).unwrap();
    let _pc_port = pc.start("127.0.0.1:0").await.unwrap();
    let tab_port = tablet.start("127.0.0.1:0").await.unwrap();

    let (pc_req, pc_handle) = pc.request_pairing(format!("127.0.0.1:{tab_port}")).await.unwrap();
    let tab_in = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Some(p) = tablet
                .snapshot()
                .pending_pairings
                .into_iter()
                .find(|p| matches!(p.direction, unify_core::peer_runtime::PairingDirection::Incoming))
            {
                break p;
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    }).await.unwrap();
    pc.accept_pairing(&pc_req.request_id).unwrap();
    tablet.accept_pairing(&tab_in.request_id).unwrap();
    let tab_id = pc_handle.await.unwrap().unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if pc.snapshot().trusted_peers.iter().any(|p| p.peer_id == tab_id.to_hex() && p.online) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }).await.unwrap();

    // All 12 exact NATIVE_FEATURES grants must persist and revoke cleanly.
    let features = [
        "ring", "clipboard", "handoff", "media", "notifications", "files",
        "health", "health_share", "gallery", "contacts", "communications", "input",
    ];
    for feat in features {
        pc.set_native_permission(tab_id, feat, true).unwrap();
    }
    let view = pc.snapshot().trusted_peers.into_iter().find(|p| p.peer_id == tab_id.to_hex()).unwrap();
    assert_eq!(view.allowed_native_actions.len(), 12);
    pc.set_native_permission(tab_id, "input", false).unwrap();
    let view_after = pc.snapshot().trusted_peers.into_iter().find(|p| p.peer_id == tab_id.to_hex()).unwrap();
    assert!(!view_after.allowed_native_actions.iter().any(|f| f == "input"));

    let err_msg = PeerRuntime::classify_error(&unify_types::UnifyError::PermissionRequired("input".into()));
    assert!(err_msg.contains("Device Details") && err_msg.contains("input"));

    // Extended display push offer: Windows (source) -> Android tablet (viewer).
    let disp_id = pc.offer_extended_display(tab_id, 1920, 1080, 60, 6000).await.unwrap();
    let tab_disp = tablet
        .snapshot()
        .media_sessions
        .into_iter()
        .find(|s| s.session_id == disp_id)
        .expect("tablet must register windows_display as viewer without ERROR_CODE_UNSUPPORTED");
    assert_eq!(tab_disp.kind, "windows_display");
    assert_eq!(tab_disp.direction, "viewer");
    assert_eq!(tab_disp.state, "pending");

    pc.start_screen_source(&disp_id, 1920, 1080).await.unwrap();
    pc.send_screen_packet(&disp_id, 0, 1000, true, vec![0, 0, 0, 1, 0x67, 0x42, 0x00, 0x1f]).await.unwrap();
    let pkts = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if tablet.snapshot().media_sessions.iter().any(|s| s.session_id == disp_id && s.frames >= 1) {
                break tablet.take_screen_packets(&disp_id);
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    }).await.unwrap();
    assert_eq!(pkts.len(), 1);
    assert!(pkts[0].key_frame);

    pc.stop_media_session(&disp_id);
    pc.stop().await;
    tablet.stop().await;
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn pipelined_16mib_file_transfer_throughput_and_integrity() {
    let base = std::env::temp_dir().join(format!("unify-bench-{}", uuid::Uuid::new_v4()));
    let tx_dir = base.join("tx");
    let rx_dir = base.join("rx");
    fs::create_dir_all(&tx_dir).unwrap();
    fs::create_dir_all(&rx_dir).unwrap();

    let sender = PeerRuntime::open(&tx_dir.join("unify.db"), "Sender PC", "windows", tx_dir.join("in")).unwrap();
    let receiver = PeerRuntime::open(&rx_dir.join("unify.db"), "Receiver Phone", "phone", rx_dir.join("in")).unwrap();
    let _s_port = sender.start("127.0.0.1:0").await.unwrap();
    let r_port = receiver.start("127.0.0.1:0").await.unwrap();

    let (req, handle) = sender.request_pairing(format!("127.0.0.1:{r_port}")).await.unwrap();
    let incoming = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Some(p) = receiver
                .snapshot()
                .pending_pairings
                .into_iter()
                .find(|p| matches!(p.direction, unify_core::peer_runtime::PairingDirection::Incoming))
            {
                break p;
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    }).await.unwrap();
    sender.accept_pairing(&req.request_id).unwrap();
    receiver.accept_pairing(&incoming.request_id).unwrap();
    let rx_id = handle.await.unwrap().unwrap();
    receiver.set_native_permission(sender.local_peer_id(), "files", true).unwrap();

    let payload_path = base.join("sample_16mib.bin");
    let size = 16usize * 1024 * 1024;
    let mut data = vec![0u8; size];
    for (i, b) in data.iter_mut().enumerate() {
        *b = (i.wrapping_mul(31) ^ (i >> 8)) as u8;
    }
    fs::write(&payload_path, &data).unwrap();

    let started = std::time::Instant::now();
    let sent = sender.send_file(rx_id, &payload_path, "sample_16mib.bin").await.unwrap();
    let elapsed = started.elapsed();
    assert_eq!(sent, size as u64);
    let mb_s = (size as f64 / (1024.0 * 1024.0)) / elapsed.as_secs_f64().max(0.001);
    println!("PIPELINED_16MIB_TRANSFER: {:.2} MiB/s ({:?})", mb_s, elapsed);

    let received_path = rx_dir.join("in").join("sample_16mib.bin");
    assert_eq!(fs::read(&received_path).unwrap().len(), size);

    sender.stop().await;
    receiver.stop().await;
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn benchmark_small_medium_large_and_batch_transfers() {
    let base = std::env::temp_dir().join(format!("unify-bench-suite-{}", uuid::Uuid::new_v4()));
    let tx_dir = base.join("tx");
    let rx_dir = base.join("rx");
    fs::create_dir_all(&tx_dir).unwrap();
    fs::create_dir_all(&rx_dir).unwrap();

    let sender = PeerRuntime::open(&tx_dir.join("unify.db"), "Sender PC", "windows", tx_dir.join("in")).unwrap();
    let receiver = PeerRuntime::open(&rx_dir.join("unify.db"), "Receiver Phone", "phone", rx_dir.join("in")).unwrap();
    let _s_port = sender.start("127.0.0.1:0").await.unwrap();
    let r_port = receiver.start("127.0.0.1:0").await.unwrap();

    let (req, handle) = sender.request_pairing(format!("127.0.0.1:{r_port}")).await.unwrap();
    let incoming = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Some(p) = receiver
                .snapshot()
                .pending_pairings
                .into_iter()
                .find(|p| matches!(p.direction, unify_core::peer_runtime::PairingDirection::Incoming))
            {
                break p;
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    }).await.unwrap();
    sender.accept_pairing(&req.request_id).unwrap();
    receiver.accept_pairing(&incoming.request_id).unwrap();
    let rx_id = handle.await.unwrap().unwrap();
    receiver.set_native_permission(sender.local_peer_id(), "files", true).unwrap();

    // Verify configurable receive directory
    let custom_rx = base.join("custom_downloads");
    receiver.set_receive_dir(custom_rx.clone()).unwrap();
    assert_eq!(receiver.receive_dir(), custom_rx.canonicalize().unwrap());

    // 1. Small file (4 KiB)
    let small_path = base.join("small_4k.bin");
    fs::write(&small_path, vec![0x42u8; 4 * 1024]).unwrap();
    let t0 = std::time::Instant::now();
    sender.send_file(rx_id, &small_path, "small_4k.bin").await.unwrap();
    let d_small = t0.elapsed();
    assert!(custom_rx.join("small_4k.bin").is_file());

    // 2. Medium file (1 MiB)
    let med_path = base.join("med_1m.bin");
    fs::write(&med_path, vec![0xABu8; 1024 * 1024]).unwrap();
    let t1 = std::time::Instant::now();
    sender.send_file(rx_id, &med_path, "med_1m.bin").await.unwrap();
    let d_med = t1.elapsed();
    let med_mbs = 1.0 / d_med.as_secs_f64().max(0.0001);

    // 3. Batch of 20 files x 64 KiB (1.25 MiB total)
    let mut batch_paths = Vec::new();
    for i in 0..20 {
        let p = base.join(format!("batch_{i:02}.bin"));
        fs::write(&p, vec![(i as u8).wrapping_mul(17); 64 * 1024]).unwrap();
        batch_paths.push((p, format!("batch_{i:02}.bin")));
    }
    let t2 = std::time::Instant::now();
    for (p, name) in &batch_paths {
        sender.send_file(rx_id, p, name).await.unwrap();
    }
    let d_batch = t2.elapsed();
    let batch_total_mib = (20.0 * 64.0) / 1024.0;
    let batch_mbs = batch_total_mib / d_batch.as_secs_f64().max(0.0001);

    println!("BENCH_SMALL_4K: {:?}", d_small);
    println!("BENCH_MED_1M: {:.2} MiB/s ({:?})", med_mbs, d_med);
    println!("BENCH_BATCH_20x64K: {:.2} MiB/s ({:?}, 20 files)", batch_mbs, d_batch);

    sender.stop().await;
    receiver.stop().await;
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn extended_display_viewer_ready_ack_error_propagation_and_pre_first_frame_failure() {
    let base = std::env::temp_dir().join(format!("unify-display-state-{}", uuid::Uuid::new_v4()));
    let pc_dir = base.join("pc");
    let phone_dir = base.join("phone");
    let intruder_dir = base.join("other");
    fs::create_dir_all(&pc_dir).unwrap();
    fs::create_dir_all(&phone_dir).unwrap();
    fs::create_dir_all(&intruder_dir).unwrap();

    let pc = PeerRuntime::open(&pc_dir.join("unify.db"), "PC", "desktop", pc_dir.join("in")).unwrap();
    let phone = PeerRuntime::open(&phone_dir.join("unify.db"), "Phone", "phone", phone_dir.join("in")).unwrap();
    let other = PeerRuntime::open(&intruder_dir.join("unify.db"), "Other", "tablet", intruder_dir.join("in")).unwrap();
    let _pc_port = pc.start("127.0.0.1:0").await.unwrap();
    let phone_port = phone.start("127.0.0.1:0").await.unwrap();
    let other_port = other.start("127.0.0.1:0").await.unwrap();

    // Pair PC <-> Phone (NOTE: intentionally NO "input" grant!)
    let (req, handle) = pc.request_pairing(format!("127.0.0.1:{phone_port}")).await.unwrap();
    let inc = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Some(p) = phone.snapshot().pending_pairings.into_iter().find(|p| matches!(p.direction, unify_core::peer_runtime::PairingDirection::Incoming)) { break p; }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    }).await.unwrap();
    pc.accept_pairing(&req.request_id).unwrap();
    phone.accept_pairing(&inc.request_id).unwrap();
    let phone_id = handle.await.unwrap().unwrap();

    // Pair PC <-> Other tablet
    let (req2, handle2) = pc.request_pairing(format!("127.0.0.1:{other_port}")).await.unwrap();
    let inc2 = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Some(p) = other.snapshot().pending_pairings.into_iter().find(|p| matches!(p.direction, unify_core::peer_runtime::PairingDirection::Incoming)) { break p; }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    }).await.unwrap();
    pc.accept_pairing(&req2.request_id).unwrap();
    other.accept_pairing(&inc2.request_id).unwrap();
    let _other_id = handle2.await.unwrap().unwrap();

    // 1. PC-initiated offer registers phone as viewer; PC source starts with viewer_ready = false!
    let sid = pc.offer_extended_display(phone_id, 1920, 1080, 60, 6000).await.unwrap();
    assert!(!pc.is_media_viewer_ready(&sid));
    assert_eq!(phone.snapshot().media_sessions[0].session_id, sid);

    // 2. Non-owning peer MUST be rejected with NotFound (NOT TransientIo!)
    let spoof = other.send_input_command(pc.local_peer_id(), &format!("display_ready:{sid}"), 0, 0).await.unwrap_err();
    assert!(matches!(spoof, unify_types::UnifyError::NotFound(_)), "expected NotFound, got {spoof:?}");
    assert!(!pc.is_media_viewer_ready(&sid));

    // 3. Owning phone signals display_ready even WITHOUT "input" grant!
    phone.send_input_command(pc.local_peer_id(), &format!("display_ready:{sid}"), 0, 0).await.unwrap();
    assert!(pc.is_media_viewer_ready(&sid));

    // 4. Error before first frame surfaces cleanly via media_session_state & media_session_error
    pc.fail_media_session(&sid, "simulated encoder failure: nvenc busy".into());
    assert_eq!(pc.media_session_state(&sid).as_deref(), Some("failed"));
    assert_eq!(pc.media_session_error(&sid).as_deref(), Some("simulated encoder failure: nvenc busy"));

    // 5. Invalid profile returns InvalidArgument (NOT TransientIo!)
    let bad = pc.offer_extended_display(phone_id, 100, 100, 60, 6000).await.unwrap_err();
    assert!(matches!(bad, unify_types::UnifyError::InvalidArgument(_)), "expected InvalidArgument, got {bad:?}");

    pc.stop().await;
    phone.stop().await;
    other.stop().await;
    let _ = fs::remove_dir_all(&base);
}
