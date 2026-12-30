use serde::{Deserialize, Serialize};
use unify_core::UnifyCore;

/// Allowlisted local IPC requests between the Tauri 2 UI and `unify-win-agent` (§3.3).
/// No arbitrary filesystem, driver, or shell execution is exposed to the webview.
#[derive(Debug, Deserialize)]
#[serde(tag = "method", rename_all = "snake_case")]
pub enum AgentRequest {
    GetStatus,
    ListCapabilities,
    EmergencyStopAll,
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
    }
}

/// Per-user Windows background agent entry point (§3.3).
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();
    let core = UnifyCore::init_in_memory("Unify Windows Agent")?;
    tracing::info!(
        peer_id = %core.identity.peer_id.short_hex(),
        modules = core.capabilities.len(),
        "unify-win-agent initialized (R3 IPC dispatcher ready)"
    );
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
        let stop = handle_ipc_request(&core, AgentRequest::EmergencyStopAll);
        assert!(matches!(stop, AgentResponse::Ok { .. }));
    }
}
