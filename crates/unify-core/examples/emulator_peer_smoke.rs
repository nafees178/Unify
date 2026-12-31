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
    println!("Paired. Commands: clipboard, ring, stop, note, handoff, volume-up, volume-down, allow-notifications, list-notifications, send-notification, allow-files, file, list-transfers, allow-health, list-health, share-health, quit");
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
    rt.stop().await;
    Ok(())
}
