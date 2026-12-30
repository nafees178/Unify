use unify_core::UnifyCore;

/// Per-user Windows background agent entry point (§3.3).
/// Communicates with the Tauri UI over a current-user ACL'd named pipe (no TCP web API).
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();
    let core = UnifyCore::init_in_memory("Unify Windows Agent")?;
    tracing::info!(
        peer_id = %core.identity.peer_id.short_hex(),
        modules = core.capabilities.len(),
        "unify-win-agent initialized (R0 baseline)"
    );
    Ok(())
}
