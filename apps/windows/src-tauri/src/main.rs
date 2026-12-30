#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Mutex;
use tauri::State;
use unify_core::UnifyCore;
use unify_types::{Capability, OperationId};

struct AppState {
    core: Mutex<UnifyCore>,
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
    Ok(id.0.to_string())
}

#[tauri::command]
fn list_inbox_notes(state: State<'_, AppState>) -> Result<Vec<serde_json::Value>, String> {
    let core = state.core.lock().map_err(|_| "state lock poisoned".to_string())?;
    let rows = core.db.list_inbox_notes(100).map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .map(|(body, created_at)| {
            serde_json::json!({
                "text": String::from_utf8_lossy(&body),
                "created_at_ms": created_at,
            })
        })
        .collect())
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

fn main() {
    let db_path = default_db_path();
    let core = UnifyCore::init_at_path(&db_path, "Unify Desktop")
        .expect("failed to initialize persistent UnifyCore");

    tauri::Builder::default()
        .manage(AppState {
            core: Mutex::new(core),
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
            check_handoff_url,
            generate_pairing_invite,
            list_trusted_peers,
            revoke_peer,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Unify desktop application");
}
