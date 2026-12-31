use std::{fs, path::PathBuf, time::{Duration, Instant}};
use unify_core::{PeerEvent, PeerRuntime};

fn access_units(bytes: &[u8]) -> Vec<&[u8]> {
    let mut boundaries = Vec::new();
    for i in 0..bytes.len().saturating_sub(4) {
        // The fixture encoder emits four-byte start codes for AUD NALs.
        if bytes[i..i + 4] == [0, 0, 0, 1] && bytes[i + 4] & 31 == 9 { boundaries.push(i); }
    }
    if boundaries.is_empty() { return Vec::new(); }
    boundaries[0] = 0;
    boundaries.push(bytes.len());
    boundaries.windows(2).map(|range| &bytes[range[0]..range[1]]).collect()
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let source_path = PathBuf::from(args.next().ok_or("encoded input required")?);
    let output_path = PathBuf::from(args.next().ok_or("received output required")?);
    let bytes = fs::read(source_path)?;
    let frames = access_units(&bytes);
    assert!(frames.len() >= 10, "fixture must contain multiple encoded access units");
    let directory = std::env::temp_dir().join(format!("unify-media-smoke-{}", unify_types::OperationId::new().0));
    let viewer = PeerRuntime::open_in_memory("Synthetic viewer", "desktop", directory.join("viewer"))?;
    let source = PeerRuntime::open_in_memory("Synthetic source", "phone", directory.join("source"))?;
    viewer.start("127.0.0.1:0").await?;
    let port = source.start("127.0.0.1:0").await?;
    let mut events = source.subscribe();
    let (pair, task) = viewer.request_pairing(format!("127.0.0.1:{port}")).await?;
    let remote = loop { if let PeerEvent::PairingRequested { pairing } = events.recv().await? { break pairing; } };
    assert_eq!(pair.sas_code, remote.sas_code);
    viewer.accept_pairing(&pair.request_id)?;
    source.accept_pairing(&remote.request_id)?;
    let peer = task.await??;
    let session = viewer.request_screen_mirror(peer, 320, 240, 10, 1000).await?;
    source.start_screen_source(&session, 320, 240).await?;
    let start = Instant::now();
    let mut output = Vec::new();
    for (index, frame) in frames.iter().enumerate() {
        let key = frame.windows(4).any(|n| n[..3] == [0, 0, 1] && n[3] & 31 == 5);
        source.send_screen_packet(&session, index as u64, index as u64 * 100_000, key, frame.to_vec()).await?;
        let packets = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let packets = viewer.take_screen_packets(&session);
                if !packets.is_empty() { break packets; }
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        }).await?;
        for packet in packets { output.extend(packet.encoded); }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(output, bytes, "encoded stream must survive transport byte-for-byte");
    fs::write(output_path, &output)?;
    println!("Transferred {} H.264 access units, {} bytes in {} ms", frames.len(), output.len(), start.elapsed().as_millis());
    viewer.cancel_media_session(&session).await;
    source.stop().await;
    viewer.stop().await;
    fs::remove_dir_all(directory)?;
    Ok(())
}
