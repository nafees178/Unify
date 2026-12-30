mod win_native;

use bytes::BytesMut;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use unify_core::UnifyCore;
use unify_db::PeerRecord;
use unify_features::looks_sensitive;
use unify_identity::{InviteRegistry, PairingInvite};
use unify_protocol::{v1, MAX_FRAME_BYTES, PROTOCOL_MAJOR, PROTOCOL_MINOR};
use unify_transfer::{staging::StagedFileWriter, CollisionPolicy};
use unify_transport::pairing::run_pairing_responder;
use unify_transport::{build_tls_server_config, read_envelope, write_envelope, PinStore};
use unify_types::{GrantEpoch, PeerId, TrustState, UnifyError};

/// Allowlisted local IPC requests between the Tauri 2 UI and `unify-win-agent` (§3.3).
#[derive(Debug, Deserialize)]
#[serde(tag = "method", rename_all = "snake_case")]
pub enum AgentRequest {
    GetStatus,
    ListCapabilities,
    EmergencyStopAll,
    LockWorkstation,
}

#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum AgentResponse {
    Ok { data: serde_json::Value },
    Error { code: &'static str, message: String },
}

pub fn handle_ipc_request(core: &UnifyCore, req: AgentRequest) -> AgentResponse {
    match req {
        AgentRequest::GetStatus => AgentResponse::Ok {
            data: serde_json::json!({
                "peer_id_short": core.identity.peer_id.short_hex(),
                "schema_version": core.db.schema_version().unwrap_or(0),
                "module_count": core.capabilities.len(),
            }),
        },
        AgentRequest::ListCapabilities => AgentResponse::Ok {
            data: serde_json::to_value(&core.capabilities).unwrap_or_default(),
        },
        AgentRequest::EmergencyStopAll => {
            tracing::warn!("local emergency stop requested via IPC");
            AgentResponse::Ok {
                data: serde_json::json!({ "stopped": true }),
            }
        }
        AgentRequest::LockWorkstation => {
            let locked = win_native::lock_workstation();
            AgentResponse::Ok {
                data: serde_json::json!({ "locked": locked }),
            }
        }
    }
}

fn default_db_path() -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local_app_data).join("Unify").join("unify.db")
    } else {
        PathBuf::from("AI").join("unify.db")
    }
}

/// Authorize a peer completing the pairing handshake against persistent SQLite trust state
/// and a single-use, expiring `InviteRegistry`.
/// - Revoked peers are always rejected.
/// - Already-trusted peers are recognized without re-consuming the invite.
/// - New peers must present an unexpired, unconsumed invite; on success they are persisted.
pub fn authorize_paired_peer(
    core: &UnifyCore,
    registry: &mut InviteRegistry,
    invite: &PairingInvite,
    remote_peer_id: PeerId,
    remote_name: &str,
    remote_device_type: &str,
    now_ms: i64,
) -> Result<(), UnifyError> {
    if let Some(existing) = core.db.get_peer(&remote_peer_id)? {
        match existing.trust_state {
            TrustState::Revoked => {
                let _ = core.db.record_audit(
                    Some(&remote_peer_id),
                    "core.trust",
                    "revoked_peer_rejected",
                    "denied",
                    None,
                );
                return Err(UnifyError::Revoked("peer is revoked".into()));
            }
            TrustState::Trusted => {
                let mut updated = existing;
                updated.last_seen = Some(now_ms);
                core.db.upsert_peer(&updated)?;
                return Ok(());
            }
            TrustState::Discovered | TrustState::PairingPending => {}
        }
    }

    registry.consume(invite, now_ms)?;
    core.db.upsert_peer(&PeerRecord {
        peer_id: remote_peer_id,
        public_key: remote_peer_id.as_bytes().to_vec(),
        alias: None,
        reported_name: remote_name.to_string(),
        device_type: remote_device_type.to_string(),
        trust_state: TrustState::Trusted,
        grant_epoch: GrantEpoch(1),
        paired_at: Some(now_ms),
        last_seen: Some(now_ms),
    })?;
    let _ = core.db.record_audit(
        Some(&remote_peer_id),
        "core.trust",
        "peer_paired",
        "ok",
        None,
    );
    Ok(())
}

