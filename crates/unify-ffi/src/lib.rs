use bytes::BytesMut;
use chrono::Utc;
use jni::objects::{JByteArray, JClass, JString};
use jni::sys::{jbyteArray, jint, jlong, jstring};
use jni::JNIEnv;
use rustls_pki_types::ServerName;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use unify_core::{AvailabilityMode, DiscoveredPeer, PeerRuntime, UnifyCore};
use unify_features::ClipboardGuard;
use unify_identity::{LocalIdentity, PairingInvite};
use unify_protocol::{v1, MAX_FRAME_BYTES, PROTOCOL_MAJOR, PROTOCOL_MINOR};
use unify_transfer::{sha256_bytes, DEFAULT_CHUNK_SIZE};
use unify_transport::pairing::run_pairing_initiator;
use unify_transport::{build_tls_client_config, read_envelope, write_envelope, PinStore};
use unify_types::{OperationId, PeerId};

static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
static IDENTITY: OnceLock<LocalIdentity> = OnceLock::new();
static CORE: OnceLock<Mutex<UnifyCore>> = OnceLock::new();
static PEER_RUNTIME: OnceLock<Mutex<Option<PeerRuntime>>> = OnceLock::new();
static PEER_LIFECYCLE: Mutex<()> = Mutex::new(());

fn peer_rt_slot() -> &'static Mutex<Option<PeerRuntime>> {
    PEER_RUNTIME.get_or_init(|| Mutex::new(None))
}

fn active_peer_rt() -> Result<PeerRuntime, String> {
    peer_rt_slot()
        .lock()
        .map_err(|_| "peer runtime lock poisoned".to_string())?
        .clone()
        .ok_or_else(|| "peer runtime not started".to_string())
}

fn parse_peer_id(hex_str: &str) -> Result<PeerId, String> {
    let bytes = hex::decode(hex_str.trim()).map_err(|e| format!("invalid peer_id hex: {e}"))?;
    PeerId::from_bytes(&bytes).map_err(|e| e.to_string())
}

fn runtime() -> &'static tokio::runtime::Runtime {
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime init")
    })
}

fn identity() -> Result<&'static LocalIdentity, String> {
    if let Some(id) = IDENTITY.get() {
        return Ok(id);
    }
    if let Some(core_lock) = CORE.get() {
        let id = core_lock
            .lock()
            .map_err(|_| "core lock poisoned".to_string())?
            .identity
            .clone();
        let _ = IDENTITY.set(id);
        return Ok(IDENTITY.get().expect("identity initialized"));
    }
    let id = LocalIdentity::generate("unify-android").map_err(|e| e.to_string())?;
    let _ = IDENTITY.set(id);
    Ok(IDENTITY.get().expect("identity initialized"))
}

fn jstr(env: &mut JNIEnv, input: JString) -> Result<String, String> {
    env.get_string(&input)
        .map(|s| s.into())
        .map_err(|e| format!("jni string error: {e}"))
}

