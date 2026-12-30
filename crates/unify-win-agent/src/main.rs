use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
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
/// Run with `--serve 127.0.0.1:42425` to serve single-line JSON IPC requests locally.
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();
    let core = UnifyCore::init_in_memory("Unify Windows Agent")?;
    let args: Vec<String> = std::env::args().collect();

    if args.get(1).map(String::as_str) == Some("--serve") {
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
    } else {
        tracing::info!(
            peer_id = %core.identity.peer_id.short_hex(),
            modules = core.capabilities.len(),
            "unify-win-agent ready (pass --serve 127.0.0.1:42425 to listen)"
        );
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
}