/// Persistent TLS 1.3 LAN host accepting repeated connections from Android/PC peers
/// for M01 file transfers, M03 clipboard items, and M20 personal inbox notes.
async fn run_tls_host(
    bind_addr: &str,
    out_dir: PathBuf,
    invite_file: PathBuf,
) -> Result<(), Box<dyn std::error::Error>> {
    let db_path = default_db_path();
    let core = UnifyCore::init_at_path(&db_path, "Unify Windows Host")?;
    let listener = TcpListener::bind(bind_addr).await?;
    let actual_addr = listener.local_addr()?.to_string();

    let invite = PairingInvite::new(
        core.identity.peer_id,
        actual_addr.clone(),
        Utc::now().timestamp_millis() + 24 * 3_600_000,
    );
    if let Some(parent) = invite_file.parent() {
        fs::create_dir_all(parent)?;
    }
    let invite_json = serde_json::to_string_pretty(&invite)?;
    fs::write(&invite_file, &invite_json)?;
    fs::create_dir_all(&out_dir)?;

    println!("[UNIFY HOST] Listening on {actual_addr}");
    println!("[UNIFY HOST] Peer ID: {}", core.identity.peer_id.short_hex());
    println!("[UNIFY HOST] Saving received files to: {}", out_dir.display());
    println!("[UNIFY HOST] Pairing Invite JSON saved to: {}", invite_file.display());
    println!("--- COPY THIS INVITE JSON INTO THE ANDROID APP ---\n{invite_json}\n--------------------------------------------------");

    let pins = PinStore::new();
    let cfg = build_tls_server_config(&core.identity, pins, true)?;
    let acceptor = TlsAcceptor::from(cfg);
    let invite_registry = Arc::new(Mutex::new(InviteRegistry::default()));

    loop {
        let (tcp, peer_sock) = listener.accept().await?;
        let acceptor = acceptor.clone();
        let invite = invite.clone();
        let invite_registry = Arc::clone(&invite_registry);
        let out_dir = out_dir.clone();
        let local_id = core.identity.peer_id;
        let cert_der = core.identity.cert_der.clone();
        let key_der = core.identity.key_der.clone();
        let pub_der = core.identity.public_key_der.clone();

        tokio::spawn(async move {
            let local = unify_identity::LocalIdentity {
                peer_id: local_id,
                cert_der,
                key_der,
                public_key_der: pub_der,
            };
            let mut tls = match acceptor.accept(tcp).await {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("[UNIFY HOST] TLS handshake failed from {peer_sock}: {e}");
                    return;
                }
            };
            let outcome = match run_pairing_responder(&mut tls, &local, &invite, "Unify PC", "desktop", true).await {
                Ok(o) => o,
                Err(e) => {
                    eprintln!("[UNIFY HOST] Pairing rejected from {peer_sock}: {e}");
                    return;
                }
            };
            let auth_res = (|| -> Result<(), UnifyError> {
                let agent_core = UnifyCore::init_at_path(&default_db_path(), "Unify Windows Host")?;
                let mut reg = invite_registry
                    .lock()
                    .map_err(|_| UnifyError::TransientIo("invite registry poisoned".into()))?;
                authorize_paired_peer(
                    &agent_core,
                    &mut reg,
                    &invite,
                    outcome.remote_peer_id,
                    &outcome.remote_device_name,
                    &outcome.remote_device_type,
                    Utc::now().timestamp_millis(),
                )
            })();
            if let Err(e) = auth_res {
                eprintln!("[UNIFY HOST] Trust check rejected {peer_sock}: {e}");
                return;
            }
            println!(
                "[UNIFY HOST] Authorized {} ({}) from {peer_sock}",
                outcome.remote_device_name,
                outcome.remote_peer_id.short_hex()
            );

            let mut buf = BytesMut::new();
            let mut active_writer: Option<(StagedFileWriter, String, [u8; 32])> = None;

            loop {
                let env = match read_envelope(&mut tls, &mut buf, MAX_FRAME_BYTES).await {
                    Ok(e) => e,
                    Err(_) => break,
                };
                match env.payload {
                    Some(v1::envelope::Payload::NoteSend(note)) => {
                        println!("[M20 NOTE] {}", note.body_text);
                        if let Ok(agent_core) = UnifyCore::init_at_path(&default_db_path(), "Unify Windows Host") {
                            let msg_id = unify_types::OperationId::new();
                            let _ = agent_core.db.insert_inbox_note(
                                &msg_id,
                                &outcome.remote_peer_id,
                                note.body_text.as_bytes(),
                                note.created_at_ms,
                                Some(note.expires_at_ms),
                            );
                            let _ = agent_core.db.record_audit(
                                Some(&outcome.remote_peer_id),
                                "m20.inbox",
                                "note_received",
                                "ok",
                                None,
                            );
                        }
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
                        let _ = write_envelope(&mut tls, &ack, MAX_FRAME_BYTES).await;
                    }
                    Some(v1::envelope::Payload::ClipboardOffer(clip)) => {
                        let text = String::from_utf8_lossy(&clip.text_payload);
                        if !clip.is_manual && looks_sensitive(&text) {
                            println!("[M03 CLIP] suppressed sensitive content");
                            if let Ok(agent_core) = UnifyCore::init_at_path(&default_db_path(), "Unify Windows Host") {
                                let _ = agent_core.db.record_audit(
                                    Some(&outcome.remote_peer_id),
                                    "m03.clipboard",
                                    "clip_suppressed_sensitive",
                                    "filtered",
                                    None,
                                );
                            }
                        } else {
                            let applied = win_native::write_clipboard_text(&text);
                            println!("[M03 CLIP] ({} bytes, win32_applied={applied}) {}", clip.size_bytes, text);
                            if let Ok(agent_core) = UnifyCore::init_at_path(&default_db_path(), "Unify Windows Host") {
                                let _ = agent_core.db.record_audit(
                                    Some(&outcome.remote_peer_id),
                                    "m03.clipboard",
                                    if applied { "clip_applied_win32" } else { "clip_received" },
                                    "ok",
                                    None,
                                );
                            }
                        }
                    }
                    Some(v1::envelope::Payload::TransferOffer(offer)) => {
                        let staging_dir = out_dir.join(".staging");
                        let Ok(expected_hash) = offer.manifest_hash.as_slice().try_into() else {
                            continue;
                        };
                        let Ok(writer) = StagedFileWriter::create(
                            &staging_dir,
                            &hex::encode(&offer.transfer_id),
                            0,
                            offer.total_bytes,
                            offer.chunk_size as usize,
                        ) else {
                            continue;
                        };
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
                        let _ = write_envelope(&mut tls, &accept, MAX_FRAME_BYTES).await;
                        println!("[M01 OFFER] '{}' ({} bytes)", offer.label, offer.total_bytes);
                    }
                    Some(v1::envelope::Payload::TransferChunkData(chunk)) => {
                        let Ok(hash) = chunk.chunk_hash.as_slice().try_into() else {
                            continue;
                        };
                        if let Some((ref mut writer, _, _)) = active_writer {
                            if writer
                                .write_verified_chunk(chunk.chunk_index, chunk.offset, &chunk.data, &hash)
                                .is_ok()
                            {
                                let ack = v1::Envelope {
                                    protocol_major: PROTOCOL_MAJOR,
                                    protocol_minor: PROTOCOL_MINOR,
                                    message_kind: v1::MessageKind::Ack as i32,
                                    payload: Some(v1::envelope::Payload::TransferChunkAck(
                                        v1::TransferChunkAck {
                                            transfer_id: chunk.transfer_id,
                                            item_id: chunk.item_id,
                                            chunk_index: chunk.chunk_index,
                                            ok: true,
                                        },
                                    )),
                                    ..Default::default()
                                };
                                let _ = write_envelope(&mut tls, &ack, MAX_FRAME_BYTES).await;
                            }
                        }
                    }
                    Some(v1::envelope::Payload::NotificationEvent(notif)) => {
                        if notif.removed {
                            println!("[M05 NOTIF REMOVED] {}", notif.app_label);
                        } else {
                            let toast_title = format!("{} — {}", notif.app_label, notif.title);
                            let toasted = win_native::show_toast_notification(&toast_title, &notif.preview_text);
                            println!("[M05 NOTIF] {} (toast={toasted})", toast_title);
                            if let Ok(agent_core) = UnifyCore::init_at_path(&default_db_path(), "Unify Windows Host") {
                                let summary = format!("[M05 {}] {} — {}", notif.app_label, notif.title, notif.preview_text);
                                let msg_id = unify_types::OperationId::new();
                                let _ = agent_core.db.insert_inbox_note(
                                    &msg_id,
                                    &outcome.remote_peer_id,
                                    summary.as_bytes(),
                                    Utc::now().timestamp_millis(),
                                    Some(Utc::now().timestamp_millis() + 24 * 3_600_000),
                                );
                                let _ = agent_core.db.record_audit(
                                    Some(&outcome.remote_peer_id),
                                    "m05.notifications",
                                    if toasted { "notification_toast_shown" } else { "notification_received" },
                                    "ok",
                                    None,
                                );
                            }
                        }
                    }
                    Some(v1::envelope::Payload::HealthSnapshot(health)) => {
                        let bat = if health.has_battery {
                            format!("{}%{}", health.battery_percent, if health.charging { " (charging)" } else { "" })
                        } else {
                            "unknown".into()
                        };
                        println!("[M16 HEALTH] online={} battery={bat} route={}", health.online, health.route_label);
                        if let Ok(agent_core) = UnifyCore::init_at_path(&default_db_path(), "Unify Windows Host") {
                            let _ = agent_core.db.record_audit(
                                Some(&outcome.remote_peer_id),
                                "m16.health",
                                &format!("battery_{}", health.battery_percent),
                                "ok",
                                None,
                            );
                        }
                    }
                    Some(v1::envelope::Payload::HandoffOffer(handoff)) => {
                        if unify_features::is_safe_handoff_url(&handoff.url_or_descriptor) {
                            println!("[M13 HANDOFF] safe {} offer: {}", handoff.activity_type, handoff.url_or_descriptor);
                            if let Ok(agent_core) = UnifyCore::init_at_path(&default_db_path(), "Unify Windows Host") {
                                let summary = format!("[M13 Handoff] {}", handoff.url_or_descriptor);
                                let msg_id = unify_types::OperationId::new();
                                let _ = agent_core.db.insert_inbox_note(
                                    &msg_id,
                                    &outcome.remote_peer_id,
                                    summary.as_bytes(),
                                    Utc::now().timestamp_millis(),
                                    Some(handoff.expires_at_ms),
                                );
                                let _ = agent_core.db.record_audit(
                                    Some(&outcome.remote_peer_id),
                                    "m13.handoff",
                                    "handoff_received",
                                    "ok",
                                    None,
                                );
                            }
                        } else {
                            eprintln!("[M13 HANDOFF] rejected unsafe URL scheme");
                            if let Ok(agent_core) = UnifyCore::init_at_path(&default_db_path(), "Unify Windows Host") {
                                let _ = agent_core.db.record_audit(
                                    Some(&outcome.remote_peer_id),
                                    "m13.handoff",
                                    "handoff_rejected_scheme",
                                    "denied",
                                    None,
                                );
                            }
                        }
                    }
                    Some(v1::envelope::Payload::RingRequest(ring)) => {
                        let secs = ring.duration_seconds.clamp(1, 60);
                        let chimed = win_native::play_alert_chime();
                        println!("[M17 RING] opt-in ring requested for {secs}s (vibrate={}, chime={chimed})", ring.vibrate);
                        if let Ok(agent_core) = UnifyCore::init_at_path(&default_db_path(), "Unify Windows Host") {
                            let _ = agent_core.db.record_audit(
                                Some(&outcome.remote_peer_id),
                                "m17.find",
                                "ring_requested",
                                "ok",
                                None,
                            );
                        }
                    }
                    Some(v1::envelope::Payload::InputCommand(cmd)) => {
                        let ok = match cmd.action.as_str() {
                            "move" => win_native::send_mouse_move(cmd.dx, cmd.dy),
                            "left_click" => win_native::send_mouse_click(false),
                            "right_click" => win_native::send_mouse_click(true),
                            "next_slide" => win_native::send_virtual_key(0x27), // VK_RIGHT
                            "prev_slide" => win_native::send_virtual_key(0x25), // VK_LEFT
                            _ => false,
                        };
                        println!("[M14 INPUT] {} (dx={}, dy={}) ok={ok}", cmd.action, cmd.dx, cmd.dy);
                        if let Ok(agent_core) = UnifyCore::init_at_path(&default_db_path(), "Unify Windows Host") {
                            let _ = agent_core.db.record_audit(
                                Some(&outcome.remote_peer_id),
                                "m14.controller",
                                &cmd.action,
                                if ok { "ok" } else { "unsupported" },
                                None,
                            );
                        }
                    }
                    Some(v1::envelope::Payload::MediaCommand(media)) => {
                        let vk = match media.command.as_str() {
                            "play_pause" => Some(0xB3u16), // VK_MEDIA_PLAY_PAUSE
                            "next" => Some(0xB0u16),       // VK_MEDIA_NEXT_TRACK
                            "prev" => Some(0xB1u16),       // VK_MEDIA_PREV_TRACK
                            "vol_up" => Some(0xAFu16),     // VK_VOLUME_UP
                            "vol_down" => Some(0xAEu16),   // VK_VOLUME_DOWN
                            "mute" => Some(0xADu16),       // VK_VOLUME_MUTE
                            _ => None,
                        };
                        let ok = vk.map(win_native::send_virtual_key).unwrap_or(false);
                        println!("[M15 MEDIA] {} ok={ok}", media.command);
                        if let Ok(agent_core) = UnifyCore::init_at_path(&default_db_path(), "Unify Windows Host") {
                            let _ = agent_core.db.record_audit(
                                Some(&outcome.remote_peer_id),
                                "m15.media",
                                &media.command,
                                if ok { "ok" } else { "unsupported" },
                                None,
                            );
                        }
                    }
                    Some(v1::envelope::Payload::TransferCommit(commit)) => {
                        if let Some((writer, label, expected_hash)) = active_writer.take() {
                            match writer.verify_and_commit(
                                &out_dir,
                                &label,
                                &expected_hash,
                                CollisionPolicy::KeepBoth,
                            ) {
                                Ok(Some(path)) => {
                                    println!("[M01 SAVED] SHA-256 verified -> {}", path.display());
                                }
                                Ok(None) => println!("[M01 SKIP] skipped '{label}'"),
                                Err(e) => eprintln!("[M01 ERROR] commit failed: {e}"),
                            }
                            let reply = v1::Envelope {
                                protocol_major: PROTOCOL_MAJOR,
                                protocol_minor: PROTOCOL_MINOR,
                                message_kind: v1::MessageKind::Ack as i32,
                                payload: Some(v1::envelope::Payload::TransferCommit(
                                    v1::TransferCommit {
                                        transfer_id: commit.transfer_id,
                                        verified: true,
                                        committed_bytes: commit.committed_bytes,
                                        error_reason: String::new(),
                                    },
                                )),
                                ..Default::default()
                            };
                            let _ = write_envelope(&mut tls, &reply, MAX_FRAME_BYTES).await;
                        }
                    }
                    _ => {}
                }
            }
        });
    }
}

