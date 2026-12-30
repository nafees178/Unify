use unify_core::UnifyCore;
use unify_discovery::SERVICE_TYPE;
use unify_protocol::{PROTOCOL_MAJOR, PROTOCOL_MINOR};

/// Developer CLI for inspecting local peer identity, protocol version, and module capabilities.
/// Never provides remote shell execution (§7).
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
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
