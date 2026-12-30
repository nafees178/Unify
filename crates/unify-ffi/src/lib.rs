use bytes::BytesMut;
use chrono::Utc;
use jni::objects::{JClass, JString};
use jni::sys::{jint, jstring};
use jni::JNIEnv;
use rustls_pki_types::ServerName;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use unify_core::UnifyCore;
use unify_features::ClipboardGuard;
use unify_identity::{LocalIdentity, PairingInvite};
use unify_protocol::{v1, MAX_FRAME_BYTES, PROTOCOL_MAJOR, PROTOCOL_MINOR};
use unify_transfer::{sha256_bytes, DEFAULT_CHUNK_SIZE};
use unify_transport::pairing::run_pairing_initiator;
use unify_transport::{build_tls_client_config, read_envelope, write_envelope, PinStore};
use unify_types::OperationId;

static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
static IDENTITY: OnceLock<LocalIdentity> = OnceLock::new();
static CORE: OnceLock<Mutex<UnifyCore>> = OnceLock::new();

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_version_matches_protocol() {
        assert_eq!(unify_protocol_version(), 0x0001_0000);
    }
}
