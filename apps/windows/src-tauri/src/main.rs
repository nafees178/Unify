#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod audio_loopback;
mod audio_guard;
mod bitstream;
mod display_capture;
mod dpapi;
mod edge_control;
mod plugins;
mod proximity_automation;
mod remote_input;
mod system_components;
mod virtual_camera;
mod virtual_display;
mod win_toast;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use tauri::State;
use unify_core::{AvailabilityMode, NativeAction, PeerRuntime, RuntimeSnapshot, UnifyCore};
use unify_types::{Capability, OperationId, PeerId};

struct AppState {
    core: Mutex<UnifyCore>,
    peer_rt: PeerRuntime,
    tokio_rt: tokio::runtime::Runtime,
    host_proc: Mutex<Option<Child>>,
    automation: proximity_automation::SharedAutomationState,
    components: system_components::SystemComponentsService,
}

fn parse_peer_id_hex(hex_str: &str) -> Result<PeerId, String> {
    let bytes = hex::decode(hex_str.trim()).map_err(|e| format!("invalid hex peer_id: {e}"))?;
    PeerId::from_bytes(&bytes).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_runtime_state(state: State<'_, AppState>) -> Result<RuntimeSnapshot, String> {
    Ok(state.peer_rt.snapshot())
}

#[tauri::command]
fn set_availability(state: State<'_, AppState>, mode: String) -> Result<String, String> {
    let parsed = match mode.as_str() {
        "available" => AvailabilityMode::Available,
        "paused" => AvailabilityMode::Paused,
        _ => AvailabilityMode::Offline,
    };
    state.peer_rt.set_availability(parsed);
    Ok(mode)
}

#[tauri::command]
fn request_pairing(
    state: State<'_, AppState>,
    host: String,
    port: u16,
) -> Result<serde_json::Value, String> {
    let addr = format!("{}:{port}", host.trim());
    let (view, _handle) = state
        .tokio_rt
        .block_on(state.peer_rt.request_pairing(addr))
        .map_err(|e| unify_core::PeerRuntime::classify_error(&e))?;
    serde_json::to_value(view).map_err(|e| e.to_string())
}

#[tauri::command]
fn accept_pairing(state: State<'_, AppState>, req_id: String) -> Result<String, String> {
    state
        .peer_rt
        .accept_pairing(&req_id)
        .map_err(|e| e.to_string())?;
    Ok("ok".into())
}

#[tauri::command]
fn reject_pairing(state: State<'_, AppState>, req_id: String) -> Result<String, String> {
    state
        .peer_rt
        .reject_pairing(&req_id)
        .map_err(|e| e.to_string())?;
    Ok("ok".into())
}

#[tauri::command]
fn send_note_to_peer(
    state: State<'_, AppState>,
    peer_id_hex: String,
    body: String,
) -> Result<String, String> {
    let id = parse_peer_id_hex(&peer_id_hex)?;
    state
        .tokio_rt
        .block_on(state.peer_rt.send_note(id, &body))
        .map_err(|e| e.to_string())?;
    Ok("sent".into())
}

#[tauri::command]
fn send_clip_to_peer(
    state: State<'_, AppState>,
    peer_id_hex: String,
    text: String,
) -> Result<String, String> {
    let id = parse_peer_id_hex(&peer_id_hex)?;
    state
        .tokio_rt
        .block_on(state.peer_rt.send_clipboard(id, &text))
        .map_err(|e| e.to_string())?;
    Ok("sent".into())
}

#[tauri::command]
fn set_clipboard_paused(state: State<'_, AppState>, paused: bool) -> Result<(), String> {
    state.peer_rt.set_clipboard_paused(paused).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_native_permission(state: State<'_, AppState>, peer_id_hex: String, feature: String, enabled: bool) -> Result<(), String> {
    state.peer_rt.set_native_permission(parse_peer_id_hex(&peer_id_hex)?, &feature, enabled).map_err(|e| e.to_string())
}

#[tauri::command]
fn grant_recommended_permissions(state: State<'_, AppState>, peer_id_hex: String) -> Result<usize, String> {
    const RECOMMENDED: &[&str] = &[
        "files",
        "clipboard",
        "input",
        "gallery",
        "notifications",
        "media",
        "health",
        "health_share",
        "handoff",
        "ring",
    ];
    let peer = parse_peer_id_hex(&peer_id_hex)?;
    let mut granted = 0usize;
    for feature in RECOMMENDED {
        state
            .peer_rt
            .set_native_permission(peer, feature, true)
            .map_err(|e| e.to_string())?;
        granted += 1;
    }
    Ok(granted)
}

#[tauri::command]
fn send_ring_to_peer(
    state: State<'_, AppState>,
    peer_id_hex: String,
    start: bool,
) -> Result<String, String> {
    let id = parse_peer_id_hex(&peer_id_hex)?;
    state
        .tokio_rt
        .block_on(state.peer_rt.send_ring(id, start))
        .map_err(|e| e.to_string())?;
    Ok("sent".into())
}

#[tauri::command]
fn get_qr_bootstrap(state: State<'_, AppState>) -> Result<String, String> {
    let ip = unify_discovery::detect_local_ipv4()
        .map(|i| i.to_string())
        .ok_or_else(|| "no active non-loopback LAN IPv4 address detected".to_string())?;
    state
        .peer_rt
        .qr_bootstrap_json(&ip, 300)
        .map_err(|e| unify_core::PeerRuntime::classify_error(&e))
}

#[tauri::command]
fn list_local_interfaces() -> Vec<String> {
    unify_discovery::list_local_ipv4_interfaces()
        .into_iter()
        .map(|i| format!("{} ({})", i.ip, i.name))
        .collect()
}

#[tauri::command]
fn get_connection_details(state: State<'_, AppState>) -> serde_json::Value {
    let snap = state.peer_rt.snapshot();
    let ifaces = unify_discovery::list_local_ipv4_interfaces();
    let primary_ip = ifaces.first().map(|i| i.ip.clone());
    serde_json::json!({
        "device_name": snap.device_name,
        "runtime_running": snap.running,
        "local_ip": primary_ip,
        "local_port": snap.local_port,
        "interfaces": ifaces,
        "local_short_id": snap.local_short_id,
        "protocol_version": "1.0",
        "discovered_count": snap.discovered_peers.len(),
        "trusted_count": snap.trusted_peers.len(),
        "online_count": snap.trusted_peers.iter().filter(|p| p.online).count(),
        "last_error": snap.last_error,
    })
}

#[tauri::command]
async fn restart_listener(state: State<'_, AppState>) -> Result<u16, String> {
    state
        .peer_rt
        .start("0.0.0.0:0")
        .await
        .map_err(|e| unify_core::PeerRuntime::classify_error(&e))
}

#[tauri::command]
async fn diagnose_endpoint(host: String, port: u16) -> serde_json::Value {
    let addr = format!("{}:{port}", host.trim());
    let started = std::time::Instant::now();
    match tokio::time::timeout(std::time::Duration::from_secs(4), tokio::net::TcpStream::connect(&addr)).await {
        Ok(Ok(_stream)) => serde_json::json!({
            "reachable": true,
            "status": "reachable",
            "detail": format!("TCP connection to {addr} succeeded."),
            "elapsed_ms": started.elapsed().as_millis() as u64,
        }),
        Ok(Err(e)) => {
            let status = if e.kind() == std::io::ErrorKind::ConnectionRefused {
                "connection_refused"
            } else {
                "unreachable"
            };
            serde_json::json!({
                "reachable": false,
                "status": status,
                "detail": format!("Could not connect to {addr}: {e}"),
                "elapsed_ms": started.elapsed().as_millis() as u64,
            })
        }
        Err(_) => serde_json::json!({
            "reachable": false,
            "status": "timed_out",
            "detail": format!("Connection to {addr} timed out after 4s. Check same Wi-Fi network, VPN, or Windows Firewall."),
            "elapsed_ms": started.elapsed().as_millis() as u64,
        }),
    }
}

fn default_db_path() -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local_app_data).join("Unify").join("unify.db")
    } else {
        PathBuf::from("unify.db")
    }
}

#[tauri::command]
fn get_agent_status(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let core = state.core.lock().map_err(|_| "state lock poisoned".to_string())?;
    Ok(serde_json::json!({
        "peer_id_short": core.identity.peer_id.short_hex(),
        "schema_version": core.db.schema_version().unwrap_or(0),
        "module_count": core.capabilities.len(),
    }))
}

#[tauri::command]
fn list_capabilities(state: State<'_, AppState>) -> Result<Vec<Capability>, String> {
    let core = state.core.lock().map_err(|_| "state lock poisoned".to_string())?;
    Ok(core.capabilities.clone())
}

