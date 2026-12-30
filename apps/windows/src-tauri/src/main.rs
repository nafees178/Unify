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

fn main() {
    let db_path = default_db_path();
    let core = UnifyCore::init_at_path(&db_path, "Unify Desktop")
        .expect("failed to initialize persistent UnifyCore");

    tauri::Builder::default()
        .manage(AppState {
            core: Mutex::new(core),
        })
        .invoke_handler(tauri::generate_handler![
            get_agent_status,
            list_capabilities,
            save_inbox_note,
            list_inbox_notes,
            check_handoff_url,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Unify desktop application");
}
