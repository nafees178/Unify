#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use tauri::State;
use unify_core::UnifyCore;
use unify_types::{Capability, OperationId};

struct AppState {
    core: Mutex<UnifyCore>,
    host_proc: Mutex<Option<Child>>,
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
    let bytes = hex::decode(peer_id_hex.trim()).map_err(|e| format!("invalid hex peer_id: {e}"))?;
    let peer_id = unify_types::PeerId::from_bytes(&bytes).map_err(|e| e.to_string())?;
    let core = state.core.lock().map_err(|_| "state lock poisoned".to_string())?;
    let new_epoch = core.db.revoke_peer(&peer_id).map_err(|e| e.to_string())?;
    let _ = core
        .db
        .record_audit(Some(&peer_id), "core.trust", "peer_revoked", "ok", None);
    Ok(new_epoch.0)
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
fn open_received_folder() -> Result<String, String> {
    let received_dir = default_data_dir().join("received");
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
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> *mut c_void;
            fn GlobalLock(h_mem: *mut c_void) -> *mut c_void;
            fn GlobalUnlock(h_mem: *mut c_void) -> i32;
        }
        let mut utf16: Vec<u16> = text.encode_utf16().collect();
        utf16.push(0);
        let byte_len = utf16.len() * std::mem::size_of::<u16>();
        unsafe {
            if OpenClipboard(ptr::null_mut()) == 0 {
                return Err("unable to open Windows clipboard".into());
            }
            let _ = EmptyClipboard();
            let h_mem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
            if h_mem.is_null() {
                let _ = CloseClipboard();
                return Err("GlobalAlloc failed".into());
            }
            let dst = GlobalLock(h_mem) as *mut u16;
            if dst.is_null() {
                let _ = CloseClipboard();
                return Err("GlobalLock failed".into());
            }
            ptr::copy_nonoverlapping(utf16.as_ptr(), dst, utf16.len());
            let _ = GlobalUnlock(h_mem);
            let placed = SetClipboardData(CF_UNICODETEXT, h_mem);
            let _ = CloseClipboard();
            return Ok(!placed.is_null());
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
    let child = Command::new(&agent_bin)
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

fn main() {
    let db_path = default_db_path();
    let core = UnifyCore::init_at_path(&db_path, "Unify Desktop")
        .expect("failed to initialize persistent UnifyCore");

    tauri::Builder::default()
        .manage(AppState {
            core: Mutex::new(core),
            host_proc: Mutex::new(None),
        })
        .setup(|app| {
            use tauri::menu::{Menu, MenuItem};
            use tauri::tray::TrayIconBuilder;
            use tauri::Manager;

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
            list_capabilities,
            save_inbox_note,
            list_inbox_notes,
            delete_inbox_note,
            check_handoff_url,
            generate_pairing_invite,
            list_trusted_peers,
            list_audit_events,
            revoke_peer,
            open_received_folder,
            send_media_key,
            read_clipboard_text,
            apply_clipboard_text,
            get_local_health,
            get_host_status,
            start_host_agent,
            stop_host_agent,
            run_one_way_sync,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Unify desktop application");
}