fn return_jstring(env: &mut JNIEnv, value: String) -> jstring {
    env.new_string(value)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// Return packed wire protocol version `(major << 16) | minor` across C ABI.
#[unsafe(no_mangle)]
pub extern "C" fn unify_protocol_version() -> u32 {
    (PROTOCOL_MAJOR << 16) | PROTOCOL_MINOR
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeProtocolVersion(
    _env: *mut std::ffi::c_void,
    _class: *mut std::ffi::c_void,
) -> jint {
    unify_protocol_version() as jint
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeLocalPeerId(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let out = match identity() {
        Ok(id) => id.peer_id.short_hex(),
        Err(e) => format!("error:{e}"),
    };
    return_jstring(&mut env, out)
}

async fn connect_and_pair(
    target_addr: &str,
    invite_json: &str,
    device_name: &str,
) -> Result<(tokio_rustls::client::TlsStream<TcpStream>, &'static LocalIdentity), String> {
    let invite: PairingInvite =
        serde_json::from_str(invite_json).map_err(|e| format!("invalid invite JSON: {e}"))?;
    let local = identity()?;
    let pins = PinStore::new();
    let cfg = build_tls_client_config(local, pins, true).map_err(|e| e.to_string())?;
    let connector = TlsConnector::from(cfg);
    let tcp = TcpStream::connect(target_addr)
        .await
        .map_err(|e| format!("connect {target_addr} failed: {e}"))?;
    let server_name = ServerName::try_from("unify.local")
        .map_err(|e| e.to_string())?
        .to_owned();
    let mut tls = connector
        .connect(server_name, tcp)
        .await
        .map_err(|e| format!("TLS 1.3 handshake failed: {e}"))?;
    run_pairing_initiator(&mut tls, local, &invite, device_name, "phone", true)
        .await
        .map_err(|e| format!("pairing failed: {e}"))?;
    Ok((tls, local))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSendNote(
    mut env: JNIEnv,
    _class: JClass,
    target_addr: JString,
    invite_json: JString,
    body_text: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let addr = jstr(&mut env, target_addr)?;
        let inv = jstr(&mut env, invite_json)?;
        let body = jstr(&mut env, body_text)?;
        runtime().block_on(async move {
            let (mut tls, local) = connect_and_pair(&addr, &inv, "Unify Android").await?;
            let msg_id = OperationId::new();
            let now = Utc::now().timestamp_millis();
            let frame = v1::Envelope {
                protocol_major: PROTOCOL_MAJOR,
                protocol_minor: PROTOCOL_MINOR,
                message_kind: v1::MessageKind::Event as i32,
                payload: Some(v1::envelope::Payload::NoteSend(v1::NoteSend {
                    message_id: msg_id.as_bytes().to_vec(),
                    origin_id: local.peer_id.as_bytes().to_vec(),
                    thread_id: msg_id.as_bytes().to_vec(),
                    body_text: body,
                    created_at_ms: now,
                    expires_at_ms: now + 3_600_000,
                })),
                ..Default::default()
            };
            write_envelope(&mut tls, &frame, MAX_FRAME_BYTES)
                .await
                .map_err(|e| e.to_string())?;
            let mut buf = BytesMut::new();
            let ack = read_envelope(&mut tls, &mut buf, MAX_FRAME_BYTES)
                .await
                .map_err(|e| e.to_string())?;
            Ok(format!("ok:note_acked (kind={})", ack.message_kind))
        })
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSendClip(
    mut env: JNIEnv,
    _class: JClass,
    target_addr: JString,
    invite_json: JString,
    clip_text: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let addr = jstr(&mut env, target_addr)?;
        let inv = jstr(&mut env, invite_json)?;
        let text = jstr(&mut env, clip_text)?;
        runtime().block_on(async move {
            let (mut tls, local) = connect_and_pair(&addr, &inv, "Unify Android").await?;
            let mut guard = ClipboardGuard::new();
            let item = guard
                .prepare_send(local.peer_id, &text, true)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "clipboard suppressed".to_string())?;
            let frame = v1::Envelope {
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
            write_envelope(&mut tls, &frame, MAX_FRAME_BYTES)
                .await
                .map_err(|e| e.to_string())?;
            Ok("ok:clipboard_sent".to_string())
        })
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSendFile(
    mut env: JNIEnv,
    _class: JClass,
    target_addr: JString,
    invite_json: JString,
    file_path: JString,
    display_name: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let addr = jstr(&mut env, target_addr)?;
        let inv = jstr(&mut env, invite_json)?;
        let path_str = jstr(&mut env, file_path)?;
        let label = jstr(&mut env, display_name)?;
        let path = PathBuf::from(&path_str);
        let data = fs::read(&path).map_err(|e| format!("read file failed: {e}"))?;
        let total_hash = sha256_bytes(&data);
        runtime().block_on(async move {
            let (mut tls, _local) = connect_and_pair(&addr, &inv, "Unify Android").await?;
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
            write_envelope(&mut tls, &offer, MAX_FRAME_BYTES)
                .await
                .map_err(|e| e.to_string())?;
            let mut buf = BytesMut::new();
            let _accept = read_envelope(&mut tls, &mut buf, MAX_FRAME_BYTES)
                .await
                .map_err(|e| e.to_string())?;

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
                write_envelope(&mut tls, &frame, MAX_FRAME_BYTES)
                    .await
                    .map_err(|e| e.to_string())?;
                let _ack = read_envelope(&mut tls, &mut buf, MAX_FRAME_BYTES)
                    .await
                    .map_err(|e| e.to_string())?;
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
            write_envelope(&mut tls, &commit, MAX_FRAME_BYTES)
                .await
                .map_err(|e| e.to_string())?;
            let _reply = read_envelope(&mut tls, &mut buf, MAX_FRAME_BYTES)
                .await
                .map_err(|e| e.to_string())?;
            Ok(format!("ok:file_verified ({} bytes) -> {label}", data.len()))
        })
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSendHandoffUrl(
    mut env: JNIEnv,
    _class: JClass,
    target_addr: JString,
    invite_json: JString,
    url: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let addr = jstr(&mut env, target_addr)?;
        let inv = jstr(&mut env, invite_json)?;
        let raw_url = jstr(&mut env, url)?;
        if !unify_features::is_safe_handoff_url(&raw_url) {
            return Err("unsafe URL scheme rejected (only http/https allowed)".into());
        }
        runtime().block_on(async move {
            let (mut tls, _local) = connect_and_pair(&addr, &inv, "Unify Android").await?;
            let id = OperationId::new();
            let frame = v1::Envelope {
                protocol_major: PROTOCOL_MAJOR,
                protocol_minor: PROTOCOL_MINOR,
                message_kind: v1::MessageKind::Event as i32,
                payload: Some(v1::envelope::Payload::HandoffOffer(v1::HandoffOffer {
                    activity_id: id.as_bytes().to_vec(),
                    activity_type: "url".into(),
                    url_or_descriptor: raw_url,
                    expires_at_ms: Utc::now().timestamp_millis() + 600_000,
                })),
                ..Default::default()
            };
            write_envelope(&mut tls, &frame, MAX_FRAME_BYTES)
                .await
                .map_err(|e| e.to_string())?;
            Ok("ok:handoff_sent".into())
        })
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSendHealth(
    mut env: JNIEnv,
    _class: JClass,
    target_addr: JString,
    invite_json: JString,
    battery_percent: jint,
    charging: jint,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let addr = jstr(&mut env, target_addr)?;
        let inv = jstr(&mut env, invite_json)?;
        let pct = battery_percent.clamp(0, 100) as u32;
        let is_charging = charging != 0;
        runtime().block_on(async move {
            let (mut tls, _local) = connect_and_pair(&addr, &inv, "Unify Android").await?;
            let frame = v1::Envelope {
                protocol_major: PROTOCOL_MAJOR,
                protocol_minor: PROTOCOL_MINOR,
                message_kind: v1::MessageKind::Event as i32,
                payload: Some(v1::envelope::Payload::HealthSnapshot(v1::HealthSnapshot {
                    online: true,
                    has_battery: battery_percent >= 0,
                    battery_percent: pct,
                    charging: is_charging,
                    has_storage: false,
                    storage_free_bytes: 0,
                    storage_total_bytes: 0,
                    route_label: "Wi-Fi LAN".into(),
                    rtt_ms: 0,
                })),
                ..Default::default()
            };
            write_envelope(&mut tls, &frame, MAX_FRAME_BYTES)
                .await
                .map_err(|e| e.to_string())?;
            Ok(format!("ok:health_sent ({pct}%)"))
        })
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSendRing(
    mut env: JNIEnv,
    _class: JClass,
    target_addr: JString,
    invite_json: JString,
    duration_secs: jint,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let addr = jstr(&mut env, target_addr)?;
        let inv = jstr(&mut env, invite_json)?;
        let secs = duration_secs.clamp(1, 60) as u32;
        runtime().block_on(async move {
            let (mut tls, _local) = connect_and_pair(&addr, &inv, "Unify Android").await?;
            let id = OperationId::new();
            let frame = v1::Envelope {
                protocol_major: PROTOCOL_MAJOR,
                protocol_minor: PROTOCOL_MINOR,
                message_kind: v1::MessageKind::Request as i32,
                payload: Some(v1::envelope::Payload::RingRequest(v1::RingRequest {
                    request_id: id.as_bytes().to_vec(),
                    duration_seconds: secs,
                    vibrate: true,
                })),
                ..Default::default()
            };
            write_envelope(&mut tls, &frame, MAX_FRAME_BYTES)
                .await
                .map_err(|e| e.to_string())?;
            Ok(format!("ok:ring_sent ({secs}s)"))
        })
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSendNotification(
    mut env: JNIEnv,
    _class: JClass,
    target_addr: JString,
    invite_json: JString,
    app_label: JString,
    title: JString,
    preview_text: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let addr = jstr(&mut env, target_addr)?;
        let inv = jstr(&mut env, invite_json)?;
        let app = jstr(&mut env, app_label)?;
        let t = jstr(&mut env, title)?;
        let p = jstr(&mut env, preview_text)?;
        runtime().block_on(async move {
            let (mut tls, _local) = connect_and_pair(&addr, &inv, "Unify Android").await?;
            let id = OperationId::new();
            let frame = v1::Envelope {
                protocol_major: PROTOCOL_MAJOR,
                protocol_minor: PROTOCOL_MINOR,
                message_kind: v1::MessageKind::Event as i32,
                payload: Some(v1::envelope::Payload::NotificationEvent(v1::NotificationEvent {
                    notification_id: id.as_bytes().to_vec(),
                    revision: 1,
                    app_label: app,
                    title: t,
                    preview_text: p,
                    removed: false,
                    supports_reply: false,
                    action_token: String::new(),
                })),
                ..Default::default()
            };
            write_envelope(&mut tls, &frame, MAX_FRAME_BYTES)
                .await
                .map_err(|e| e.to_string())?;
            Ok("ok:notification_sent".into())
        })
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeInitStorage(
    mut env: JNIEnv,
    _class: JClass,
    db_path: JString,
    device_name: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let path_str = jstr(&mut env, db_path)?;
        let name = jstr(&mut env, device_name)?;
        if CORE.get().is_none() {
            let core = UnifyCore::init_at_path(&PathBuf::from(&path_str), &name)
                .map_err(|e| e.to_string())?;
            let _ = IDENTITY.set(core.identity.clone());
            let _ = CORE.set(Mutex::new(core));
        }
        let core = CORE
            .get()
            .ok_or_else(|| "core not initialized".to_string())?
            .lock()
            .map_err(|_| "core lock poisoned".to_string())?;
        Ok(format!("ok:storage_ready ({})", core.identity.peer_id.short_hex()))
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSaveInboxNote(
    mut env: JNIEnv,
    _class: JClass,
    body_text: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let body = jstr(&mut env, body_text)?;
        let trimmed = body.trim();
        if trimmed.is_empty() {
            return Err("note cannot be empty".into());
        }
        let core = CORE
            .get()
            .ok_or_else(|| "storage not initialized".to_string())?
            .lock()
            .map_err(|_| "core lock poisoned".to_string())?;
        let id = OperationId::new();
        let now = Utc::now().timestamp_millis();
        core.db
            .insert_inbox_note(&id, &core.identity.peer_id, trimmed.as_bytes(), now, None)
            .map_err(|e| e.to_string())?;
        Ok(format!("ok:{}", id.0))
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeListInboxNotes(
    mut env: JNIEnv,
    _class: JClass,
    limit: jint,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let core = CORE
            .get()
            .ok_or_else(|| "storage not initialized".to_string())?
            .lock()
            .map_err(|_| "core lock poisoned".to_string())?;
        let rows = core
            .db
            .list_inbox_notes(limit.clamp(1, 500) as i64)
            .map_err(|e| e.to_string())?;
        let items: Vec<serde_json::Value> = rows
            .into_iter()
            .map(|(body, created_at)| {
                serde_json::json!({
                    "text": String::from_utf8_lossy(&body),
                    "created_at_ms": created_at,
                })
            })
            .collect();
        serde_json::to_string(&items).map_err(|e| e.to_string())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|_| "[]".into()))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeListTrustedPeers(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let core = CORE
            .get()
            .ok_or_else(|| "storage not initialized".to_string())?
            .lock()
            .map_err(|_| "core lock poisoned".to_string())?;
        let peers = core.db.list_trusted_peers().map_err(|e| e.to_string())?;
        let items: Vec<serde_json::Value> = peers
            .into_iter()
            .map(|p| {
                serde_json::json!({
                    "peer_id_short": p.peer_id.short_hex(),
                    "name": p.alias.unwrap_or(p.reported_name),
                    "device_type": p.device_type,
                })
            })
            .collect();
        serde_json::to_string(&items).map_err(|e| e.to_string())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|_| "[]".into()))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSendInputCommand(
    mut env: JNIEnv,
    _class: JClass,
    target_addr: JString,
    invite_json: JString,
    action: JString,
    dx: jint,
    dy: jint,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let addr = jstr(&mut env, target_addr)?;
        let inv = jstr(&mut env, invite_json)?;
        let act = jstr(&mut env, action)?;
        runtime().block_on(async move {
            let (mut tls, _local) = connect_and_pair(&addr, &inv, "Unify Android").await?;
            let frame = v1::Envelope {
                protocol_major: PROTOCOL_MAJOR,
                protocol_minor: PROTOCOL_MINOR,
                message_kind: v1::MessageKind::Event as i32,
                payload: Some(v1::envelope::Payload::InputCommand(v1::InputCommand {
                    action: act.clone(),
                    dx,
                    dy,
                })),
                ..Default::default()
            };
            write_envelope(&mut tls, &frame, MAX_FRAME_BYTES)
                .await
                .map_err(|e| e.to_string())?;
            Ok(format!("ok:input_{act}"))
        })
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSendMediaCommand(
    mut env: JNIEnv,
    _class: JClass,
    target_addr: JString,
    invite_json: JString,
    command: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let addr = jstr(&mut env, target_addr)?;
        let inv = jstr(&mut env, invite_json)?;
        let cmd = jstr(&mut env, command)?;
        runtime().block_on(async move {
            let (mut tls, _local) = connect_and_pair(&addr, &inv, "Unify Android").await?;
            let frame = v1::Envelope {
                protocol_major: PROTOCOL_MAJOR,
                protocol_minor: PROTOCOL_MINOR,
                message_kind: v1::MessageKind::Event as i32,
                payload: Some(v1::envelope::Payload::MediaCommand(v1::MediaCommand {
                    command: cmd.clone(),
                })),
                ..Default::default()
            };
            write_envelope(&mut tls, &frame, MAX_FRAME_BYTES)
                .await
                .map_err(|e| e.to_string())?;
            Ok(format!("ok:media_{cmd}"))
        })
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeStartPeerRuntime(
    mut env: JNIEnv,
    _class: JClass,
    db_path: JString,
    device_name: JString,
    device_type: JString,
    bind_port: jint,
    receive_dir: JString,
) -> jstring {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<String, String> {
        let db = jstr(&mut env, db_path)?;
        let name = jstr(&mut env, device_name)?;
        let dtype = jstr(&mut env, device_type)?;
        let rx_dir = jstr(&mut env, receive_dir)?;
        let port = bind_port.max(0) as u16;
        let _lifecycle = PEER_LIFECYCLE.lock().map_err(|_| "peer lifecycle lock poisoned".to_string())?;
        if let Ok(rt) = active_peer_rt() {
            if rt.local_port() != 0 {
                rt.set_availability(AvailabilityMode::Available);
                let snap = rt.snapshot();
                return Ok(serde_json::json!({
                    "ok": true, "port": snap.local_port,
                    "peer_id": snap.local_peer_id, "short_id": snap.local_short_id,
                }).to_string());
            }
        }
        let rt = PeerRuntime::open(
            std::path::Path::new(&db),
            name,
            dtype,
            PathBuf::from(rx_dir),
        )
        .map_err(|e| e.to_string())?;
        let bound_port = runtime()
            .block_on(rt.start(&format!("0.0.0.0:{port}")))
            .map_err(|e| e.to_string())?;
        let snap = rt.snapshot();
        *peer_rt_slot()
            .lock()
            .map_err(|_| "peer runtime lock poisoned".to_string())? = Some(rt);
        Ok(serde_json::json!({
            "ok": true,
            "port": bound_port,
            "peer_id": snap.local_peer_id,
            "short_id": snap.local_short_id,
        })
        .to_string())
    }))
    .unwrap_or_else(|_| Err("native panic caught in PeerRuntime startup".to_string()));
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeStopPeerRuntime(
    _env: JNIEnv,
    _class: JClass,
) {
    let Ok(_lifecycle) = PEER_LIFECYCLE.lock() else { return };
    let existing = peer_rt_slot().lock().ok().and_then(|mut s| s.take());
    if let Some(rt) = existing {
        runtime().block_on(rt.stop());
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSetAvailability(
    mut env: JNIEnv,
    _class: JClass,
    mode: JString,
) {
    if let (Ok(m), Ok(rt)) = (jstr(&mut env, mode), active_peer_rt()) {
        let parsed = match m.as_str() {
            "available" => AvailabilityMode::Available,
            "paused" => AvailabilityMode::Paused,
            _ => AvailabilityMode::Offline,
        };
        rt.set_availability(parsed);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeTakeNextAction(
    mut env: JNIEnv, _class: JClass,
 ) -> jstring {
    let action = active_peer_rt().ok().and_then(|rt| rt.try_take_native_action());
    let json = action.and_then(|request| serde_json::to_string(&request).ok()).unwrap_or_default();
    return_jstring(&mut env, json)
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeCompleteAction(
    mut env: JNIEnv, _class: JClass, request_id: JString, success: jint,
 ) {
    if let (Ok(rt), Ok(id)) = (active_peer_rt(), jstr(&mut env, request_id)) {
        let result = if success != 0 { Ok(()) } else { Err(unify_types::UnifyError::OsRestricted("native action failed".into())) };
        rt.complete_native_action(&id, result);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeCompleteActionWithReason(
    mut env: JNIEnv, _class: JClass, request_id: JString, success: jint, reason: JString,
) {
    if let (Ok(rt), Ok(id)) = (active_peer_rt(), jstr(&mut env, request_id)) {
        let msg = jstr(&mut env, reason).unwrap_or_default();
        let trimmed = msg.trim();
        let sanitized: String = trimmed.chars().take(240).collect();
        let result = if success != 0 {
            Ok(())
        } else {
            Err(unify_types::UnifyError::OsRestricted(
                if sanitized.is_empty() { "native action failed".into() } else { sanitized },
            ))
        };
        rt.complete_native_action(&id, result);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSetClipboardPaused(
    mut env: JNIEnv, _class: JClass, paused: jint,
 ) -> jstring {
    let result = active_peer_rt().and_then(|rt| rt.set_clipboard_paused(paused != 0).map_err(|e| e.to_string()));
    return_jstring(&mut env, match result { Ok(()) => "ok:clipboard_pause_updated".into(), Err(e) => format!("error:{e}") })
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSetNativePermission(
    mut env: JNIEnv, _class: JClass, peer: JString, feature: JString, enabled: jint,
 ) -> jstring {
    let result = (|| -> Result<(), String> {
        let id = parse_peer_id(&jstr(&mut env, peer)?)?;
        let feature = jstr(&mut env, feature)?;
        active_peer_rt()?.set_native_permission(id, &feature, enabled != 0).map_err(|e| e.to_string())
    })();
    return_jstring(&mut env, match result { Ok(()) => "ok:permission_updated".into(), Err(e) => format!("error:{e}") })
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeGetRuntimeState(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let out = match active_peer_rt() {
        Ok(rt) => serde_json::to_string(&rt.snapshot()).unwrap_or_else(|_| "{}".into()),
        Err(_) => serde_json::json!({
            "running": false,
            "mode": "offline",
            "local_port": 0,
            "discovered_peers": [],
            "pending_pairings": [],
            "trusted_peers": [],
            "connected_peer_ids": [],
        })
        .to_string(),
    };
    return_jstring(&mut env, out)
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeOnPeerDiscovered(
    mut env: JNIEnv,
    _class: JClass,
    temp_id: JString,
    name: JString,
    device_type: JString,
    host: JString,
    port: jint,
) {
    if let (Ok(tid), Ok(n), Ok(dt), Ok(h), Ok(rt)) = (
        jstr(&mut env, temp_id),
        jstr(&mut env, name),
        jstr(&mut env, device_type),
        jstr(&mut env, host),
        active_peer_rt(),
    ) {
        rt.register_discovered(DiscoveredPeer {
            temp_id: tid,
            display_name: n,
            device_type: dt,
            host: h,
            port: port.max(0) as u16,
            last_seen_ms: Utc::now().timestamp_millis(),
            protocol_major: PROTOCOL_MAJOR,
        });
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeOnPeerLost(
    mut env: JNIEnv,
    _class: JClass,
    temp_id: JString,
) {
    if let (Ok(tid), Ok(rt)) = (jstr(&mut env, temp_id), active_peer_rt()) {
        rt.remove_discovered(&tid);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeRequestPairing(
    mut env: JNIEnv,
    _class: JClass,
    host: JString,
    port: jint,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let h = jstr(&mut env, host)?;
        let addr = format!("{h}:{}", port.max(0));
        let rt = active_peer_rt()?;
        let (view, _handle) = runtime()
            .block_on(rt.request_pairing(addr))
            .map_err(|e| e.to_string())?;
        serde_json::to_string(&view).map_err(|e| e.to_string())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeRequestQrPairing(
    mut env: JNIEnv, _class: JClass, raw: JString,
 ) -> jstring {
    let result = (|| -> Result<String, String> {
        let raw = jstr(&mut env, raw)?;
        let rt = active_peer_rt()?;
        let (view, _) = runtime().block_on(rt.request_pairing_from_qr(&raw)).map_err(|e| e.to_string())?;
        serde_json::to_string(&view).map_err(|e| e.to_string())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeAcceptPairing(
    mut env: JNIEnv,
    _class: JClass,
    req_id: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let id = jstr(&mut env, req_id)?;
        let rt = active_peer_rt()?;
        rt.accept_pairing(&id).map_err(|e| e.to_string())?;
        Ok("ok".into())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeRejectPairing(
    mut env: JNIEnv,
    _class: JClass,
    req_id: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let id = jstr(&mut env, req_id)?;
        let rt = active_peer_rt()?;
        rt.reject_pairing(&id).map_err(|e| e.to_string())?;
        Ok("ok".into())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeRevokePeer(
    mut env: JNIEnv,
    _class: JClass,
    peer_id_hex: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let id = parse_peer_id(&jstr(&mut env, peer_id_hex)?)?;
        let rt = active_peer_rt()?;
        rt.revoke_peer(&id).map_err(|e| e.to_string())?;
        Ok("ok".into())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSetPeerEndpoint(
    mut env: JNIEnv,
    _class: JClass,
    peer_id_hex: JString,
    host: JString,
    port: jint,
) {
    if let (Ok(id_hex), Ok(h), Ok(rt)) = (
        jstr(&mut env, peer_id_hex),
        jstr(&mut env, host),
        active_peer_rt(),
    ) {
        if let Ok(id) = parse_peer_id(&id_hex) {
            rt.set_peer_endpoint(id, format!("{h}:{}", port.max(0)));
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSendNoteToPeer(
    mut env: JNIEnv,
    _class: JClass,
    peer_id_hex: JString,
    body: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let id = parse_peer_id(&jstr(&mut env, peer_id_hex)?)?;
        let text = jstr(&mut env, body)?;
        let rt = active_peer_rt()?;
        runtime()
            .block_on(rt.send_note(id, &text))
            .map_err(|e| e.to_string())?;
        Ok("ok:note_sent".into())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSendClipToPeer(
    mut env: JNIEnv,
    _class: JClass,
    peer_id_hex: JString,
    text: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let id = parse_peer_id(&jstr(&mut env, peer_id_hex)?)?;
        let body = jstr(&mut env, text)?;
        let rt = active_peer_rt()?;
        runtime()
            .block_on(rt.send_clipboard(id, &body))
            .map_err(|e| e.to_string())?;
        Ok("ok:clip_sent".into())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeGetReceivedFilePath(
    mut env: JNIEnv, _class: JClass, transfer_id: JString,
 ) -> jstring {
    let result = jstr(&mut env, transfer_id).and_then(|id| active_peer_rt()?.received_file_path(&id).map(|path| path.to_string_lossy().into_owned()).map_err(|e| e.to_string()));
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSendFileToPeer(
    mut env: JNIEnv,
    _class: JClass,
    peer_id_hex: JString,
    file_path: JString,
    display_name: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let id = parse_peer_id(&jstr(&mut env, peer_id_hex)?)?;
        let path = jstr(&mut env, file_path)?;
        let name = jstr(&mut env, display_name)?;
        let rt = active_peer_rt()?;
        let bytes = runtime()
            .block_on(rt.send_file(id, std::path::Path::new(&path), &name))
            .map_err(|e| e.to_string())?;
        Ok(format!("ok:file_sent ({bytes} bytes)"))
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeRequestAudio(
    mut env: JNIEnv, _class: JClass, peer: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let peer = parse_peer_id(&jstr(&mut env, peer)?)?;
        runtime().block_on(active_peer_rt()?.request_audio(peer, false)).map_err(|e| e.to_string())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeStartAudioSource(
    mut env: JNIEnv, _class: JClass, session: JString, channels: jint,
) -> jstring {
    let result = (|| -> Result<(), String> {
        let id = jstr(&mut env, session)?;
        runtime().block_on(active_peer_rt()?.start_audio_source(&id, u32::try_from(channels).map_err(|e| e.to_string())?)).map_err(|e| e.to_string())
    })();
    return_jstring(&mut env, match result { Ok(()) => "ok".into(), Err(e) => format!("error:{e}") })
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSendAudioPacket(
    mut env: JNIEnv, _class: JClass, session: JString, sequence: jlong, timestamp: jlong, data: JByteArray,
) -> jint {
    let result = (|| -> Result<(), String> {
        let id = jstr(&mut env, session)?;
        let bytes = env.convert_byte_array(&data).map_err(|e| e.to_string())?;
        runtime().block_on(active_peer_rt()?.send_audio_packet(&id, u64::try_from(sequence).map_err(|e| e.to_string())?, u64::try_from(timestamp).map_err(|e| e.to_string())?, bytes)).map_err(|e| e.to_string())
    })();
    if result.is_ok() { 1 } else { 0 }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeTakeAudioPackets(
    mut env: JNIEnv, _class: JClass, session: JString,
) -> jbyteArray {
    let bytes = (|| -> Result<Vec<u8>, String> {
        let id = jstr(&mut env, session)?;
        Ok(active_peer_rt()?.take_audio_packets(&id).into_iter().flat_map(|packet| packet.encoded).collect())
    })().unwrap_or_default();
    env.byte_array_from_slice(&bytes).map(|array| array.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeMediaSessionAlive(
    mut env: JNIEnv, _class: JClass, session: JString,
) -> jint {
    if let (Ok(rt), Ok(id)) = (active_peer_rt(), jstr(&mut env, session)) { if rt.media_session_alive(&id) { return 1; } }
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeFailMediaSession(
    mut env: JNIEnv, _class: JClass, session: JString, message: JString,
) {
    if let (Ok(rt), Ok(id), Ok(message)) = (active_peer_rt(), jstr(&mut env, session), jstr(&mut env, message)) {
        rt.fail_media_session(&id, message.chars().take(160).collect());
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeStartScreenSource(
    mut env: JNIEnv, _class: JClass, session: JString, width: jint, height: jint,
) -> jstring {
    let result = (|| -> Result<(), String> {
        let id = jstr(&mut env, session)?;
        runtime().block_on(active_peer_rt()?.start_screen_source(&id, u32::try_from(width).map_err(|e| e.to_string())?, u32::try_from(height).map_err(|e| e.to_string())?)).map_err(|e| e.to_string())
    })();
    return_jstring(&mut env, match result { Ok(()) => "ok".into(), Err(e) => format!("error:{e}") })
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSendScreenPacket(
    mut env: JNIEnv, _class: JClass, session: JString, sequence: jlong, timestamp: jlong, key: jint, data: JByteArray,
) -> jint {
    let result = (|| -> Result<(), String> {
        let id = jstr(&mut env, session)?;
        let bytes = env.convert_byte_array(&data).map_err(|e| e.to_string())?;
        runtime().block_on(active_peer_rt()?.send_screen_packet(&id, u64::try_from(sequence).map_err(|e| e.to_string())?, u64::try_from(timestamp).map_err(|e| e.to_string())?, key != 0, bytes)).map_err(|e| e.to_string())
    })();
    if result.is_ok() { 1 } else { 0 }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeStopMediaSession(
    mut env: JNIEnv, _class: JClass, session: JString,
) {
    if let (Ok(rt), Ok(id)) = (active_peer_rt(), jstr(&mut env, session)) {
        rt.stop_media_session(&id);
        runtime().spawn(async move { rt.cancel_media_session(&id).await; });
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeMediaSessionActive(
    mut env: JNIEnv, _class: JClass, session: JString,
) -> jint {
    if let (Ok(rt), Ok(id)) = (active_peer_rt(), jstr(&mut env, session)) { if rt.media_session_active(&id) { return 1; } }
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeMediaSessionState(
    mut env: JNIEnv, _class: JClass, session: JString,
) -> jstring {
    let out = if let (Ok(rt), Ok(id)) = (active_peer_rt(), jstr(&mut env, session)) {
        rt.media_session_state(&id).unwrap_or_default()
    } else {
        String::new()
    };
    return_jstring(&mut env, out)
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeMediaSessionError(
    mut env: JNIEnv, _class: JClass, session: JString,
) -> jstring {
    let out = if let (Ok(rt), Ok(id)) = (active_peer_rt(), jstr(&mut env, session)) {
        rt.media_session_error(&id).unwrap_or_default()
    } else {
        String::new()
    };
    return_jstring(&mut env, out)
}

/// Sends an authenticated remote controller / stylus command over `PeerRuntime`.
#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSendPeerInput(
    mut env: JNIEnv,
    _class: JClass,
    peer_id_hex: JString,
    action: JString,
    dx: jint,
    dy: jint,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let peer = parse_peer_id(&jstr(&mut env, peer_id_hex)?)?;
        let act = jstr(&mut env, action)?;
        runtime()
            .block_on(active_peer_rt()?.send_input_command(peer, &act, dx, dy))
            .map_err(|e| e.to_string())?;
        Ok("ok".into())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

/// Requests an extended Windows display stream (`windows_display`) over `PeerRuntime`.
#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeRequestExtendedDisplay(
    mut env: JNIEnv,
    _class: JClass,
    peer_id_hex: JString,
    width: jint,
    height: jint,
    fps: jint,
    bitrate_kbps: jint,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let peer = parse_peer_id(&jstr(&mut env, peer_id_hex)?)?;
        runtime()
            .block_on(active_peer_rt()?.request_extended_display(
                peer,
                u32::try_from(width).map_err(|e| e.to_string())?,
                u32::try_from(height).map_err(|e| e.to_string())?,
                u32::try_from(fps).map_err(|e| e.to_string())?,
                u32::try_from(bitrate_kbps).map_err(|e| e.to_string())?,
            ))
            .map_err(|e| e.to_string())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

/// Requests an Android screen mirror stream (`android_mirror`) — works PC→Android or Android↔Android.
#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeRequestScreenMirror(
    mut env: JNIEnv,
    _class: JClass,
    peer_id_hex: JString,
    width: jint,
    height: jint,
    fps: jint,
    bitrate_kbps: jint,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let peer = parse_peer_id(&jstr(&mut env, peer_id_hex)?)?;
        runtime()
            .block_on(active_peer_rt()?.request_screen_mirror(
                peer,
                u32::try_from(width).map_err(|e| e.to_string())?,
                u32::try_from(height).map_err(|e| e.to_string())?,
                u32::try_from(fps).map_err(|e| e.to_string())?,
                u32::try_from(bitrate_kbps).map_err(|e| e.to_string())?,
            ))
            .map_err(|e| e.to_string())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

/// Requests a continuity camera stream (`android_camera`) from another peer — works Android↔Android too.
#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeRequestContinuityCamera(
    mut env: JNIEnv,
    _class: JClass,
    peer_id_hex: JString,
    width: jint,
    height: jint,
    fps: jint,
    bitrate_kbps: jint,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let peer = parse_peer_id(&jstr(&mut env, peer_id_hex)?)?;
        runtime()
            .block_on(active_peer_rt()?.request_continuity_camera(
                peer,
                u32::try_from(width).map_err(|e| e.to_string())?,
                u32::try_from(height).map_err(|e| e.to_string())?,
                u32::try_from(fps).map_err(|e| e.to_string())?,
                u32::try_from(bitrate_kbps).map_err(|e| e.to_string())?,
            ))
            .map_err(|e| e.to_string())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

/// Drains buffered H.264 Annex-B video packets for an active viewer session
/// using the same 21-byte little-endian header format as the Windows viewer.
#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeTakeScreenPackets(
    mut env: JNIEnv,
    _class: JClass,
    session: JString,
) -> jbyteArray {
    let bytes: Vec<u8> = (|| -> Result<Vec<u8>, String> {
        let id = jstr(&mut env, session)?;
        let packets = active_peer_rt()?.take_screen_packets(&id);
        let mut out = Vec::new();
        for packet in packets {
            out.extend_from_slice(&(packet.encoded.len() as u32).to_le_bytes());
            out.extend_from_slice(&packet.sequence.to_le_bytes());
            out.extend_from_slice(&packet.timestamp_us.to_le_bytes());
            out.push(u8::from(packet.key_frame));
            out.extend_from_slice(&packet.encoded);
        }
        Ok(out)
    })()
    .unwrap_or_default();
    env.byte_array_from_slice(&bytes)
        .map(|a| a.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeBrowseContacts(
    mut env: JNIEnv, _class: JClass, peer: JString, search: JString, offset: jint,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let peer_id = parse_peer_id(&jstr(&mut env, peer)?)?;
        let search = jstr(&mut env, search)?;
        let page = runtime().block_on(active_peer_rt()?.browse_contacts(peer_id, search, u32::try_from(offset).map_err(|e| e.to_string())?)).map_err(|e| e.to_string())?;
        serde_json::to_string(&page).map_err(|e| e.to_string())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeOfferCommunication(
    mut env: JNIEnv, _class: JClass, peer: JString, action: JString, phone: JString, body: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let peer_id = parse_peer_id(&jstr(&mut env, peer)?)?;
        let action = jstr(&mut env, action)?;
        let phone = jstr(&mut env, phone)?;
        let body = jstr(&mut env, body)?;
        runtime().block_on(active_peer_rt()?.offer_communication(peer_id, action, phone, body)).map_err(|e| e.to_string())?;
        Ok("ok:awaiting_phone_approval".into())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeTakeCommunicationOffer(
    mut env: JNIEnv, _class: JClass, offer: JString, accepted: jint,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let id = jstr(&mut env, offer)?;
        let offer = active_peer_rt()?.take_communication_offer(&id, accepted != 0).map_err(|e| e.to_string())?;
        serde_json::to_string(&offer).map_err(|e| e.to_string())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeContactsAuthorized(
    mut env: JNIEnv, _class: JClass, peer: JString,
) -> jint {
    let allowed = (|| -> Result<bool, String> {
        let id = parse_peer_id(&jstr(&mut env, peer)?)?;
        Ok(active_peer_rt()?.native_feature_authorized(id, "contacts"))
    })().unwrap_or(false);
    if allowed { 1 } else { 0 }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeCompleteContactQuery(
    mut env: JNIEnv, _class: JClass, request: JString, page: JString,
) {
    if let (Ok(rt), Ok(id), Ok(page)) = (active_peer_rt(), jstr(&mut env, request), jstr(&mut env, page)) {
        let result = if page.len() <= 65536 && !page.is_empty() { Ok(page) } else { Err(unify_types::UnifyError::OsRestricted("native contacts access failed".into())) };
        rt.complete_native_action_value(&id, result);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSetSyncProvider(
    mut env: JNIEnv, _class: JClass, peer: JString, root: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let id = parse_peer_id(&jstr(&mut env, peer)?)?;
        let root = jstr(&mut env, root)?;
        active_peer_rt()?.set_sync_provider(id, if root.is_empty() { None } else { Some(&root) }).map_err(|e| e.to_string())?;
        Ok("ok:sync_destination_updated".into())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSyncProviderAuthorized(
    mut env: JNIEnv, _class: JClass, peer: JString, root: JString,
) -> jint {
    let allowed = (|| -> Result<bool, String> {
        let id = parse_peer_id(&jstr(&mut env, peer)?)?;
        let root = jstr(&mut env, root)?;
        Ok(active_peer_rt()?.sync_provider_authorized(id, &root))
    })().unwrap_or(false);
    if allowed { 1 } else { 0 }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeCompleteActionValue(
    mut env: JNIEnv, _class: JClass, request: JString, value: JString,
) {
    if let (Ok(rt), Ok(id), Ok(value)) = (active_peer_rt(), jstr(&mut env, request), jstr(&mut env, value)) {
        let result = match value.as_str() {
            "needed" | "unchanged" | "copied" | "conflict" => Ok(value),
            _ => Err(unify_types::UnifyError::OsRestricted("document provider operation failed".into())),
        };
        rt.complete_native_action_value(&id, result);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSyncStagedFile(
    mut env: JNIEnv, _class: JClass, peer: JString, path: JString, relative: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let id = parse_peer_id(&jstr(&mut env, peer)?)?;
        let path = jstr(&mut env, path)?;
        let relative_path = jstr(&mut env, relative)?;
        let outcome = runtime().block_on(active_peer_rt()?.sync_staged_file(id, std::path::Path::new(&path), relative_path)).map_err(|e| e.to_string())?;
        Ok(format!("ok:{outcome:?}"))
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeGetHandoffUrl(
    mut env: JNIEnv, _class: JClass, activity_id: JString,
 ) -> jstring {
    let result = jstr(&mut env, activity_id).and_then(|id| active_peer_rt()?.handoff_url(&id).map_err(|e| e.to_string()));
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeResolveHandoff(
    mut env: JNIEnv, _class: JClass, activity_id: JString, opened: jint,
 ) -> jstring {
    let result = jstr(&mut env, activity_id).and_then(|id| active_peer_rt()?.resolve_handoff(&id, opened != 0).map_err(|e| e.to_string()));
    return_jstring(&mut env, match result { Ok(()) => "ok:handoff_resolved".into(), Err(e) => format!("error:{e}") })
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSendHandoffToPeer(
    mut env: JNIEnv,
    _class: JClass,
    peer_id_hex: JString,
    url: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let id = parse_peer_id(&jstr(&mut env, peer_id_hex)?)?;
        let u = jstr(&mut env, url)?;
        let rt = active_peer_rt()?;
        runtime()
            .block_on(rt.send_handoff_url(id, &u))
            .map_err(|e| e.to_string())?;
        Ok("ok:handoff_waiting_for_approval".into())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSendNotificationToPeer(
    mut env: JNIEnv, _class: JClass, peer: JString, notification_id: JString, revision: jni::sys::jlong, app_label: JString, title: JString, preview: JString, removed: jint,
 ) -> jstring {
    let result = (|| -> Result<String, String> {
        let id = parse_peer_id(&jstr(&mut env, peer)?)?;
        let notification_id = hex::decode(jstr(&mut env, notification_id)?).map_err(|e| e.to_string())?;
        let event = v1::NotificationEvent {
            notification_id, revision: u64::try_from(revision).map_err(|e| e.to_string())?,
            app_label: jstr(&mut env, app_label)?, title: jstr(&mut env, title)?, preview_text: jstr(&mut env, preview)?,
            removed: removed != 0, supports_reply: false, action_token: String::new(),
        };
        let rt = active_peer_rt()?;
        runtime().block_on(rt.send_notification(id, event)).map_err(|e| e.to_string())?;
        Ok("ok:notification_delivered".into())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeUpdateLocalHealth(
    _env: JNIEnv, _class: JClass, battery: jint, charging: jint, free: jni::sys::jlong, total: jni::sys::jlong,
 ) {
    if let Ok(rt) = active_peer_rt() {
        let battery = u32::try_from(battery).ok();
        let storage = u64::try_from(free).ok().zip(u64::try_from(total).ok());
        rt.update_local_health(battery, charging != 0, storage);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativePublishHealth(
    mut env: JNIEnv, _class: JClass, peer: JString,
 ) -> jstring {
    let result = (|| -> Result<String, String> {
        let id = parse_peer_id(&jstr(&mut env, peer)?)?;
        let rt = active_peer_rt()?;
        runtime().block_on(rt.publish_local_health(id)).map_err(|e| e.to_string())?;
        Ok("ok:health_delivered".into())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSetSharedGallery(
    mut env: JNIEnv, _class: JClass, peer: JString, items: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let id = parse_peer_id(&jstr(&mut env, peer)?)?;
        let items: Vec<v1::GalleryItem> = serde_json::from_str(&jstr(&mut env, items)?).map_err(|e| e.to_string())?;
        active_peer_rt()?.set_shared_gallery(id, items).map_err(|e| e.to_string())?;
        Ok("ok:gallery_shared".into())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeBrowseGallery(
    mut env: JNIEnv, _class: JClass, peer: JString, offset: jint, search: JString, album: JString, media_type: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let id = parse_peer_id(&jstr(&mut env, peer)?)?;
        let offset = u32::try_from(offset).map_err(|e| e.to_string())?;
        let search = jstr(&mut env, search)?;
        let album = jstr(&mut env, album)?;
        let media_type = jstr(&mut env, media_type)?;
        let page = runtime().block_on(active_peer_rt()?.browse_gallery(id, offset, search, album, media_type)).map_err(|e| e.to_string())?;
        serde_json::to_string(&page).map_err(|e| e.to_string())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeRequestGalleryDownload(
    mut env: JNIEnv, _class: JClass, peer: JString, item: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let id = parse_peer_id(&jstr(&mut env, peer)?)?;
        let item = serde_json::from_str(&jstr(&mut env, item)?).map_err(|e| e.to_string())?;
        runtime().block_on(active_peer_rt()?.request_gallery_download(id, item)).map_err(|e| e.to_string())?;
        Ok("ok:gallery_download_requested".into())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSendGalleryFile(
    mut env: JNIEnv, _class: JClass, peer: JString, item: JString, download: JString, path: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let id = parse_peer_id(&jstr(&mut env, peer)?)?;
        let item_id = jstr(&mut env, item)?;
        let download_id = hex::decode(jstr(&mut env, download)?).map_err(|e| e.to_string())?;
        let path = jstr(&mut env, path)?;
        let bytes = runtime().block_on(active_peer_rt()?.send_gallery_file(id, &item_id, download_id, std::path::Path::new(&path))).map_err(|e| e.to_string())?;
        Ok(format!("ok:gallery_file_sent:{bytes}"))
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSendMediaToPeer(
    mut env: JNIEnv, _class: JClass, peer: JString, command: JString,
 ) -> jstring {
    let result = (|| -> Result<String, String> {
        let id = parse_peer_id(&jstr(&mut env, peer)?)?;
        let command = jstr(&mut env, command)?;
        let rt = active_peer_rt()?;
        runtime().block_on(rt.send_media_command(id, &command)).map_err(|e| e.to_string())?;
        Ok("ok:media_command_dispatched".into())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeSendRingToPeer(
    mut env: JNIEnv,
    _class: JClass,
    peer_id_hex: JString,
    start: jint,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let id = parse_peer_id(&jstr(&mut env, peer_id_hex)?)?;
        let rt = active_peer_rt()?;
        runtime()
            .block_on(rt.send_ring(id, start != 0))
            .map_err(|e| e.to_string())?;
        Ok("ok:ring_sent".into())
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeListRuntimeNotes(
    mut env: JNIEnv,
    _class: JClass,
    limit: jint,
) -> jstring {
    let out = match active_peer_rt().and_then(|rt| rt.list_notes(limit.into()).map_err(|e| e.to_string())) {
        Ok(notes) => serde_json::to_string(&notes).unwrap_or_else(|_| "[]".into()),
        Err(_) => "[]".into(),
    };
    return_jstring(&mut env, out)
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_org_unify_bridge_UnifyCoreBridge_nativeGetQrBootstrap(
    mut env: JNIEnv,
    _class: JClass,
    host: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let h = jstr(&mut env, host)?;
        let rt = active_peer_rt()?;
        rt.qr_bootstrap_json(&h, 300)
            .map_err(|e| PeerRuntime::classify_error(&e))
    })();
    return_jstring(&mut env, result.unwrap_or_else(|e| format!("error:{e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_version_matches_protocol() {
        assert_eq!(unify_protocol_version(), 0x0001_0000);
    }
}