#[tauri::command]
fn save_inbox_note(state: State<'_, AppState>, body: String) -> Result<String, String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Err("note cannot be empty".into());
    }
    let core = state.core.lock().map_err(|_| "state lock poisoned".to_string())?;
    let id = OperationId::new();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    core.db
        .insert_inbox_note(&id, &core.identity.peer_id, trimmed.as_bytes(), now, None)
        .map_err(|e| e.to_string())?;
    Ok(hex::encode(id.as_bytes()))
}

#[tauri::command]
fn list_inbox_notes(state: State<'_, AppState>) -> Result<Vec<serde_json::Value>, String> {
    let core = state.core.lock().map_err(|_| "state lock poisoned".to_string())?;
    let rows = core.db.list_inbox_notes_with_ids(100).map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .map(|(id, body, created_at)| {
            serde_json::json!({
                "id": id,
                "text": String::from_utf8_lossy(&body),
                "created_at_ms": created_at,
            })
        })
        .collect())
}

#[tauri::command]
fn delete_inbox_note(state: State<'_, AppState>, id_hex: String) -> Result<usize, String> {
    let core = state.core.lock().map_err(|_| "state lock poisoned".to_string())?;
    core.db.delete_inbox_note(&id_hex).map_err(|e| e.to_string())
}

#[tauri::command]
fn send_media_to_peer(state: State<'_, AppState>, peer_id_hex: String, command: String) -> Result<String, String> {
    state.tokio_rt.block_on(state.peer_rt.send_media_command(parse_peer_id_hex(&peer_id_hex)?, &command)).map_err(|e| e.to_string())?;
    Ok("Media command dispatched on receiving device".into())
}

#[tauri::command]
fn send_handoff_to_peer(state: State<'_, AppState>, peer_id_hex: String, url: String) -> Result<String, String> {
    let peer = parse_peer_id_hex(&peer_id_hex)?;
    state.tokio_rt.block_on(state.peer_rt.send_handoff_url(peer, &url)).map_err(|e| e.to_string())?;
    Ok("Link offered; recipient approval required".into())
}

#[tauri::command]
fn resolve_handoff(state: State<'_, AppState>, activity_id: String, open: bool) -> Result<(), String> {
    if open {
        let url = state.peer_rt.handoff_url(&activity_id).map_err(|e| e.to_string())?;
        #[cfg(target_os = "windows")]
        {
            use std::ffi::c_void;
            #[link(name = "shell32")]
            unsafe extern "system" { fn ShellExecuteW(hwnd: *mut c_void, operation: *const u16, file: *const u16, parameters: *const u16, directory: *const u16, show: i32) -> isize; }
            let verb: Vec<u16> = "open\0".encode_utf16().collect();
            let uri: Vec<u16> = url.encode_utf16().chain([0]).collect();
            let result = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), uri.as_ptr(), std::ptr::null(), std::ptr::null(), 1) };
            if result <= 32 { return Err("Windows could not open the link".into()); }
        }
        #[cfg(not(target_os = "windows"))]
        return Err("Opening links is unsupported on this platform".into());
    }
    state.peer_rt.resolve_handoff(&activity_id, open).map_err(|e| e.to_string())
}

#[tauri::command]
fn check_handoff_url(url: String) -> bool {
    unify_features::is_safe_handoff_url(&url)
}

#[tauri::command]
fn generate_pairing_invite(state: State<'_, AppState>, bind_addr: String) -> Result<String, String> {
    let core = state.core.lock().map_err(|_| "state lock poisoned".to_string())?;
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let invite = unify_identity::PairingInvite::new(
        core.identity.peer_id,
        bind_addr,
        now_ms + 10 * 60 * 1000,
    );
    serde_json::to_string_pretty(&invite).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_trusted_peers(state: State<'_, AppState>) -> Result<Vec<serde_json::Value>, String> {
    let core = state.core.lock().map_err(|_| "state lock poisoned".to_string())?;
    let peers = core.db.list_trusted_peers().map_err(|e| e.to_string())?;
    Ok(peers
        .into_iter()
        .map(|p| {
            serde_json::json!({
                "peer_id": p.peer_id.to_hex(),
                "peer_id_short": p.peer_id.short_hex(),
                "name": p.alias.unwrap_or(p.reported_name),
                "device_type": p.device_type,
                "grant_epoch": p.grant_epoch.0,
            })
        })
        .collect())
}

#[tauri::command]
fn list_audit_events(state: State<'_, AppState>) -> Result<Vec<serde_json::Value>, String> {
    let core = state.core.lock().map_err(|_| "state lock poisoned".to_string())?;
    let rows = core.db.list_audit_events(100).map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .map(|(module_id, action_code, outcome, created_at_ms)| {
            serde_json::json!({
                "module_id": module_id,
                "action_code": action_code,
                "outcome": outcome,
                "created_at_ms": created_at_ms,
            })
        })
        .collect())
}

#[tauri::command]
fn revoke_peer(state: State<'_, AppState>, peer_id_hex: String) -> Result<u64, String> {
    let peer_id = parse_peer_id_hex(&peer_id_hex)?;
    state
        .peer_rt
        .revoke_peer(&peer_id)
        .map_err(|e| e.to_string())?;
    let core = state.core.lock().map_err(|_| "state lock poisoned".to_string())?;
    let epoch = core
        .db
        .get_peer(&peer_id)
        .ok()
        .flatten()
        .map(|p| p.grant_epoch.0)
        .unwrap_or(0);
    Ok(epoch)
}

fn default_data_dir() -> PathBuf {
    default_db_path()
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn find_agent_binary() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("unify-win-agent.exe");
            if sibling.exists() {
                return sibling;
            }
        }
    }
    PathBuf::from("unify-win-agent.exe")
}

#[tauri::command]
fn run_one_way_sync(
    state: State<'_, AppState>,
    src_dir: String,
    dst_dir: String,
) -> Result<serde_json::Value, String> {
    let src = PathBuf::from(src_dir.trim());
    let dst = PathBuf::from(dst_dir.trim());
    if !src.is_dir() {
        return Err(format!("source directory does not exist: {}", src.display()));
    }
    let report = unify_sync::execute_one_way_sync(&src, &dst).map_err(|e| e.to_string())?;
    if let Ok(core) = state.core.lock() {
        let _ = core.db.record_audit(
            None,
            "m09.sync",
            &format!("copied_{}_skipped_{}", report.copied_files, report.skipped_unchanged),
            "ok",
            None,
        );
    }
    serde_json::to_value(&report).map_err(|e| e.to_string())
}

#[tauri::command]
async fn choose_sync_folder(app: tauri::AppHandle, destination: bool) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let title = if destination { "Choose destination folder" } else { "Choose source folder" };
    match app.dialog().file().set_title(title).blocking_pick_folder() {
        Some(selected) => Ok(Some(selected.into_path().map_err(|e| e.to_string())?.to_string_lossy().into_owned())),
        None => Ok(None),
    }
}

#[tauri::command]
async fn choose_peer_sync_destination(app: tauri::AppHandle, state: State<'_, AppState>, peer_id_hex: String) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    let peer = parse_peer_id_hex(&peer_id_hex)?;
    let Some(selected) = app.dialog().file().set_title("Allow this device to synchronize into folder").blocking_pick_folder() else { return Ok(false); };
    let path = selected.into_path().map_err(|e| e.to_string())?;
    state.peer_rt.set_sync_destination(peer, Some(&path)).map_err(|e| e.to_string())?;
    Ok(true)
}

#[tauri::command]
fn clear_peer_sync_destination(state: State<'_, AppState>, peer_id_hex: String) -> Result<(), String> {
    state.peer_rt.set_sync_destination(parse_peer_id_hex(&peer_id_hex)?, None).map_err(|e| e.to_string())
}

#[tauri::command]
async fn sync_folder_to_peer(state: State<'_, AppState>, peer_id_hex: String, source_dir: String) -> Result<serde_json::Value, String> {
    let report = state.peer_rt.sync_folder_to_peer(parse_peer_id_hex(&peer_id_hex)?, Path::new(&source_dir)).await.map_err(|e| e.to_string())?;
    serde_json::to_value(report).map_err(|e| e.to_string())
}

