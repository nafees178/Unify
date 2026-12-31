use bytes::BytesMut;
use chrono::Utc;
use rustls_pki_types::ServerName;
use std::fs;
use std::path::PathBuf;
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::{TlsAcceptor, TlsConnector};
use unify_core::UnifyCore;
use unify_discovery::SERVICE_TYPE;
use unify_features::{looks_sensitive, ClipboardGuard};
use unify_identity::{LocalIdentity, PairingInvite};
use unify_protocol::{v1, MAX_FRAME_BYTES, PROTOCOL_MAJOR, PROTOCOL_MINOR};
use unify_transfer::{sha256_bytes, staging::StagedFileWriter, CollisionPolicy, DEFAULT_CHUNK_SIZE};
use unify_transport::pairing::{run_pairing_initiator, run_pairing_responder};
use unify_transport::{
    build_tls_client_config, build_tls_server_config, read_envelope, write_envelope, PinStore,
};
use unify_types::OperationId;

/// Developer & R2 live-test CLI (never provides remote shell execution, §7).
///
/// Subcommands:
///   unify-cli status
///   unify-cli demo-host <bind_addr> <output_dir> <invite_out_file>
///   unify-cli demo-send <target_addr> <invite_file> --note "hi" | --clip "text" | --file <path>
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("status");

    match cmd {
        "status" => print_status()?,
        "demo-host" => {
            let bind_addr = args.get(2).map(String::as_str).unwrap_or("127.0.0.1:42420");
            let out_dir = PathBuf::from(args.get(3).map(String::as_str).unwrap_or("AI/received"));
            let invite_file =
                PathBuf::from(args.get(4).map(String::as_str).unwrap_or("AI/invite.json"));
            run_demo_host(bind_addr, &out_dir, &invite_file).await?;
        }
        "demo-send" => {
            let target_addr = args
                .get(2)
                .ok_or("usage: unify-cli demo-send <addr> <invite_file> [--note|--clip|--file] <val>")?;
            let invite_file = PathBuf::from(
                args.get(3)
                    .ok_or("missing <invite_file>")?,
            );
            let mode = args.get(4).map(String::as_str).unwrap_or("--note");
            let value = args.get(5).map(String::as_str).unwrap_or("Hello from Unify!");
            run_demo_send(target_addr, &invite_file, mode, value).await?;
        }
        other => {
            eprintln!("Unknown command: {other}");
            eprintln!("Commands: status | demo-host | demo-send");
            std::process::exit(2);
        }
    }
    Ok(())
}

fn print_status() -> Result<(), Box<dyn std::error::Error>> {
    let core = UnifyCore::init_in_memory("unify-cli-local")?;
    let summary = serde_json::json!({
        "peer_id_short": core.identity.peer_id.short_hex(),
        "protocol": format!("{PROTOCOL_MAJOR}.{PROTOCOL_MINOR}"),
        "service_type": SERVICE_TYPE,
        "schema_version": core.db.schema_version()?,
        "module_count": core.capabilities.len(),
        "modules": core.capabilities,
    });
    println!("{}", serde_json::to_string_pretty(&summary)?);
    Ok(())
}