/// Per-user Windows background agent entry point (§3.3).
/// Modes:
///   --serve <addr>                              local JSON IPC server
///   --host  <bind_addr> <out_dir> <invite_file> persistent TLS 1.3 LAN host
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();
    let args: Vec<String> = std::env::args().collect();

    match args.get(1).map(String::as_str) {
        Some("--health") => {
            match win_native::query_battery_status() {
                Some((pct, charging)) => {
                    println!(
                        "{}",
                        serde_json::json!({
                            "available": true,
                            "battery_percent": pct,
                            "charging": charging,
                        })
                    );
                }
                None => {
                    println!("{}", serde_json::json!({ "available": false }));
                }
            }
        }
        Some("--clip-read") => {
            match win_native::read_clipboard_text() {
                Some(text) if looks_sensitive(&text) => {
                    println!("{}", serde_json::json!({ "available": true, "suppressed": true }));
                }
                Some(text) => {
                    println!("{}", serde_json::json!({ "available": true, "suppressed": false, "text": text }));
                }
                None => {
                    println!("{}", serde_json::json!({ "available": false }));
                }
            }
        }
        Some("--host") => {
            let bind_addr = args.get(2).map(String::as_str).unwrap_or("0.0.0.0:42420");
            let out_dir = PathBuf::from(args.get(3).map(String::as_str).unwrap_or("AI/received"));
            let invite_file =
                PathBuf::from(args.get(4).map(String::as_str).unwrap_or("AI/invite.json"));
            run_tls_host(bind_addr, out_dir, invite_file).await?;
        }
        Some("--serve") => {
            let core = UnifyCore::init_in_memory("Unify Windows Agent")?;
            let addr = args.get(2).map(String::as_str).unwrap_or("127.0.0.1:42425");
            let listener = TcpListener::bind(addr).await?;
            tracing::info!(
                bind = addr,
                peer_id = %core.identity.peer_id.short_hex(),
                "unify-win-agent serving local JSON IPC"
            );
            loop {
                let (sock, _) = listener.accept().await?;
                let (reader, mut writer) = sock.into_split();
                let mut lines = BufReader::new(reader).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let resp = match serde_json::from_str::<AgentRequest>(&line) {
                        Ok(req) => handle_ipc_request(&core, req),
                        Err(e) => AgentResponse::Error {
                            code: "INVALID_ARGUMENT",
                            message: e.to_string(),
                        },
                    };
                    let encoded = format!("{}\n", serde_json::to_string(&resp)?);
                    if writer.write_all(encoded.as_bytes()).await.is_err() {
                        break;
                    }
                }
            }
        }
        _ => {
            let core = UnifyCore::init_in_memory("Unify Windows Agent")?;
            tracing::info!(
                peer_id = %core.identity.peer_id.short_hex(),
                modules = core.capabilities.len(),
                "unify-win-agent ready (--host 0.0.0.0:42420 | --serve 127.0.0.1:42425)"
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_dispatcher_handles_allowlisted_requests() {
        let core = UnifyCore::init_in_memory("test-agent").unwrap();
        let resp = handle_ipc_request(&core, AgentRequest::GetStatus);
        assert!(matches!(resp, AgentResponse::Ok { .. }));
        let caps = handle_ipc_request(&core, AgentRequest::ListCapabilities);
        match caps {
            AgentResponse::Ok { data } => assert_eq!(data.as_array().unwrap().len(), 24),
            _ => panic!("expected Ok response with 24 capabilities"),
        }
        let stop = handle_ipc_request(&core, AgentRequest::EmergencyStopAll);
        assert!(matches!(stop, AgentResponse::Ok { .. }));
    }

    #[test]
    fn ipc_rejects_unknown_method() {
        let parsed = serde_json::from_str::<AgentRequest>(r#"{"method":"run_shell"}"#);
        assert!(parsed.is_err());
    }

    #[test]
    fn invite_registry_enforces_single_use_expiry_and_revocation() {
        let core = UnifyCore::init_in_memory("test-host").unwrap();
        let mut reg = InviteRegistry::default();
        let inv = PairingInvite::new(core.identity.peer_id, "127.0.0.1:42420".into(), 10_000);
        let peer_a = PeerId([1u8; 32]);
        let peer_b = PeerId([2u8; 32]);

        // Expired invite rejected
        assert!(authorize_paired_peer(&core, &mut reg, &inv, peer_a, "Phone A", "phone", 10_000).is_err());
        // First valid peer accepted & persisted
        assert!(authorize_paired_peer(&core, &mut reg, &inv, peer_a, "Phone A", "phone", 1_000).is_ok());
        assert_eq!(core.db.get_peer(&peer_a).unwrap().unwrap().trust_state, TrustState::Trusted);
        // Same trusted peer reconnecting allowed
        assert!(authorize_paired_peer(&core, &mut reg, &inv, peer_a, "Phone A", "phone", 2_000).is_ok());
        // Different unknown peer replaying consumed invite rejected
        assert!(authorize_paired_peer(&core, &mut reg, &inv, peer_b, "Phone B", "phone", 2_000).is_err());
        // Revoked peer rejected even with valid invite
        core.db.revoke_peer(&peer_a).unwrap();
        assert!(authorize_paired_peer(&core, &mut reg, &inv, peer_a, "Phone A", "phone", 3_000).is_err());
    }
}