#[tauri::command]
async fn pick_and_send_files(app: tauri::AppHandle, state: State<'_, AppState>, peer_id_hex: String) -> Result<String, String> {
    use tauri_plugin_dialog::DialogExt;
    let peer = parse_peer_id_hex(&peer_id_hex)?;
    let app_clone = app.clone();
    let files = tokio::task::spawn_blocking(move || {
        app_clone
            .dialog()
            .file()
            .set_title("Choose files to send to trusted device")
            .blocking_pick_files()
    })
    .await
    .map_err(|e| format!("File picker error: {e}"))?;
    let Some(files) = files else {
        return Ok("Selection cancelled".into());
    };
    if files.is_empty() {
        return Ok("Selection cancelled".into());
    }
    let runtime = state.peer_rt.clone();
    let mut count = 0usize;
    let mut bytes = 0u64;
    let mut failures = Vec::new();
    for file in files {
        let path = match file.into_path() {
            Ok(p) => p,
            Err(e) => { failures.push(e.to_string()); continue; }
        };
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => { failures.push("Invalid filename".into()); continue; }
        };
        match runtime.send_file(peer, &path, &name).await {
            Ok(size) => { count += 1; bytes += size; }
            Err(error) => {
                let msg = unify_core::PeerRuntime::classify_error(&error);
                failures.push(format!("{name}: {msg}"));
            }
        }
    }
    if count == 0 && !failures.is_empty() {
        return Err(failures.join(" | "));
    }
    if !failures.is_empty() {
        return Ok(format!("Sent {count} file(s) ({bytes} bytes); failed: {}", failures.join(" | ")));
    }
    Ok(format!("Sent {count} file(s), {bytes} bytes verified"))
}

#[tauri::command]
async fn send_files_to_peer(
    state: State<'_, AppState>,
    peer_id_hex: String,
    paths: Vec<String>,
) -> Result<serde_json::Value, String> {
    let peer = parse_peer_id_hex(&peer_id_hex)?;
    let runtime = state.peer_rt.clone();
    let mut sent = 0usize;
    let mut bytes = 0u64;
    let mut errors = Vec::<String>::new();
    for raw in paths {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let path = PathBuf::from(trimmed);
        if !path.is_file() {
            errors.push(format!("{trimmed}: not a readable file"));
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(|s| s.to_string()) else {
            errors.push(format!("{trimmed}: invalid filename"));
            continue;
        };
        match runtime.send_file(peer, &path, &name).await {
            Ok(size) => {
                sent += 1;
                bytes += size;
            }
            Err(error) => {
                let msg = unify_core::PeerRuntime::classify_error(&error);
                errors.push(format!("{name}: {msg}"));
            }
        }
    }
    Ok(serde_json::json!({
        "sent": sent,
        "bytes": bytes,
        "errors": errors,
    }))
}

#[tauri::command]
fn open_received_file(state: State<'_, AppState>, transfer_id: String, show_folder: bool) -> Result<(), String> {
    let path = state.peer_rt.received_file_path(&transfer_id).map_err(|e| e.to_string())?;
    #[cfg(target_os = "windows")]
    {
        if show_folder {
            Command::new("explorer.exe").arg(format!("/select,{}", path.display())).spawn().map_err(|e| e.to_string())?;
        } else {
            use std::ffi::c_void;
            use std::os::windows::ffi::OsStrExt;
            #[link(name = "shell32")]
            unsafe extern "system" { fn ShellExecuteW(hwnd: *mut c_void, operation: *const u16, file: *const u16, parameters: *const u16, directory: *const u16, show: i32) -> isize; }
            let verb: Vec<u16> = "open\0".encode_utf16().collect();
            let file: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            let result = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), 1) };
            if result <= 32 { return Err("Windows could not open the received file".into()); }
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    { let _ = (path, show_folder); Err("Opening received files is unsupported".into()) }
}

#[tauri::command]
fn open_received_folder(state: State<'_, AppState>) -> Result<String, String> {
    let received_dir = state.peer_rt.receive_dir();
    std::fs::create_dir_all(&received_dir)
        .map_err(|e| format!("create received dir failed: {e}"))?;
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer.exe")
            .arg(&received_dir)
            .spawn()
            .map_err(|e| format!("failed to open explorer: {e}"))?;
    }
    Ok(received_dir.display().to_string())
}

#[tauri::command]
fn get_receive_folder(state: State<'_, AppState>) -> String {
    state.peer_rt.receive_dir().display().to_string()
}

#[tauri::command]
async fn choose_receive_folder(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let app_clone = app.clone();
    let picked = tokio::task::spawn_blocking(move || {
        app_clone.dialog().file().set_title("Choose default receive folder").blocking_pick_folder()
    }).await.map_err(|e| format!("folder dialog failed: {e}"))?;
    let Some(path) = picked else { return Ok(None); };
    let folder = path.into_path().map_err(|e| e.to_string())?;
    let saved = state.peer_rt.set_receive_dir(folder).map_err(|e| e.to_string())?;
    let cfg = default_data_dir().join("receive_dir.txt");
    let _ = std::fs::write(&cfg, saved.to_string_lossy().as_bytes());
    Ok(Some(saved.display().to_string()))
}