async fn run_demo_host(
    bind_addr: &str,
    out_dir: &PathBuf,
    invite_file: &PathBuf,
) -> Result<(), Box<dyn std::error::Error>> {
    let local = LocalIdentity::generate("unify-host")?;
    let listener = TcpListener::bind(bind_addr).await?;
    let actual_addr = listener.local_addr()?.to_string();

    let invite = PairingInvite::new(
        local.peer_id,
        actual_addr.clone(),
        Utc::now().timestamp_millis() + 10 * 60 * 1000,
    );
    if let Some(parent) = invite_file.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(invite_file, serde_json::to_string_pretty(&invite)?)?;
    fs::create_dir_all(out_dir)?;

    println!("[HOST] Listening on {actual_addr}");
    println!("[HOST] Peer ID: {}", local.peer_id.short_hex());
    println!("[HOST] Pairing invite written to {}", invite_file.display());
    println!("[HOST] Output directory: {}", out_dir.display());
    println!("[HOST] Waiting for pairing-only TLS 1.3 connection...");

    let pins = PinStore::new();
    let pairing_cfg = build_tls_server_config(&local, pins.clone(), true)?;
    let acceptor = TlsAcceptor::from(pairing_cfg);

    let (tcp, peer_sock) = listener.accept().await?;
    println!("[HOST] Incoming connection from {peer_sock}");
    let mut tls = acceptor.accept(tcp).await?;

    let outcome = run_pairing_responder(&mut tls, &local, &invite, "Unify Host", "desktop", true).await?;
    println!(
        "[HOST] Paired with {} ({}) [epoch {}]",
        outcome.remote_device_name,
        outcome.remote_peer_id.short_hex(),
        outcome.grant_epoch.0
    );

    let mut buf = BytesMut::new();
    let mut active_writer: Option<(StagedFileWriter, String, [u8; 32])> = None;

    loop {
        let env = match read_envelope(&mut tls, &mut buf, MAX_FRAME_BYTES).await {
            Ok(e) => e,
            Err(_) => {
                println!("[HOST] Peer disconnected cleanly.");
                break;
            }
        };
        match env.payload {
            Some(v1::envelope::Payload::NoteSend(note)) => {
                println!("[HOST][M20 NOTE] {}", note.body_text);
                let ack = v1::Envelope {
                    protocol_major: PROTOCOL_MAJOR,
                    protocol_minor: PROTOCOL_MINOR,
                    message_kind: v1::MessageKind::Ack as i32,
                    payload: Some(v1::envelope::Payload::NoteAck(v1::NoteAck {
                        message_id: note.message_id,
                        delivery_state: "acked".into(),
                        ack_at_ms: Utc::now().timestamp_millis(),
                    })),
                    ..Default::default()
                };
                write_envelope(&mut tls, &ack, MAX_FRAME_BYTES).await?;
            }
            Some(v1::envelope::Payload::ClipboardOffer(clip)) => {
                let text = String::from_utf8_lossy(&clip.text_payload);
                if !clip.is_manual && looks_sensitive(&text) {
                    println!("[HOST][M03 CLIP] suppressed sensitive content");
                } else {
                    println!("[HOST][M03 CLIP] ({} bytes) {}", clip.size_bytes, text);
                }
            }
            Some(v1::envelope::Payload::TransferOffer(offer)) => {
                let staging_dir = out_dir.join(".staging");
                let expected_hash: [u8; 32] = offer
                    .manifest_hash
                    .as_slice()
                    .try_into()
                    .map_err(|_| "invalid manifest hash")?;
                let writer = StagedFileWriter::create(
                    &staging_dir,
                    &hex::encode(&offer.transfer_id),
                    0,
                    offer.total_bytes,
                    offer.chunk_size as usize,
                )?;
                active_writer = Some((writer, offer.label.clone(), expected_hash));
                let accept = v1::Envelope {
                    protocol_major: PROTOCOL_MAJOR,
                    protocol_minor: PROTOCOL_MINOR,
                    message_kind: v1::MessageKind::Response as i32,
                    payload: Some(v1::envelope::Payload::TransferAccept(v1::TransferAccept {
                        transfer_id: offer.transfer_id,
                        accepted: true,
                        missing_items: vec![0],
                        reason: "ok".into(),
                    })),
                    ..Default::default()
                };
                write_envelope(&mut tls, &accept, MAX_FRAME_BYTES).await?;
                println!(
                    "[HOST][M01 OFFER] accepted '{}' ({} bytes)",
                    offer.label, offer.total_bytes
                );
            }
            Some(v1::envelope::Payload::TransferChunkData(chunk)) => {
                let hash: [u8; 32] = chunk
                    .chunk_hash
                    .as_slice()
                    .try_into()
                    .map_err(|_| "invalid chunk hash")?;
                if let Some((ref mut writer, _, _)) = active_writer {
                    writer.write_verified_chunk(chunk.chunk_index, chunk.offset, &chunk.data, &hash)?;
                    let ack = v1::Envelope {
                        protocol_major: PROTOCOL_MAJOR,
                        protocol_minor: PROTOCOL_MINOR,
                        message_kind: v1::MessageKind::Ack as i32,
                        payload: Some(v1::envelope::Payload::TransferChunkAck(v1::TransferChunkAck {
                            transfer_id: chunk.transfer_id,
                            item_id: chunk.item_id,
                            chunk_index: chunk.chunk_index,
                            ok: true,
                        })),
                        ..Default::default()
                    };
                    write_envelope(&mut tls, &ack, MAX_FRAME_BYTES).await?;
                }
            }
            Some(v1::envelope::Payload::TransferCommit(commit)) => {
                if let Some((writer, label, expected_hash)) = active_writer.take() {
                    let committed = writer.verify_and_commit(
                        out_dir,
                        &label,
                        &expected_hash,
                        CollisionPolicy::KeepBoth,
                    )?;
                    if let Some(path) = committed {
                        println!("[HOST][M01 COMMIT] SHA-256 verified! Saved -> {}", path.display());
                    }
                    let reply = v1::Envelope {
                        protocol_major: PROTOCOL_MAJOR,
                        protocol_minor: PROTOCOL_MINOR,
                        message_kind: v1::MessageKind::Ack as i32,
                        payload: Some(v1::envelope::Payload::TransferCommit(v1::TransferCommit {
                            transfer_id: commit.transfer_id,
                            verified: true,
                            committed_bytes: commit.committed_bytes,
                            error_reason: String::new(),
                        })),
                        ..Default::default()
                    };
                    write_envelope(&mut tls, &reply, MAX_FRAME_BYTES).await?;
                }
                break;
            }
            _ => {}
        }
    }
    Ok(())
}

