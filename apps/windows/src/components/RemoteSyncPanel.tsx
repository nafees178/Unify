import { useState } from "react";
import { ArrowLeftRight, ArrowRight, Folder, FolderOpen, FolderSync, ArrowLeft, Trash2 } from "lucide-react";
import type { RuntimeTrustedPeer } from "../hooks/useUnifyAgent";
import { DeviceIcon, formatBytes } from "./ui/DeviceIcon";
import { EmptyState, FriendlyErrorCard } from "./ui/Primitives";

interface SyncReport {
  copied_files: number;
  skipped_unchanged: number;
  copied_bytes: number;
  conflict_copies: number;
}

interface Props {
  peers: RuntimeTrustedPeer[];
  chooseFolder: (destination: boolean) => Promise<string | null>;
  configureDestination: (peerId: string) => Promise<boolean>;
  clearDestination: (peerId: string) => Promise<void>;
  sync: (peerId: string, source: string) => Promise<SyncReport>;
}

export function RemoteSyncPanel({ peers, chooseFolder, configureDestination, clearDestination, sync }: Props) {
  const [target, setTarget] = useState(() => peers.find(p => p.online)?.peer_id ?? peers[0]?.peer_id ?? "");
  const [source, setSource] = useState("");
  const [status, setStatus] = useState("");
  const [error, setError] = useState("");
  const [lastReport, setLastReport] = useState<SyncReport | null>(null);
  const [busy, setBusy] = useState(false);

  const peer = peers.find(item => item.peer_id === target);
  const hasSend = Boolean(source);
  const hasReceive = Boolean(peer?.sync_destination);
  const directionGlyph = hasSend && hasReceive ? <ArrowLeftRight size={13} /> : hasSend ? <ArrowRight size={13} /> : hasReceive ? <ArrowLeft size={13} /> : <FolderSync size={13} />;
  const directionLabel = hasSend && hasReceive ? "Send & Receive" : hasSend ? "Send Only" : hasReceive ? "Receive Only" : "Not configured";

  async function perform(action: () => Promise<void>) {
    setBusy(true);
    setStatus("");
    setError("");
    try {
      await action();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 14 }} aria-live="polite">
      {/* Header selector bar */}
      <div
        className="card card-compact"
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 12,
          flexWrap: "wrap",
          background: "var(--surface, #141417)",
          borderColor: "var(--border, #26262b)",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <div className="row-icon" style={{ background: "rgba(59, 130, 246, 0.14)", color: "var(--accent, #3B82F6)" }}>
            <FolderSync size={17} />
          </div>
          <div>
            <div style={{ fontSize: 14, fontWeight: 600 }}>Paired device folders</div>
            <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
              Non-destructive sync keeps both copies on conflict and preserves destination-only files.
            </div>
          </div>
        </div>
        <select
          className="select"
          aria-label="Sync peer"
          value={target}
          disabled={busy || peers.length === 0}
          onChange={e => {
            setTarget(e.target.value);
            setStatus("");
            setError("");
            setLastReport(null);
          }}
        >
          <option value="">Choose a device…</option>
          {peers.map(item => (
            <option key={item.peer_id} value={item.peer_id}>
              {item.name} · {item.online ? "Online" : "Offline"}
            </option>
          ))}
        </select>
      </div>

      {!peer ? (
        <EmptyState
          icon={<FolderSync size={30} strokeWidth={1.5} />}
          title={peers.length === 0 ? "No paired devices yet" : "Select a device to manage sync folders"}
          description={
            peers.length === 0
              ? "Pair a phone, tablet, or PC under Devices to configure encrypted folder synchronization."
              : "Choose a paired device above to send local folders or authorize an incoming receive folder."
          }
        />
      ) : (
        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(300px, 1fr))", gap: 12 }}>
          {/* Outgoing / Send card */}
          <div
            className="card"
            style={{
              display: "flex",
              flexDirection: "column",
              gap: 14,
              background: "var(--surface, #141417)",
              borderColor: source ? "var(--accent-border, rgba(59, 130, 246, 0.35))" : "var(--border, #26262b)",
            }}
          >
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
              <div style={{ display: "flex", alignItems: "center", gap: 8, minWidth: 0 }}>
                <span className="status-dot" style={{ background: peer.online && source ? "var(--connected, #22c55e)" : "var(--text-muted)" }} />
                <span style={{ fontWeight: 600, fontSize: 14, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  Send to {peer.name}
                </span>
              </div>
              <span
                className="pill"
                style={{
                  background: "rgba(59, 130, 246, 0.12)",
                  borderColor: "rgba(59, 130, 246, 0.32)",
                  color: "var(--accent, #3B82F6)",
                  fontSize: 11,
                }}
              >
                <ArrowRight size={11} /> Send Only
              </span>
            </div>

            <div
              style={{
                display: "flex",
                alignItems: "center",
                gap: 8,
                padding: "9px 11px",
                borderRadius: "var(--radius-sm)",
                background: "var(--surface-elevated, #202024)",
                border: "1px solid var(--border-subtle, #26262b)",
                fontSize: 12.5,
                color: source ? "var(--text)" : "var(--text-muted)",
                minHeight: 38,
              }}
            >
              <Folder size={14} style={{ flexShrink: 0, color: source ? "var(--accent, #3B82F6)" : "var(--text-muted)" }} />
              <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", fontFamily: source ? "ui-monospace, Consolas, monospace" : "inherit", fontSize: source ? 12 : 12.5 }}>
                {source || "No source folder selected"}
              </span>
            </div>

            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8, flexWrap: "wrap", marginTop: "auto" }}>
              <button
                type="button"
                className="btn btn-sm"
                disabled={busy}
                onClick={() => void perform(async () => {
                  const path = await chooseFolder(false);
                  if (path) setSource(path);
                })}
              >
                <FolderOpen size={13} /> {source ? "Change folder" : "Choose folder"}
              </button>
              <button
                type="button"
                className="btn btn-primary btn-sm"
                style={{ background: "var(--accent, #3B82F6)", borderColor: "var(--accent, #3B82F6)", color: "#fff" }}
                disabled={busy || !source || !peer.online}
                onClick={() => void perform(async () => {
                  setStatus("Comparing and synchronizing changed files…");
                  const report = await sync(target, source);
                  setLastReport(report);
                  setStatus(`Synced with ${peer.name}.`);
                })}
              >
                <FolderSync size={13} /> {busy ? "Syncing…" : "Sync now"}
              </button>
            </div>
          </div>

          {/* Incoming / Receive card */}
          <div
            className="card"
            style={{
              display: "flex",
              flexDirection: "column",
              gap: 14,
              background: "var(--surface, #141417)",
              borderColor: hasReceive ? "rgba(52, 211, 153, 0.32)" : "var(--border, #26262b)",
            }}
          >
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
              <div style={{ display: "flex", alignItems: "center", gap: 8, minWidth: 0 }}>
                <span className="status-dot" style={{ background: hasReceive ? "var(--connected, #22c55e)" : "var(--text-muted)" }} />
                <span style={{ fontWeight: 600, fontSize: 14, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  Receive from {peer.name}
                </span>
              </div>
              <span className={`pill ${hasReceive ? "ok" : ""}`} style={{ fontSize: 11 }}>
                {directionGlyph} {hasReceive ? "Receive Only" : directionLabel === "Not configured" ? "Inactive" : "Receive"}
              </span>
            </div>

            <div
              style={{
                display: "flex",
                alignItems: "center",
                gap: 8,
                padding: "9px 11px",
                borderRadius: "var(--radius-sm)",
                background: "var(--surface-elevated, #202024)",
                border: "1px solid var(--border-subtle, #26262b)",
                fontSize: 12.5,
                color: hasReceive ? "var(--text)" : "var(--text-muted)",
                minHeight: 38,
              }}
            >
              <Folder size={14} style={{ flexShrink: 0, color: hasReceive ? "var(--connected, #34d399)" : "var(--text-muted)" }} />
              <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", fontFamily: hasReceive ? "ui-monospace, Consolas, monospace" : "inherit", fontSize: hasReceive ? 12 : 12.5 }}>
                {peer.sync_destination || "No receive folder authorized"}
              </span>
            </div>

            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8, flexWrap: "wrap", marginTop: "auto" }}>
              <button
                type="button"
                className="btn btn-sm"
                disabled={busy}
                onClick={() => void perform(async () => {
                  if (await configureDestination(target)) setStatus("Receive folder authorized.");
                })}
              >
                <FolderOpen size={13} /> {hasReceive ? "Change folder" : "Authorize folder"}
              </button>
              {hasReceive && (
                <button
                  type="button"
                  className="btn btn-danger btn-sm"
                  disabled={busy}
                  onClick={() => void perform(async () => {
                    await clearDestination(target);
                    setStatus("Receive folder removed.");
                  })}
                >
                  <Trash2 size={13} /> Stop receiving
                </button>
              )}
            </div>
          </div>
        </div>
      )}

      {/* Compact peer status footer when paired */}
      {peer && (hasSend || hasReceive) && (
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 10,
            flexWrap: "wrap",
            padding: "8px 12px",
            borderRadius: "var(--radius-sm)",
            background: "var(--surface-elevated, #202024)",
            border: "1px solid var(--border-subtle, #26262b)",
            fontSize: 12,
            color: "var(--text-secondary)",
          }}
        >
          <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
            <DeviceIcon type={peer.device_type} size={14} />
            <strong style={{ color: "var(--text)" }}>{peer.name}</strong>
            <span>·</span>
            <span style={{ color: peer.online ? "var(--connected)" : "var(--text-muted)" }}>
              {peer.online ? "Ready" : "Offline"}
            </span>
          </span>
          <span style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
            {directionGlyph} {directionLabel}
          </span>
        </div>
      )}

      {lastReport && (
        <div className="telemetry-strip">
          <span className="telemetry-pill">Copied <strong>{lastReport.copied_files}</strong></span>
          <span className="telemetry-pill">Unchanged <strong>{lastReport.skipped_unchanged}</strong></span>
          <span className="telemetry-pill">Transferred <strong>{formatBytes(lastReport.copied_bytes)}</strong></span>
          {lastReport.conflict_copies > 0 && (
            <span className="telemetry-pill">Conflicts kept <strong>{lastReport.conflict_copies}</strong></span>
          )}
        </div>
      )}

      {error && (
        <FriendlyErrorCard
          error={error}
          peerName={peer?.name}
          featureHint="Folder sync"
        />
      )}
      {status && !error && <div className="alert ok" role="status">{status}</div>}
    </div>
  );
}