#[tauri::command]
fn cancel_file_transfer(state: State<'_, AppState>, transfer_id: String) -> Result<(), String> {
    state.peer_rt.cancel_transfer(&transfer_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn send_media_key(command: String) -> Result<bool, String> {
    #[cfg(target_os = "windows")]
    {
        let vk: u16 = match command.as_str() {
            "play_pause" => 0xB3,
            "next" => 0xB0,
            "prev" => 0xB1,
            "vol_up" => 0xAF,
            "vol_down" => 0xAE,
            "mute" => 0xAD,
            _ => return Err(format!("unsupported media command: {command}")),
        };
        const INPUT_KEYBOARD: u32 = 1;
        const KEYEVENTF_KEYUP: u32 = 0x0002;
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct KeybdInput { w_vk: u16, w_scan: u16, dw_flags: u32, time: u32, dw_extra_info: usize }
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct MouseInput { dx: i32, dy: i32, mouse_data: u32, dw_flags: u32, time: u32, dw_extra_info: usize }
        #[repr(C)]
        #[derive(Clone, Copy)]
        union InputUnion { mi: MouseInput, ki: KeybdInput }
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct Input { input_type: u32, data: InputUnion }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
        }
        let inputs = [
            Input { input_type: INPUT_KEYBOARD, data: InputUnion { ki: KeybdInput { w_vk: vk, w_scan: 0, dw_flags: 0, time: 0, dw_extra_info: 0 } } },
            Input { input_type: INPUT_KEYBOARD, data: InputUnion { ki: KeybdInput { w_vk: vk, w_scan: 0, dw_flags: KEYEVENTF_KEYUP, time: 0, dw_extra_info: 0 } } },
        ];
        return Ok(unsafe { SendInput(2, inputs.as_ptr(), std::mem::size_of::<Input>() as i32) == 2 });
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = command;
        Ok(false)
    }
}

#[tauri::command]
fn get_virtual_display_status() -> virtual_display::VirtualDisplayStatus {
    virtual_display::get_status()
}

#[tauri::command]
fn send_vdd_command(command: String) -> Result<String, String> {
    virtual_display::send_vdd_command(&command)
}

#[tauri::command]
fn check_system_components(state: State<'_, AppState>) -> system_components::SystemComponentsReport {
    state.components.get_cached()
}

#[tauri::command]
async fn refresh_system_components(state: State<'_, AppState>) -> Result<system_components::SystemComponentsReport, String> {
    let svc = state.components.clone();
    tokio::task::spawn_blocking(move || svc.refresh_now())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn install_system_component(state: State<'_, AppState>, component_id: String) -> Result<String, String> {
    let msg = tokio::task::spawn_blocking(move || system_components::install_component(&component_id))
        .await
        .map_err(|e| e.to_string())??;
    state.components.trigger_refresh(true);
    Ok(msg)
}

#[tauri::command]
async fn uninstall_system_component(state: State<'_, AppState>, component_id: String) -> Result<String, String> {
    let msg = tokio::task::spawn_blocking(move || system_components::uninstall_component(&component_id))
        .await
        .map_err(|e| e.to_string())??;
    state.components.trigger_refresh(true);
    Ok(msg)
}

#[tauri::command]
fn get_display_session_diagnostics(state: State<'_, AppState>, session_id: Option<String>) -> serde_json::Value {
    let media = state.peer_rt.snapshot().media_sessions;
    let active = session_id
        .as_deref()
        .filter(|id| !id.is_empty())
        .and_then(|id| media.iter().find(|s| s.session_id == id).cloned())
        .or_else(|| {
            media
                .into_iter()
                .find(|s| s.kind == "windows_display" && (s.state == "active" || s.state == "pending"))
        });
    let diag_key = session_id
        .as_deref()
        .filter(|id| !id.is_empty())
        .or_else(|| active.as_ref().map(|s| s.session_id.as_str()));
    serde_json::json!({
        "session": active,
        "capture": display_capture::get_diagnostics_for_session(diag_key),
        "virtual_display": virtual_display::get_status(),
        "configured_monitor_count": virtual_display::configured_monitor_count(),
    })
}

fn clamp_display_dims(width: u32, height: u32) -> (u32, u32) {
    if width >= height {
        (width.clamp(640, 3840) & !1, height.clamp(480, 2160) & !1)
    } else {
        (width.clamp(480, 2160) & !1, height.clamp(640, 3840) & !1)
    }
}

async fn coordinate_extended_display_start(
    peer_rt: PeerRuntime,
    tokio_handle: tokio::runtime::Handle,
    session_id: String,
    width: u32,
    height: u32,
    fps: u32,
    bitrate_kbps: u32,
    orientation: u32,
    wait_for_viewer_ready: bool,
) -> Result<(String, virtual_display::DisplayInfo), String> {
    let (clamped_w, clamped_h) = clamp_display_dims(width, height);
    let clamped_fps = fps.clamp(15, 60);
    let clamped_br = bitrate_kbps.clamp(500, 20_000);

    if wait_for_viewer_ready {
        display_capture::set_diagnostic_phase(&session_id, "waiting_viewer_ready", None);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        loop {
            if peer_rt.is_media_viewer_ready(&session_id) {
                break;
            }
            if !peer_rt.media_session_alive(&session_id) {
                let err = peer_rt
                    .media_session_error(&session_id)
                    .unwrap_or_else(|| "Android viewer closed, declined, or expired before ready.".into());
                display_capture::set_diagnostic_phase(&session_id, "failed", Some(err.clone()));
                peer_rt.cancel_media_session(&session_id).await;
                return Err(err);
            }
            if std::time::Instant::now() >= deadline {
                let err = "Timed out waiting for Android extended-display viewer readiness.".to_string();
                peer_rt.fail_media_session(&session_id, err.clone());
                display_capture::set_diagnostic_phase(&session_id, "failed", Some(err.clone()));
                peer_rt.cancel_media_session(&session_id).await;
                return Err(err);
            }
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        }
    }

    display_capture::set_diagnostic_phase(&session_id, "activating_virtual_monitor", None);
    let already_used = display_capture::active_monitor_names();
    let monitor_res = tokio::task::spawn_blocking(move || {
        if already_used.is_empty() {
            virtual_display::activate_extended_display(clamped_w, clamped_h, clamped_fps, orientation)
        } else {
            let free = virtual_display::enumerate_displays()
                .into_iter()
                .find(|d| {
                    (d.is_virtual || d.is_vdd)
                        && !d.primary
                        && !already_used.iter().any(|u| u.eq_ignore_ascii_case(&d.device_name))
                });
            match free {
                Some(m) => {
                    let _ = virtual_display::configure_display_mode(&m.device_name, clamped_w, clamped_h, clamped_fps, orientation);
                    Ok(virtual_display::enumerate_displays()
                        .into_iter()
                        .find(|d| d.device_name.eq_ignore_ascii_case(&m.device_name))
                        .unwrap_or(m))
                }
                None => Err(
                    "Only 1 virtual monitor is currently active in Windows. Click 'Apply & restart driver' in Extended display → Advanced (approving the one-time UAC prompt) to unlock 2 virtual monitors (PC + Tablet + Phone)."
                        .to_string(),
                ),
            }
        }
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);

    let monitor = match monitor_res {
        Ok(m) => m,
        Err(e) => {
            peer_rt.fail_media_session(&session_id, e.clone());
            display_capture::set_diagnostic_phase(&session_id, "failed", Some(e.clone()));
            peer_rt.cancel_media_session(&session_id).await;
            return Err(e);
        }
    };

    match display_capture::start_display_stream(
        peer_rt.clone(),
        tokio_handle,
        session_id.clone(),
        monitor.clone(),
        clamped_fps,
        clamped_br,
        true,
    ) {
        Ok(encoder) => {
            remote_input::grant_input_lease(3600);
            Ok((encoder, monitor))
        }
        Err(e) => {
            if display_capture::active_capture_count() == 0 {
                let _ = virtual_display::deactivate_extended_display();
            }
            peer_rt.fail_media_session(&session_id, e.clone());
            display_capture::set_diagnostic_phase(&session_id, "failed", Some(e.clone()));
            peer_rt.cancel_media_session(&session_id).await;
            Err(e)
        }
    }
}

#[tauri::command]
async fn start_extended_display(
    state: State<'_, AppState>,
    peer_id_hex: String,
    width: u32,
    height: u32,
    fps: u32,
    bitrate_kbps: u32,
    orientation: u32,
) -> Result<serde_json::Value, String> {
    // Check driver availability before sending an offer to Android, without altering topology yet!
    if !virtual_display::probe_vdd_pipe() {
        return Err("Virtual Display Driver is not running (named pipe unavailable). Open Settings > System Components to install or restart it.".into());
    }
    let peer = parse_peer_id_hex(&peer_id_hex)?;
    let (clamped_w, clamped_h) = clamp_display_dims(width, height);
    let clamped_fps = fps.clamp(15, 60);
    let clamped_br = bitrate_kbps.clamp(500, 20_000);
    // 1. Send authenticated offer FIRST — do NOT mutate Windows display topology on PendingApproval!
    let session_id = state
        .peer_rt
        .offer_extended_display(peer, clamped_w, clamped_h, clamped_fps, clamped_br)
        .await
        .map_err(|e| unify_core::PeerRuntime::classify_error(&e))?;

    display_capture::set_diagnostic_phase(&session_id, "waiting_viewer_ready", None);

    // 2. Spawn coordinated lifecycle task that waits for Android surface+decoder ready ack
    //    before activating the virtual monitor and starting capture.
    let rt = state.peer_rt.clone();
    let handle = state.tokio_rt.handle().clone();
    let sid = session_id.clone();
    state.tokio_rt.spawn(async move {
        let _ = coordinate_extended_display_start(
            rt,
            handle,
            sid,
            clamped_w,
            clamped_h,
            clamped_fps,
            clamped_br,
            orientation,
            true,
        )
        .await;
    });

    Ok(serde_json::json!({
        "session_id": session_id,
        "state": "waiting_viewer_ready",
        "encoder": display_capture::get_cached_encoder().unwrap_or_else(|| "auto".into()),
    }))
}

#[tauri::command]
async fn stop_extended_display(state: State<'_, AppState>, session_id: Option<String>) -> Result<(), String> {
    if let Some(id) = session_id {
        display_capture::kill_capture_session(&id);
        state.peer_rt.stop_media_session(&id);
        let rt = state.peer_rt.clone();
        state.tokio_rt.spawn(async move { rt.cancel_media_session(&id).await; });
    } else {
        display_capture::kill_active_capture();
    }
    if display_capture::active_capture_count() == 0 {
        tokio::task::spawn_blocking(virtual_display::deactivate_extended_display)
            .await
            .map_err(|e| e.to_string())??;
    }
    Ok(())
}

#[tauri::command]
fn configure_virtual_display_mode(
    device_name: String,
    width: u32,
    height: u32,
    refresh_hz: u32,
    orientation: u32,
) -> Result<(), String> {
    virtual_display::configure_display_mode(&device_name, width, height, refresh_hz, orientation)
}

#[tauri::command]
async fn restart_virtual_display_driver(
    width: Option<u32>,
    height: Option<u32>,
    refresh_hz: Option<u32>,
    min_count: Option<u32>,
) -> Result<virtual_display::VirtualDisplayStatus, String> {
    let (w, h) = clamp_display_dims(width.unwrap_or(1920), height.unwrap_or(1356));
    let hz = refresh_hz.unwrap_or(60).clamp(30, 120);
    let count = min_count.unwrap_or(2).clamp(1, 3);
    tokio::task::spawn_blocking(move || virtual_display::restart_driver_elevated(w, h, hz, count))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn set_virtual_display_position(
    device_name: String,
    side: String,
) -> Result<Vec<virtual_display::DisplayInfo>, String> {
    virtual_display::set_display_position(&device_name, &side)
}

#[tauri::command]
async fn send_pc_notification_to_peer(
    state: State<'_, AppState>,
    peer_id_hex: String,
    title: String,
    body: String,
) -> Result<(), String> {
    let id = parse_peer_id_hex(&peer_id_hex)?;
    let msg = format!("[Notification] {}\n{}", title.trim(), body.trim());
    state
        .peer_rt
        .send_note(id, &msg)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn reply_notification(
    state: State<'_, AppState>,
    peer_id_hex: String,
    notification_id: String,
    text: String,
) -> Result<(), String> {
    let id = parse_peer_id_hex(&peer_id_hex)?;
    let clean = text.trim();
    if clean.is_empty() {
        return Err("Reply text cannot be empty.".into());
    }
    state
        .peer_rt
        .send_input_command(id, &format!("notif_reply:{}:{clean}", notification_id.trim()), 0, 0)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn mark_notification_read(
    state: State<'_, AppState>,
    peer_id_hex: String,
    notification_id: String,
) -> Result<(), String> {
    let id = parse_peer_id_hex(&peer_id_hex)?;
    state
        .peer_rt
        .send_input_command(id, &format!("notif_read:{}", notification_id.trim()), 0, 0)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn dismiss_notification(
    state: State<'_, AppState>,
    peer_id_hex: String,
    notification_id: String,
) -> Result<(), String> {
    let id = parse_peer_id_hex(&peer_id_hex)?;
    state
        .peer_rt
        .send_input_command(id, &format!("notif_dismiss:{}", notification_id.trim()), 0, 0)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn add_automation_rule(
    state: State<'_, AppState>,
    name: String,
    trigger: String,
    action: String,
    cooldown_seconds: u64,
) -> Result<proximity_automation::AutomationRule, String> {
    let mut guard = state.automation.lock().map_err(|_| "automation lock poisoned".to_string())?;
    guard.add_rule(name, trigger, action, cooldown_seconds)
}

#[tauri::command]
fn update_automation_rule(
    state: State<'_, AppState>,
    rule_id: String,
    name: String,
    trigger: String,
    action: String,
    cooldown_seconds: u64,
    enabled: bool,
) -> Result<proximity_automation::AutomationRule, String> {
    let mut guard = state.automation.lock().map_err(|_| "automation lock poisoned".to_string())?;
    guard.update_rule(&rule_id, name, trigger, action, cooldown_seconds, enabled)
}

#[tauri::command]
fn delete_automation_rule(state: State<'_, AppState>, rule_id: String) -> Result<(), String> {
    let mut guard = state.automation.lock().map_err(|_| "automation lock poisoned".to_string())?;
    guard.delete_rule(&rule_id)
}

#[tauri::command]
async fn request_continuity_camera(
    state: State<'_, AppState>,
    peer_id_hex: String,
    width: u32,
    height: u32,
    fps: u32,
    bitrate_kbps: u32,
) -> Result<String, String> {
    state
        .peer_rt
        .request_continuity_camera(parse_peer_id_hex(&peer_id_hex)?, width, height, fps, bitrate_kbps)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_plugins() -> Vec<plugins::PluginEntry> {
    plugins::list_plugins()
}

#[tauri::command]
fn set_plugin_enabled(plugin_id: String, enabled: bool) -> Result<(), String> {
    plugins::set_plugin_enabled(&plugin_id, enabled)
}

#[tauri::command]
fn get_security_status() -> serde_json::Value {
    serde_json::json!({
        "dpapi_available": dpapi::dpapi_available(),
        "plugins_dir": plugins::plugins_dir().display().to_string(),
        "tls_resumption_disabled": true,
    })
}

#[tauri::command]
fn get_default_audio_status() -> audio_guard::DefaultAudioStatus {
    audio_guard::get_default_audio_status()
}

#[tauri::command]
fn restore_real_speakers() -> Result<audio_guard::DefaultAudioStatus, String> {
    audio_guard::restore_real_speakers()
}

#[tauri::command]
fn get_encoder_info() -> serde_json::Value {
    let ffmpeg = display_capture::find_ffmpeg();
    serde_json::json!({
        "ffmpeg_available": ffmpeg.is_some(),
        "ffmpeg_path": ffmpeg.map(|p| p.display().to_string()),
        "cached_encoder": display_capture::get_cached_encoder(),
    })
}

#[tauri::command]
fn get_virtual_camera_status() -> virtual_camera::VirtualCameraStatus {
    virtual_camera::status()
}

#[tauri::command]
async fn register_virtual_camera(state: State<'_, AppState>) -> Result<virtual_camera::VirtualCameraStatus, String> {
    tokio::task::spawn_blocking(virtual_camera::register_vcam_elevated)
        .await
        .map_err(|e| e.to_string())??;
    state.components.trigger_refresh(true);
    Ok(virtual_camera::status())
}

#[tauri::command]
async fn unregister_virtual_camera(state: State<'_, AppState>) -> Result<virtual_camera::VirtualCameraStatus, String> {
    tokio::task::spawn_blocking(virtual_camera::unregister_vcam_elevated)
        .await
        .map_err(|e| e.to_string())??;
    state.components.trigger_refresh(true);
    Ok(virtual_camera::status())
}

#[tauri::command]
fn start_virtual_camera(friendly_name: Option<String>) -> Result<String, String> {
    virtual_camera::start_session(friendly_name.as_deref())
}

#[tauri::command]
fn stop_virtual_camera() -> Result<(), String> {
    virtual_camera::stop_session()
}

#[tauri::command]
fn push_virtual_camera_frame(request: tauri::ipc::Request<'_>) -> Result<u64, String> {
    let bytes = match request.body() {
        tauri::ipc::InvokeBody::Raw(raw) => raw.as_slice(),
        tauri::ipc::InvokeBody::Json(_) => return Err("expected raw binary RGBA frame body".into()),
    };
    if bytes.len() < 16 {
        return Err("virtual camera frame header too short".into());
    }
    let width = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let height = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let ts_100ns = i64::from_le_bytes([
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
    ]);
    let rgba = &bytes[16..];
    virtual_camera::write_rgba_frame(width, height, rgba, ts_100ns)
}

#[tauri::command]
fn grant_input_lease(duration_seconds: u64) -> remote_input::InputLeaseStatus {
    remote_input::grant_input_lease(duration_seconds)
}

#[tauri::command]
fn revoke_input_lease() -> remote_input::InputLeaseStatus {
    remote_input::revoke_input_lease()
}

#[tauri::command]
fn get_input_lease_status() -> remote_input::InputLeaseStatus {
    remote_input::lease_status()
}

#[tauri::command]
fn set_stylus_pressure_curve(curve: String) -> String {
    remote_input::set_pressure_curve(&curve).to_string()
}

#[tauri::command]
async fn send_input_to_peer(
    state: State<'_, AppState>,
    peer_id_hex: String,
    action: String,
    dx: i32,
    dy: i32,
) -> Result<(), String> {
    state
        .peer_rt
        .send_input_command(parse_peer_id_hex(&peer_id_hex)?, &action, dx, dy)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_edge_layout() -> Vec<edge_control::EdgeRule> {
    edge_control::get_layout()
}

#[tauri::command]
fn set_edge_layout(rules: Vec<edge_control::EdgeRule>) -> Result<Vec<edge_control::EdgeRule>, String> {
    edge_control::set_layout(rules)
}

#[tauri::command]
fn set_edge_crossing_enabled(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<edge_control::EdgeControlStatus, String> {
    edge_control::set_enabled(state.peer_rt.clone(), state.tokio_rt.handle().clone(), enabled)
}

#[tauri::command]
fn get_edge_control_status() -> edge_control::EdgeControlStatus {
    edge_control::get_status()
}

#[tauri::command]
fn release_edge_control() {
    edge_control::release_control();
}

#[tauri::command]
fn get_automation_state(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let guard = state.automation.lock().map_err(|_| "automation lock poisoned".to_string())?;
    Ok(serde_json::json!({
        "proximity": guard.proximity,
        "rules": guard.rules,
        "history": guard.history,
    }))
}

#[tauri::command]
fn toggle_automation_rule(state: State<'_, AppState>, rule_id: String, enabled: bool) -> Result<(), String> {
    let mut guard = state.automation.lock().map_err(|_| "automation lock poisoned".to_string())?;
    if let Some(rule) = guard.rules.iter_mut().find(|r| r.id == rule_id) {
        rule.enabled = enabled;
        guard.save();
        Ok(())
    } else {
        Err("Automation rule not found".into())
    }
}

#[tauri::command]
fn dry_run_automation_rule(state: State<'_, AppState>, rule_id: String) -> Result<proximity_automation::AutomationLogEntry, String> {
    let mut guard = state.automation.lock().map_err(|_| "automation lock poisoned".to_string())?;
    let entry = guard.dry_run(&rule_id)?;
    guard.save();
    Ok(entry)
}

#[tauri::command]
fn configure_proximity_lock(
    state: State<'_, AppState>,
    enabled: bool,
    peer_id: Option<String>,
    debounce_seconds: u64,
    cooldown_seconds: u64,
) -> Result<proximity_automation::ProximityLockConfig, String> {
    let mut guard = state.automation.lock().map_err(|_| "automation lock poisoned".to_string())?;
    guard.proximity.enabled = enabled;
    guard.proximity.peer_id = peer_id;
    guard.proximity.debounce_seconds = debounce_seconds.clamp(5, 300);
    guard.proximity.cooldown_seconds = cooldown_seconds.clamp(30, 1800);
    guard.proximity.warning_active = false;
    guard.proximity.status = if enabled {
        "Armed (lock-only; never auto-unlocks)".into()
    } else {
        "Disabled (lock-only; never auto-unlocks)".into()
    };
    guard.save();
    Ok(guard.proximity.clone())
}

#[tauri::command]
fn get_clipboard_sequence() -> u32 {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetClipboardSequenceNumber() -> u32;
        }
        unsafe { GetClipboardSequenceNumber() }
    }
    #[cfg(not(target_os = "windows"))]
    {
        0
    }
}

#[tauri::command]
fn read_clipboard_text() -> Result<Option<String>, String> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        use std::ptr;
        const CF_UNICODETEXT: u32 = 13;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn OpenClipboard(h_wnd_new_owner: *mut c_void) -> i32;
            fn CloseClipboard() -> i32;
            fn GetClipboardData(u_format: u32) -> *mut c_void;
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GlobalLock(h_mem: *mut c_void) -> *mut c_void;
            fn GlobalUnlock(h_mem: *mut c_void) -> i32;
        }
        unsafe {
            if OpenClipboard(ptr::null_mut()) == 0 {
                return Ok(None);
            }
            let h_mem = GetClipboardData(CF_UNICODETEXT);
            if h_mem.is_null() {
                let _ = CloseClipboard();
                return Ok(None);
            }
            let p = GlobalLock(h_mem) as *const u16;
            if p.is_null() {
                let _ = CloseClipboard();
                return Ok(None);
            }
            let mut len = 0usize;
            while *p.add(len) != 0 && len < 262_144 {
                len += 1;
            }
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
            let _ = GlobalUnlock(h_mem);
            let _ = CloseClipboard();
            return Ok(Some(text));
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(None)
    }
}

#[tauri::command]
fn apply_clipboard_text(text: String) -> Result<bool, String> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        use std::ptr;
        const CF_UNICODETEXT: u32 = 13;
        const GMEM_MOVEABLE: u32 = 0x0002;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn OpenClipboard(h_wnd_new_owner: *mut c_void) -> i32;
            fn CloseClipboard() -> i32;
            fn EmptyClipboard() -> i32;
            fn SetClipboardData(u_format: u32, h_mem: *mut c_void) -> *mut c_void;
            fn CreateWindowExW(ex_style: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, width: i32, height: i32, parent: *mut c_void, menu: *mut c_void, instance: *mut c_void, param: *mut c_void) -> *mut c_void;
            fn DestroyWindow(window: *mut c_void) -> i32;
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> *mut c_void;
            fn GlobalLock(h_mem: *mut c_void) -> *mut c_void;
            fn GlobalUnlock(h_mem: *mut c_void) -> i32;
            fn GlobalFree(h_mem: *mut c_void) -> *mut c_void;
        }
        let mut utf16: Vec<u16> = text.encode_utf16().collect();
        utf16.push(0);
        let byte_len = utf16.len() * std::mem::size_of::<u16>();
        unsafe {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let owner = CreateWindowExW(0, class.as_ptr(), ptr::null(), 0, 0, 0, 0, 0, -3isize as *mut c_void, ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
            if owner.is_null() { return Err("unable to create clipboard owner".into()); }
            let result = (|| {
                let h_mem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
                if h_mem.is_null() { return Err("GlobalAlloc failed".into()); }
                let dst = GlobalLock(h_mem) as *mut u16;
                if dst.is_null() {
                    GlobalFree(h_mem);
                    return Err("GlobalLock failed".into());
                }
                ptr::copy_nonoverlapping(utf16.as_ptr(), dst, utf16.len());
                GlobalUnlock(h_mem);
                if OpenClipboard(owner) == 0 {
                    GlobalFree(h_mem);
                    return Err("unable to open Windows clipboard".into());
                }
                let placed = EmptyClipboard() != 0 && !SetClipboardData(CF_UNICODETEXT, h_mem).is_null();
                CloseClipboard();
                if !placed { GlobalFree(h_mem); }
                Ok(placed)
            })();
            DestroyWindow(owner);
            return result;
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = text;
        Ok(false)
    }
}

#[tauri::command]
fn get_local_health() -> serde_json::Value {
    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        struct SystemPowerStatus {
            ac_line_status: u8,
            battery_flag: u8,
            battery_life_percent: u8,
            system_status_flag: u8,
            battery_life_time: u32,
            battery_full_life_time: u32,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetSystemPowerStatus(lp_system_power_status: *mut SystemPowerStatus) -> i32;
        }
        let mut sps = SystemPowerStatus {
            ac_line_status: 255,
            battery_flag: 0,
            battery_life_percent: 255,
            system_status_flag: 0,
            battery_life_time: 0,
            battery_full_life_time: 0,
        };
        if unsafe { GetSystemPowerStatus(&mut sps) } != 0 && sps.battery_life_percent <= 100 {
            return serde_json::json!({
                "available": true,
                "battery_percent": sps.battery_life_percent,
                "charging": sps.ac_line_status == 1,
            });
        }
    }
    serde_json::json!({ "available": false })
}

#[tauri::command]
fn get_host_status(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let mut guard = state
        .host_proc
        .lock()
        .map_err(|_| "host lock poisoned".to_string())?;
    let running = if let Some(child) = guard.as_mut() {
        match child.try_wait() {
            Ok(None) => true,
            _ => {
                *guard = None;
                false
            }
        }
    } else {
        false
    };
    let invite_file = default_data_dir().join("invite.json");
    let invite_json = std::fs::read_to_string(&invite_file).ok();
    Ok(serde_json::json!({
        "running": running,
        "invite_file": invite_file.display().to_string(),
        "invite_json": invite_json,
    }))
}

#[tauri::command]
fn start_host_agent(state: State<'_, AppState>, bind_addr: String) -> Result<String, String> {
    let mut guard = state
        .host_proc
        .lock()
        .map_err(|_| "host lock poisoned".to_string())?;
    if let Some(child) = guard.as_mut() {
        if matches!(child.try_wait(), Ok(None)) {
            return Ok("already_running".into());
        }
    }
    let data_dir = default_data_dir();
    let received_dir = data_dir.join("received");
    let invite_file = data_dir.join("invite.json");
    let agent_bin = find_agent_binary();
    let mut cmd = Command::new(&agent_bin);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let child = cmd
        .args([
            "--host",
            bind_addr.trim(),
            &received_dir.to_string_lossy(),
            &invite_file.to_string_lossy(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("failed to launch {}: {e}", agent_bin.display()))?;
    *guard = Some(child);
    Ok("started".into())
}

#[tauri::command]
fn stop_host_agent(state: State<'_, AppState>) -> Result<String, String> {
    let mut guard = state
        .host_proc
        .lock()
        .map_err(|_| "host lock poisoned".to_string())?;
    if let Some(mut child) = guard.take() {
        let _ = child.kill();
        let _ = child.wait();
        return Ok("stopped".into());
    }
    Ok("not_running".into())
}

fn play_ring_sound() -> bool {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn MessageBeep(kind: u32) -> i32;
        }
        return unsafe { MessageBeep(0x0000_0030) != 0 };
    }
    #[cfg(not(target_os = "windows"))]
    false
}

fn sample_health(peer_rt: &PeerRuntime) {
    let power = get_local_health();
    let battery = power["battery_percent"].as_u64().and_then(|n| u32::try_from(n).ok());
    let charging = power["charging"].as_bool().unwrap_or(false);
    #[cfg(target_os = "windows")]
    let storage = {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        unsafe extern "system" { fn GetDiskFreeSpaceExW(directory: *const u16, available: *mut u64, total: *mut u64, free: *mut u64) -> i32; }
        let path: Vec<u16> = default_data_dir().as_os_str().encode_wide().chain([0]).collect();
        let (mut available, mut total, mut free) = (0, 0, 0);
        if unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut available, &mut total, &mut free) } != 0 { Some((available, total)) } else { None }
    };
    #[cfg(not(target_os = "windows"))]
    let storage = None;
    peer_rt.update_local_health(battery, charging, storage);
}

#[tauri::command]
fn publish_health(state: State<'_, AppState>, peer_id_hex: String) -> Result<String, String> {
    sample_health(&state.peer_rt);
    state.tokio_rt.block_on(state.peer_rt.publish_local_health(parse_peer_id_hex(&peer_id_hex)?)).map_err(|e| e.to_string())?;
    Ok("Health snapshot delivered".into())
}

#[tauri::command]
async fn request_wireless_microphone(state: State<'_, AppState>, peer_id_hex: String) -> Result<String, String> {
    state.peer_rt.request_audio(parse_peer_id_hex(&peer_id_hex)?, true).await.map_err(|error| error.to_string())
}

#[tauri::command]
fn approve_windows_audio(state: State<'_, AppState>, session_id: String) -> Result<(), String> {
    let pending = state.peer_rt.snapshot().media_sessions.into_iter().any(|session| session.session_id == session_id && session.kind == "windows_audio" && session.direction == "source" && session.state == "pending");
    if !pending { return Err("Audio request expired".into()); }
    #[cfg(windows)]
    { audio_loopback::start_loopback(state.peer_rt.clone(), state.tokio_rt.handle().clone(), session_id) }
    #[cfg(not(windows))]
    { Err("Windows loopback is unavailable".into()) }
}

#[tauri::command]
async fn approve_windows_display(
    state: State<'_, AppState>,
    session_id: String,
    width: u32,
    height: u32,
    fps: u32,
    bitrate_kbps: u32,
) -> Result<String, String> {
    let pending = state
        .peer_rt
        .snapshot()
        .media_sessions
        .into_iter()
        .any(|s| s.session_id == session_id && s.kind == "windows_display" && s.direction == "source" && s.state == "pending");
    if !pending {
        return Err("Extended display request expired or was cancelled.".into());
    }
    let (encoder, _monitor) = coordinate_extended_display_start(
        state.peer_rt.clone(),
        state.tokio_rt.handle().clone(),
        session_id,
        width,
        height,
        fps,
        bitrate_kbps,
        0,
        false,
    )
    .await?;
    Ok(encoder)
}

#[tauri::command]
async fn request_screen_mirror(state: State<'_, AppState>, peer_id_hex: String, width: u32, height: u32, fps: u32, bitrate_kbps: u32) -> Result<String, String> {
    state.peer_rt.request_screen_mirror(parse_peer_id_hex(&peer_id_hex)?, width, height, fps, bitrate_kbps).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn take_screen_packets(state: State<'_, AppState>, session_id: String) -> tauri::ipc::Response {
    let packets = state.peer_rt.take_screen_packets(&session_id);
    let mut bytes = Vec::new();
    for packet in packets {
        bytes.extend_from_slice(&(packet.encoded.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&packet.sequence.to_le_bytes());
        bytes.extend_from_slice(&packet.timestamp_us.to_le_bytes());
        bytes.push(u8::from(packet.key_frame));
        bytes.extend_from_slice(&packet.encoded);
    }
    tauri::ipc::Response::new(bytes)
}

#[tauri::command]
fn stop_media_session(state: State<'_, AppState>, session_id: String) {
    let is_display_source = state
        .peer_rt
        .snapshot()
        .media_sessions
        .iter()
        .any(|s| s.session_id == session_id && s.kind == "windows_display" && s.direction == "source");
    if is_display_source {
        display_capture::kill_capture_session(&session_id);
        if display_capture::active_capture_count() == 0 {
            state.tokio_rt.spawn(async {
                let _ = tokio::task::spawn_blocking(virtual_display::deactivate_extended_display).await;
            });
        }
    }
    state.peer_rt.stop_media_session(&session_id);
    let runtime = state.peer_rt.clone();
    state.tokio_rt.spawn(async move { runtime.cancel_media_session(&session_id).await; });
}

#[tauri::command]
async fn browse_contacts(state: State<'_, AppState>, peer_id_hex: String, offset: u32, search: String) -> Result<serde_json::Value, String> {
    let page = state.peer_rt.browse_contacts(parse_peer_id_hex(&peer_id_hex)?, search, offset).await.map_err(|e| e.to_string())?;
    serde_json::to_value(page).map_err(|e| e.to_string())
}

#[tauri::command]
async fn offer_communication(state: State<'_, AppState>, peer_id_hex: String, action: String, phone_number: String, body: String) -> Result<(), String> {
    state.peer_rt.offer_communication(parse_peer_id_hex(&peer_id_hex)?, action, phone_number, body).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn browse_gallery(state: State<'_, AppState>, peer_id_hex: String, offset: u32, search: String, album: String, media_type: String) -> Result<serde_json::Value, String> {
    let page = state.peer_rt.browse_gallery(parse_peer_id_hex(&peer_id_hex)?, offset, search, album, media_type).await.map_err(|e| e.to_string())?;
    serde_json::to_value(page).map_err(|e| e.to_string())
}

#[tauri::command]
async fn download_gallery_item(state: State<'_, AppState>, peer_id_hex: String, item: serde_json::Value) -> Result<(), String> {
    let item = serde_json::from_value(item).map_err(|e| e.to_string())?;
    state.peer_rt.request_gallery_download(parse_peer_id_hex(&peer_id_hex)?, item).await.map_err(|e| e.to_string())
}

async fn run_native_actions(peer_rt: PeerRuntime) {
    let mut ring_until = None;
    let mut last_beep = std::time::Instant::now();
    sample_health(&peer_rt);
    let mut last_health = std::time::Instant::now();
    loop {
        if last_health.elapsed() >= std::time::Duration::from_secs(30) { sample_health(&peer_rt); last_health = std::time::Instant::now(); }
        while let Some(request) = peer_rt.try_take_native_action() {
            let result = match request.action {
                NativeAction::SyncProviderProbe { .. } | NativeAction::SyncProviderCommit { .. } => Err(unify_types::UnifyError::Unsupported("Document providers are unavailable on Windows".into())),
                NativeAction::ContactQuery { .. } => Err(unify_types::UnifyError::Unsupported("Windows contact source unavailable".into())),
                NativeAction::GalleryDownload { .. } => Err(unify_types::UnifyError::Unsupported("Windows gallery sharing is unavailable".into())),
                NativeAction::Media { command } => {
                    match send_media_key(command) {
                        Ok(true) => Ok(()),
                        _ => Err(unify_types::UnifyError::OsRestricted("Windows media key dispatch failed".into())),
                    }
                }
                NativeAction::Input { action, dx, dy } => {
                    match remote_input::execute_input_command(&action, dx, dy) {
                        Ok(()) => Ok(()),
                        Err(e) if e.contains("authorized") && e.contains("lease") => {
                            Err(unify_types::UnifyError::PermissionRequired(e))
                        }
                        Err(e) if e.starts_with("Unsupported") || e.contains("only supported on Windows") => {
                            Err(unify_types::UnifyError::Unsupported(e))
                        }
                        Err(e) if e.starts_with("Invalid ") => {
                            Err(unify_types::UnifyError::InvalidArgument(e))
                        }
                        Err(e) => Err(unify_types::UnifyError::OsRestricted(e)),
                    }
                }
                NativeAction::Clipboard { text } => {
                    match apply_clipboard_text(text) {
                        Ok(true) => Ok(()),
                        _ => Err(unify_types::UnifyError::OsRestricted("Windows clipboard write failed".into())),
                    }
                }
                NativeAction::Ring { duration_seconds, .. } => {
                    if duration_seconds == 0 {
                        ring_until = None;
                        Ok(())
                    } else if play_ring_sound() {
                        last_beep = std::time::Instant::now();
                        ring_until = Some(last_beep + std::time::Duration::from_secs(u64::from(duration_seconds)));
                        Ok(())
                    } else {
                        Err(unify_types::UnifyError::OsRestricted("Windows could not play the ring sound".into()))
                    }
                }
            };
            peer_rt.complete_native_action(&request.request_id, result);
        }
        if let Some(deadline) = ring_until {
            if std::time::Instant::now() >= deadline || peer_rt.availability() != AvailabilityMode::Available {
                ring_until = None;
            } else if last_beep.elapsed() >= std::time::Duration::from_secs(1) {
                play_ring_sound();
                last_beep = std::time::Instant::now();
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

fn main() {
    let db_path = default_db_path();
    let core = UnifyCore::init_at_path(&db_path, "Unify Desktop")
        .expect("failed to initialize persistent UnifyCore");

    let tokio_rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("failed to start tokio runtime");
    let receive_dir = std::fs::read_to_string(default_data_dir().join("receive_dir.txt"))
        .ok()
        .map(|s| PathBuf::from(s.trim()))
        .filter(|p| !p.as_os_str().is_empty() && p.is_dir())
        .unwrap_or_else(|| default_data_dir().join("received"));
    let hostname = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows PC".into());
    let peer_rt = PeerRuntime::open(&db_path, hostname, "desktop", receive_dir)
        .expect("failed to initialize persistent PeerRuntime");
    // Auto-start symmetric P2P listener on launch — no manual "Start LAN Host" click required!
    let _ = tokio_rt.block_on(peer_rt.start("0.0.0.0:0"));
    tokio_rt.spawn(run_native_actions(peer_rt.clone()));

    let automation = Arc::new(Mutex::new(proximity_automation::AutomationState::load_from(
        &proximity_automation::AutomationState::state_path(),
    )));
    let components = system_components::SystemComponentsService::default();
    components.trigger_refresh(false);
    // Register user-scoped Start Menu AUMID shortcut so native Windows 11 toast banners
    // and Action Center notifications work even when running the portable ZIP.
    let _ = win_toast::ensure_toast_shortcut();
    // Always ensure the global Windows cursor is visible on launch (safety net after crash/kill).
    edge_control::ensure_cursor_visible_on_startup();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::DragDrop(drag_event) = event {
                use tauri::Emitter;
                match drag_event {
                    tauri::DragDropEvent::Enter { paths, .. } => {
                        let list: Vec<String> = paths
                            .iter()
                            .map(|p| p.to_string_lossy().into_owned())
                            .collect();
                        let _ = window.emit("unify://drag-enter", serde_json::json!({ "paths": list }));
                    }
                    tauri::DragDropEvent::Drop { paths, .. } => {
                        let list: Vec<String> = paths
                            .iter()
                            .map(|p| p.to_string_lossy().into_owned())
                            .collect();
                        let _ = window.emit("unify://drag-drop", serde_json::json!({ "paths": list }));
                    }
                    tauri::DragDropEvent::Leave => {
                        let _ = window.emit("unify://drag-leave", serde_json::json!({}));
                    }
                    _ => {}
                }
            }
        })
        .manage(AppState {
            core: Mutex::new(core),
            peer_rt,
            tokio_rt,
            host_proc: Mutex::new(None),
            automation,
            components,
        })
        .setup(|app| {
            use tauri::menu::{Menu, MenuItem};
            use tauri::tray::TrayIconBuilder;
            use tauri::Manager;
            use tauri_plugin_notification::NotificationExt;
            // Automatically protect real speakers if a virtual cable hijacked Console/Comms default playback.
            std::thread::spawn(|| {
                let _ = audio_guard::restore_real_speakers();
            });
            // Auto-start edge-crossing hooks if user already configured enabled edge rules.
            let edge_rt = app.state::<AppState>().peer_rt.clone();
            let edge_handle = app.state::<AppState>().tokio_rt.handle().clone();
            if edge_control::get_layout().iter().any(|r| r.enabled) {
                let _ = edge_control::set_enabled(edge_rt, edge_handle, true);
            }
            let state = app.state::<AppState>();
            let mut events = state.peer_rt.subscribe();
            let auto_state = state.automation.clone();
            let rt_for_notifs = state.peer_rt.clone();
            let handle = app.handle().clone();
            state.tokio_rt.spawn(async move {
                while let Ok(event) = events.recv().await {
                    if matches!(event, unify_core::PeerEvent::PeerDisconnected { .. } | unify_core::PeerEvent::PeerRevoked { .. }) {
                        remote_input::release_all_inputs();
                    }
                    if let Some((title, body)) = proximity_automation::handle_peer_event(&auto_state, &event) {
                        let _ = handle.notification().builder().title(&title).body(&body).show();
                    }
                    let message = match event {
                        unify_core::PeerEvent::FileReceived { file_name, .. } => Some(("File received".to_string(), file_name)),
                        unify_core::PeerEvent::HandoffReceived { .. } => Some(("Incoming link".to_string(), "Open Unify to review the link".into())),
                        unify_core::PeerEvent::NoteReceived { .. } => Some(("Note received".to_string(), "Open your Unify inbox".into())),
                        unify_core::PeerEvent::NotificationReceived { .. } => {
                            let latest = rt_for_notifs.snapshot().forwarded_notifications.into_iter().next();
                            if let Some(n) = latest {
                                let title = if n.title.is_empty() { n.app_label.clone() } else { format!("{} — {}", n.app_label, n.title) };
                                let body = if n.preview.is_empty() { "New notification".into() } else { n.preview };
                                Some((title, body))
                            } else {
                                Some(("Forwarded notification".into(), "Open Unify to review".into()))
                            }
                        }
                        _ => None,
                    };
                    if let Some((title, body)) = message { let _ = handle.notification().builder().title(&title).body(&body).show(); }
                }
            });
            // Proximity lock background monitor (lock-only — never auto-unlocks)
            let prox_state = state.automation.clone();
            let prox_rt = state.peer_rt.clone();
            state.tokio_rt.spawn(async move {
                let mut disconnected_since: Option<std::time::Instant> = None;
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    let (enabled, target_peer, debounce_s, cooldown_s, last_locked) = {
                        let Ok(g) = prox_state.lock() else { continue; };
                        (g.proximity.enabled, g.proximity.peer_id.clone(), g.proximity.debounce_seconds, g.proximity.cooldown_seconds, g.proximity.last_locked_ms)
                    };
                    if !enabled { disconnected_since = None; continue; }
                    let Some(pid) = target_peer else { continue; };
                    let online = prox_rt.snapshot().trusted_peers.iter().any(|p| p.peer_id == pid && p.online);
                    if online {
                        disconnected_since = None;
                        if let Ok(mut g) = prox_state.lock() {
                            g.proximity.warning_active = false;
                            g.proximity.status = "Armed — watched device connected".into();
                        }
                        continue;
                    }
                    let since = *disconnected_since.get_or_insert_with(std::time::Instant::now);
                    let now = proximity_automation::now_ms();
                    let cooling = last_locked.is_some_and(|t| now - t < (cooldown_s as i64) * 1000);
                    if !cooling && since.elapsed().as_secs() >= debounce_s {
                        let _ = proximity_automation::lock_workstation();
                        disconnected_since = None;
                        if let Ok(mut g) = prox_state.lock() {
                            g.proximity.last_locked_ms = Some(now);
                            g.proximity.warning_active = false;
                            g.proximity.status = "Locked workstation after device departed".into();
                        }
                    }
                }
            });

            let show_i = MenuItem::with_id(app, "show", "Show Unify", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit Unify", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &quit_i])?;
            let _tray = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("Unify — Local-first Ecosystem")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    "quit" => {
                        edge_control::shutdown();
                        remote_input::release_all_inputs();
                        display_capture::kill_active_capture();
                        if let Some(state) = app.try_state::<AppState>() {
                            if let Ok(mut guard) = state.host_proc.lock() {
                                if let Some(mut child) = guard.take() {
                                    let _ = child.kill();
                                    let _ = child.wait();
                                }
                            }
                        }
                        app.exit(0);
                    }
                    _ => {}
                })
                .build(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_agent_status,
            get_runtime_state,
            set_availability,
            request_pairing,
            accept_pairing,
            reject_pairing,
            send_note_to_peer,
            send_clip_to_peer,
            send_ring_to_peer,
            set_native_permission,
            grant_recommended_permissions,
            set_clipboard_paused,
            get_qr_bootstrap,
            list_local_interfaces,
            get_connection_details,
            restart_listener,
            diagnose_endpoint,
            list_capabilities,
            save_inbox_note,
            list_inbox_notes,
            delete_inbox_note,
            check_handoff_url,
            send_media_to_peer,
            send_handoff_to_peer,
            resolve_handoff,
            generate_pairing_invite,
            list_trusted_peers,
            list_audit_events,
            revoke_peer,
            open_received_folder,
            get_receive_folder,
            choose_receive_folder,
            cancel_file_transfer,
            pick_and_send_files,
            send_files_to_peer,
            open_received_file,
            send_media_key,
            get_virtual_display_status,
            send_vdd_command,
            start_extended_display,
            stop_extended_display,
            get_display_session_diagnostics,
            configure_virtual_display_mode,
            restart_virtual_display_driver,
            set_virtual_display_position,
            send_pc_notification_to_peer,
            reply_notification,
            mark_notification_read,
            dismiss_notification,
            add_automation_rule,
            update_automation_rule,
            delete_automation_rule,
            request_continuity_camera,
            get_virtual_camera_status,
            register_virtual_camera,
            unregister_virtual_camera,
            get_default_audio_status,
            restore_real_speakers,
            start_virtual_camera,
            stop_virtual_camera,
            push_virtual_camera_frame,
            get_encoder_info,
            list_plugins,
            set_plugin_enabled,
            get_security_status,
            check_system_components,
            refresh_system_components,
            install_system_component,
            uninstall_system_component,
            grant_input_lease,
            revoke_input_lease,
            get_input_lease_status,
            set_stylus_pressure_curve,
            send_input_to_peer,
            get_edge_layout,
            set_edge_layout,
            set_edge_crossing_enabled,
            get_edge_control_status,
            release_edge_control,
            get_automation_state,
            toggle_automation_rule,
            dry_run_automation_rule,
            configure_proximity_lock,
            get_clipboard_sequence,
            read_clipboard_text,
            apply_clipboard_text,
            get_local_health,
            publish_health,
            request_wireless_microphone,
            approve_windows_audio,
            approve_windows_display,
            request_screen_mirror,
            take_screen_packets,
            stop_media_session,
            browse_contacts,
            offer_communication,
            browse_gallery,
            download_gallery_item,
            get_host_status,
            start_host_agent,
            stop_host_agent,
            run_one_way_sync,
            choose_sync_folder,
            choose_peer_sync_destination,
            clear_peer_sync_destination,
            sync_folder_to_peer,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Unify desktop application")
        .run(|_app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                edge_control::shutdown();
                remote_input::release_all_inputs();
            }
        });
}