async fn run_demo_send(
    target_addr: &str,
    invite_file: &PathBuf,
    mode: &str,
    value: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let raw = fs::read_to_string(invite_file)?;
    let invite: PairingInvite = serde_json::from_str(&raw)?;
    let local = LocalIdentity::generate("unify-sender")?;

    let pins = PinStore::new();
    let cfg = build_tls_client_config(&local, pins, true)?;
    let connector = TlsConnector::from(cfg);
    let tcp = TcpStream::connect(target_addr).await?;
    let server_name = ServerName::try_from("unify.local")?.to_owned();
    let mut tls = connector.connect(server_name, tcp).await?;

    let outcome = run_pairing_initiator(&mut tls, &local, &invite, "Unify Sender", "phone", true).await?;
    println!(
        "[SEND] Paired with {} ({}) over TLS 1.3",
        outcome.remote_device_name,
        outcome.remote_peer_id.short_hex()
    );

    let mut buf = BytesMut::new();
    match mode {
        "--note" => {
            let msg_id = OperationId::new();
            let env = v1::Envelope {
                protocol_major: PROTOCOL_MAJOR,
                protocol_minor: PROTOCOL_MINOR,
                message_kind: v1::MessageKind::Event as i32,
                payload: Some(v1::envelope::Payload::NoteSend(v1::NoteSend {
                    message_id: msg_id.as_bytes().to_vec(),
                    origin_id: local.peer_id.as_bytes().to_vec(),
                    thread_id: msg_id.as_bytes().to_vec(),
                    body_text: value.to_string(),
                    created_at_ms: Utc::now().timestamp_millis(),
                    expires_at_ms: Utc::now().timestamp_millis() + 3_600_000,
                })),
                ..Default::default()
            };
            write_envelope(&mut tls, &env, MAX_FRAME_BYTES).await?;
            let ack = read_envelope(&mut tls, &mut buf, MAX_FRAME_BYTES).await?;
            println!("[SEND][M20] Note ACK received: kind={}", ack.message_kind);
        }
        "--clip" => {
            let mut guard = ClipboardGuard::new();
            let item = guard
                .prepare_send(local.peer_id, value, true)?
                .ok_or("clipboard item suppressed")?;
            let env = v1::Envelope {
                protocol_major: PROTOCOL_MAJOR,
                protocol_minor: PROTOCOL_MINOR,
                message_kind: v1::MessageKind::Event as i32,
                payload: Some(v1::envelope::Payload::ClipboardOffer(v1::ClipboardOffer {
                    item_id: item.item_id.as_bytes().to_vec(),
                    content_hash: item.content_hash.to_vec(),
                    generation: item.generation,
                    mime_type: item.mime_type,
                    size_bytes: item.text.len() as u64,
                    text_payload: item.text.into_bytes(),
                    is_manual: true,
                })),
                ..Default::default()
            };
            write_envelope(&mut tls, &env, MAX_FRAME_BYTES).await?;
            println!("[SEND][M03] Clipboard text sent.");
        }
        "--file" => {
            let path = PathBuf::from(value);
            let data = fs::read(&path)?;
            let label = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "file.bin".into());
            let total_hash = sha256_bytes(&data);
            let tx_id = OperationId::new();

            let offer = v1::Envelope {
                protocol_major: PROTOCOL_MAJOR,
                protocol_minor: PROTOCOL_MINOR,
                message_kind: v1::MessageKind::Request as i32,
                payload: Some(v1::envelope::Payload::TransferOffer(v1::TransferOffer {
                    transfer_id: tx_id.as_bytes().to_vec(),
                    manifest_hash: total_hash.to_vec(),
                    total_bytes: data.len() as u64,
                    item_count: 1,
                    label: label.clone(),
                    chunk_size: DEFAULT_CHUNK_SIZE as u32,
                    bulk_grant_token: vec![],
                    gallery_download_id: vec![],
                    sync_transfer_id: vec![],
                })),
                ..Default::default()
            };
            write_envelope(&mut tls, &offer, MAX_FRAME_BYTES).await?;
            let _accept = read_envelope(&mut tls, &mut buf, MAX_FRAME_BYTES).await?;

            for (idx, chunk) in data.chunks(DEFAULT_CHUNK_SIZE).enumerate() {
                let offset = (idx * DEFAULT_CHUNK_SIZE) as u64;
                let chash = sha256_bytes(chunk);
                let frame = v1::Envelope {
                    protocol_major: PROTOCOL_MAJOR,
                    protocol_minor: PROTOCOL_MINOR,
                    message_kind: v1::MessageKind::Event as i32,
                    payload: Some(v1::envelope::Payload::TransferChunkData(v1::TransferChunkData {
                        transfer_id: tx_id.as_bytes().to_vec(),
                        item_id: 0,
                        chunk_index: idx as u32,
                        offset,
                        chunk_hash: chash.to_vec(),
                        data: chunk.to_vec(),
                    })),
                    ..Default::default()
                };
                write_envelope(&mut tls, &frame, MAX_FRAME_BYTES).await?;
                let _chunk_ack = read_envelope(&mut tls, &mut buf, MAX_FRAME_BYTES).await?;
            }

            let commit = v1::Envelope {
                protocol_major: PROTOCOL_MAJOR,
                protocol_minor: PROTOCOL_MINOR,
                message_kind: v1::MessageKind::Event as i32,
                payload: Some(v1::envelope::Payload::TransferCommit(v1::TransferCommit {
                    transfer_id: tx_id.as_bytes().to_vec(),
                    verified: true,
                    committed_bytes: data.len() as u64,
                    error_reason: String::new(),
                })),
                ..Default::default()
            };
            write_envelope(&mut tls, &commit, MAX_FRAME_BYTES).await?;
            let reply = read_envelope(&mut tls, &mut buf, MAX_FRAME_BYTES).await?;
            println!(
                "[SEND][M01] File '{}' ({} bytes) committed & SHA-256 verified! kind={}",
                label,
                data.len(),
                reply.message_kind
            );
        }
        other => return Err(format!("unknown mode: {other}").into()),
    }
    Ok(())
}
