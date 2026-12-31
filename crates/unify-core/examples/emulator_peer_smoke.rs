use std::io::{self, BufRead};
use std::path::PathBuf;
use unify_core::{PeerEvent, PeerRuntime};
use unify_types::OperationId;

/// Manual smoke peer for an isolated Android emulator. Both sides must compare SAS.
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let qr_path = PathBuf::from(args.next().ok_or("QR output path required")?);
    let received = qr_path.with_extension("received");
    let sample = qr_path.with_extension("sample.txt");
    let gallery_sample = qr_path.with_extension("png");
    let sync_sample = qr_path.with_extension("sync.bin");
    std::fs::write(&sync_sample, vec![0x51; 2 * 1024 * 1024 + 31])?;
    std::fs::write(&sample, b"Unify emulator file transfer verification\n")?;
    let rt = PeerRuntime::open_in_memory("Unify smoke peer", "desktop", received)?;
    rt.start("127.0.0.1:0").await?;
    let mut events = rt.subscribe();
    std::fs::write(&qr_path, rt.qr_bootstrap_json("10.0.2.2", 600)?)?;
    println!("QR ready: {}", qr_path.display());
    let (request, code) = loop {
        if let PeerEvent::PairingRequested { pairing } = events.recv().await? {
            break (pairing.request_id, pairing.sas_code);
        }
    };
    println!("Compare the emulator SAS: {code}. Enter approve {code} only after comparison.");
    let stdin = io::stdin();
    let mut lines = stdin.lock().lines();
    let approval = lines.next().transpose()?.unwrap_or_default();
    if approval != format!("approve {code}") { return Err("SAS approval declined".into()); }
    rt.accept_pairing(&request)?;
    let peer = loop {
        if let PeerEvent::PairingCompleted { peer_id, .. } = events.recv().await? {
            break unify_types::PeerId::from_bytes(&hex::decode(peer_id)?)?;
        }
    };
    let native_rt = rt.clone();
    let native_gallery_sample = gallery_sample.clone();
    let native = tokio::spawn(async move {
        loop {
            if let Some(action) = native_rt.try_take_native_action() {
                if let unify_core::NativeAction::GalleryDownload { item_id, download_id } = action.action {
                    if item_id == "smoke-photo" && native_gallery_sample.is_file() {
                        native_rt.complete_native_action(&action.request_id, Ok(()));
                        let result = native_rt.send_gallery_file(peer, &item_id, hex::decode(download_id).unwrap(), &native_gallery_sample).await;
                        println!("Gallery original sent: {result:?}");
                    } else {
                        native_rt.complete_native_action(&action.request_id, Err(unify_types::UnifyError::NotFound("smoke original unavailable".into())));
                    }
                } else {
                    native_rt.complete_native_action(&action.request_id, Err(unify_types::UnifyError::Unsupported("smoke native action unavailable".into())));
                }
            } else { tokio::time::sleep(std::time::Duration::from_millis(100)).await; }
        }
    });
    println!("Paired. Commands: clipboard, ring, stop, note, handoff, volume-up, volume-down, allow-notifications, list-notifications, send-notification, allow-files, file, list-transfers, allow-health, list-health, share-health, browse-gallery, share-gallery, download-gallery, sync, sync-change, contacts, dial-offer, message-offer, mirror, mirror-read, mirror-stop, quit");
    let mut mirror_id = String::new();
    for line in lines {
        let command = line?;
        let result = match command.trim() {
            "clipboard" => rt.send_clipboard(peer, "Unify emulator clipboard verification").await,
            "ring" => rt.send_ring(peer, true).await,
            "stop" => rt.send_ring(peer, false).await,
            "note" => rt.send_note(peer, "Unify emulator note verification").await,
            "handoff" => rt.send_handoff_url(peer, "https://example.com/unify-smoke").await,
            "volume-up" => rt.send_media_command(peer, "vol_up").await,
            "volume-down" => rt.send_media_command(peer, "vol_down").await,
            "allow-notifications" => rt.set_native_permission(peer, "notifications", true),
            "allow-files" => rt.set_native_permission(peer, "files", true),
            "allow-health" => rt.set_native_permission(peer, "health", true),
            "share-health" => { rt.update_local_health(Some(68), true, Some((100_000, 200_000))); rt.publish_local_health(peer).await }
            "list-health" => { println!("{:?}", rt.snapshot().trusted_peers); continue; }
            "browse-gallery" => {
                match rt.browse_gallery(peer, 0, String::new(), String::new(), String::new()).await {
                    Ok(page) => {
                        println!("Gallery: {} photos, {} videos, {} items", page.photos, page.videos, page.total);
                        for item in page.items { println!("{} / {} / {} bytes / thumbnail {} characters", item.album, item.display_name, item.size_bytes, item.thumbnail_jpeg_base64.len()); }
                    }
                    Err(err) => println!("Gallery error: {err}"),
                }
                continue;
            }
            "share-gallery" => {
                rt.set_native_permission(peer, "gallery", true).and_then(|_| rt.set_shared_gallery(peer, vec![unify_protocol::v1::GalleryItem {
                    item_id: "smoke-photo".into(), display_name: "synthetic-gallery.png".into(), album: "Smoke test".into(),
                    mime_type: "image/png".into(), size_bytes: std::fs::metadata(&gallery_sample).map(|metadata| metadata.len()).unwrap_or(0), ..Default::default()
                }]))
            }
            "download-gallery" => {
                match rt.browse_gallery(peer, 0, String::new(), String::new(), String::new()).await {
                    Ok(page) => match page.items.into_iter().next() {
                        Some(item) => rt.request_gallery_download(peer, item).await,
                        None => Err(unify_types::UnifyError::NotFound("gallery is empty".into())),
                    },
                    Err(error) => Err(error),
                }
            }
            "mirror" => {
                match rt.request_screen_mirror(peer, 1280, 720, 20, 2000).await {
                    Ok(id) => { mirror_id = id; println!("Awaiting emulator media projection consent"); Ok(()) }
                    Err(error) => Err(error),
                }
            }
            "mirror-read" => {
                let capture = qr_path.with_extension("h264");
                let mut bytes = Vec::new();
                let mut frames = 0;
                let start = std::time::Instant::now();
                let mut started = false;
                while start.elapsed().as_secs() < 8 {
                    for packet in rt.take_screen_packets(&mirror_id) {
                        if packet.key_frame { started = true; }
                        if started { bytes.extend(packet.encoded); frames += 1; }
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
                std::fs::write(&capture, &bytes)?;
                println!("Captured {} real encoded packets, {} bytes", frames, bytes.len());
                Ok(())
            }
            "mirror-stop" => { rt.cancel_media_session(&mirror_id).await; Ok(()) }
            "contacts" => {
                match rt.browse_contacts(peer, "Unify Synthetic".into(), 0).await {
                    Ok(page) => { println!("Synthetic contacts returned: {}", page.entries.len()); Ok(()) }
                    Err(error) => Err(error),
                }
            }
            "dial-offer" => rt.offer_communication(peer, "dial".into(), "+1 202 555 0100".into(), String::new()).await,
            "message-offer" => rt.offer_communication(peer, "message".into(), "+1 202 555 0100".into(), "Synthetic Unify test draft".into()).await,
            "sync" | "sync-change" => {
                if command.trim() == "sync-change" { std::fs::write(&sync_sample, vec![0x52; 2 * 1024 * 1024 + 31])?; }
                let outcome = rt.sync_staged_file(peer, &sync_sample, "nested/synthetic-sync.bin".into()).await;
                println!("Sync outcome: {outcome:?}");
                outcome.map(|_| ())
            }
            "file" => rt.send_file(peer, &sample, "unify-smoke.txt").await.map(|_| ()),
            "list-transfers" => { println!("{:?}", rt.snapshot().transfers); continue; }

            "list-notifications" => { println!("{:?}", rt.snapshot().forwarded_notifications); continue; }
            "send-notification" => rt.send_notification(peer, unify_protocol::v1::NotificationEvent {
                notification_id: OperationId::new().as_bytes().to_vec(), revision: 1, app_label: "Unify emulator test".into(),
                title: "Synthetic notification".into(), preview_text: "Test preview".into(), ..Default::default()
            }).await,

            "quit" => break,
            _ => { println!("Unknown command"); continue; }
        };
        println!("RESULT {command}: {result:?}");
    }
    native.abort();
    rt.stop().await;
    Ok(())
}
