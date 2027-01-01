import { useState } from "react";
import { ArrowRight, Folder, FolderOpen, FolderSync } from "lucide-react";
import type { RuntimeTrustedPeer } from "../../hooks/useUnifyAgent";
import { RemoteSyncPanel } from "../RemoteSyncPanel";
import { formatBytes } from "../ui/DeviceIcon";
import { FriendlyErrorCard } from "../ui/Primitives";

export interface FolderSyncViewProps {
  peers: RuntimeTrustedPeer[];
  onChooseSyncFolder: () => Promise<string>;
  onChoosePeerSyncDest: (peerId: string) => Promise<string>;
  onClearPeerSyncDest: (peerId: string) => Promise<void>;
  onSyncFolderToPeer: (peerId: string, path: string) => Promise<unknown>;
  onRunOneWaySync: (src: string, dst: string) => Promise<unknown>;
}

interface SyncReport {
  copied_files: number;
  skipped_unchanged: number;
  copied_bytes: number;
  conflict_copies: number;
}

function normalizeReport(raw: unknown): SyncReport {
  if (raw && typeof raw === "object") {
    const obj = raw as Partial<SyncReport>;
    return {
      copied_files: Number(obj.copied_files ?? 0),
      skipped_unchanged: Number(obj.skipped_unchanged ?? 0),
      copied_bytes: Number(obj.copied_bytes ?? 0),
      conflict_copies: Number(obj.conflict_copies ?? 0),
    };
  }
  return { copied_files: 0, skipped_unchanged: 0, copied_bytes: 0, conflict_copies: 0 };
}

export function FolderSyncView({
  peers,
  onChooseSyncFolder,
  onChoosePeerSyncDest,
  onClearPeerSyncDest,
  onSyncFolderToPeer,
  onRunOneWaySync,
}: FolderSyncViewProps) {
  const [srcDir, setSrcDir] = useState("");
  const [dstDir, setDstDir] = useState("");
  const [localBusy, setLocalBusy] = useState(false);
  const [localStatus, setLocalStatus] = useState("");
  const [localError, setLocalError] = useState("");
  const [localReport, setLocalReport] = useState<SyncReport | null>(null);

  const onlinePeers = peers.filter(p => p.online).length;
  const configuredReceivers = peers.filter(p => Boolean(p.sync_destination)).length;

  const pickSrc = async () => {
    try {
      const path = await onChooseSyncFolder();
      if (path) {
        setSrcDir(path);
        setLocalError("");
      }
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : String(err));
    }
  };

  const pickDst = async () => {
    try {
      const path = await onChooseSyncFolder();
      if (path) {
        setDstDir(path);
        setLocalError("");
      }
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : String(err));
    }
  };

  const runLocalSync = async () => {
    if (!srcDir || !dstDir || localBusy) return;
    setLocalBusy(true);
    setLocalError("");
    setLocalStatus("Scanning folders and copying changed files…");
    try {
      const raw = await onRunOneWaySync(srcDir, dstDir);
      const report = normalizeReport(raw);
      setLocalReport(report);
      setLocalStatus("One-way folder sync completed.");
    } catch (err) {
      setLocalStatus("");
      setLocalError(err instanceof Error ? err.message : String(err));
    } finally {
      setLocalBusy(false);
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 20 }}>
      {/* Clean Top Summary Strip */}
      <div className="telemetry-strip">
        <span className="telemetry-pill">
          <span className="status-dot" style={{ background: onlinePeers > 0 ? "var(--connected, #22c55e)" : "var(--text-muted)" }} />
          Online peers <strong>{onlinePeers}</strong>
        </span>
        <span className="telemetry-pill">
          Receive folders <strong>{configuredReceivers}</strong>
        </span>
        <span className="telemetry-pill">
          Conflict policy <strong>Keep both copies</strong>
        </span>
      </div>

      {/* Syncthing-style Paired Device Folders */}
      <RemoteSyncPanel
        peers={peers}
        chooseFolder={async () => {
          const path = await onChooseSyncFolder();
          return path || null;
        }}
        configureDestination={async peerId => {
          const dest = await onChoosePeerSyncDest(peerId);
          return Boolean(dest);
        }}
        clearDestination={onClearPeerSyncDest}
        sync={async (peerId, source) => {
          const raw = await onSyncFolderToPeer(peerId, source);
          return normalizeReport(raw);
        }}
      />

      {/* Local One-Way Folder Mirror Card */}
      <div
        className="card"
        style={{
          display: "flex",
          flexDirection: "column",
          gap: 14,
          background: "var(--surface, #141417)",
          borderColor: "var(--border, #26262b)",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10, flexWrap: "wrap" }}>
          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <div
              className="row-icon"
              style={{
                background: "var(--surface-elevated, #202024)",
                color: "var(--accent, #3B82F6)",
              }}
            >
              <FolderSync size={17} />
            </div>
            <div>
              <div style={{ fontSize: 14, fontWeight: 600 }}>Local folder mirror</div>
              <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                Mirror a local folder into a backup drive or second directory without deleting destination-only files.
              </div>
            </div>
          </div>
          <span
            className="pill"
            style={{
              background: "rgba(59, 130, 246, 0.12)",
              borderColor: "rgba(59, 130, 246, 0.3)",
              color: "var(--accent, #3B82F6)",
              fontSize: 11,
            }}
          >
            <ArrowRight size={11} /> One-Way
          </span>
        </div>

        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(240px, 1fr))", gap: 10 }}>
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 8,
              padding: "9px 11px",
              borderRadius: "var(--radius-sm)",
              background: "var(--surface-elevated, #202024)",
              border: "1px solid var(--border-subtle, #26262b)",
            }}
          >
            <div style={{ display: "flex", alignItems: "center", gap: 8, minWidth: 0 }}>
              <Folder size={14} style={{ color: srcDir ? "var(--accent, #3B82F6)" : "var(--text-muted)", flexShrink: 0 }} />
              <span
                style={{
                  fontSize: 12,
                  color: srcDir ? "var(--text)" : "var(--text-muted)",
                  fontFamily: srcDir ? "ui-monospace, Consolas, monospace" : "inherit",
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                  whiteSpace: "nowrap",
                }}
                title={srcDir}
              >
                {srcDir || "Source folder…"}
              </span>
            </div>
            <button type="button" className="btn btn-sm" disabled={localBusy} onClick={() => void pickSrc()}>
              <FolderOpen size={13} /> Choose
            </button>
          </div>

          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 8,
              padding: "9px 11px",
              borderRadius: "var(--radius-sm)",
              background: "var(--surface-elevated, #202024)",
              border: "1px solid var(--border-subtle, #26262b)",
            }}
          >
            <div style={{ display: "flex", alignItems: "center", gap: 8, minWidth: 0 }}>
              <Folder size={14} style={{ color: dstDir ? "var(--connected, #22c55e)" : "var(--text-muted)", flexShrink: 0 }} />
              <span
                style={{
                  fontSize: 12,
                  color: dstDir ? "var(--text)" : "var(--text-muted)",
                  fontFamily: dstDir ? "ui-monospace, Consolas, monospace" : "inherit",
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                  whiteSpace: "nowrap",
                }}
                title={dstDir}
              >
                {dstDir || "Destination folder…"}
              </span>
            </div>
            <button type="button" className="btn btn-sm" disabled={localBusy} onClick={() => void pickDst()}>
              <FolderOpen size={13} /> Choose
            </button>
          </div>
        </div>

        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10, flexWrap: "wrap" }}>
          <div style={{ fontSize: 12.5, color: "var(--text-muted)" }}>
            {srcDir && dstDir ? "Ready to sync changed files." : "Choose both folders to enable one-way sync."}
          </div>
          <button
            type="button"
            className="btn btn-primary btn-sm"
            style={{ background: "var(--accent, #3B82F6)", borderColor: "var(--accent, #3B82F6)", color: "#fff" }}
            disabled={!srcDir || !dstDir || localBusy}
            onClick={() => void runLocalSync()}
          >
            <FolderSync size={13} /> {localBusy ? "Syncing…" : "Run one-way sync"}
          </button>
        </div>

        {localReport && (
          <div className="telemetry-strip">
            <span className="telemetry-pill">Copied <strong>{localReport.copied_files}</strong></span>
            <span className="telemetry-pill">Unchanged <strong>{localReport.skipped_unchanged}</strong></span>
            <span className="telemetry-pill">Transferred <strong>{formatBytes(localReport.copied_bytes)}</strong></span>
            {localReport.conflict_copies > 0 && (
              <span className="telemetry-pill">Conflicts kept <strong>{localReport.conflict_copies}</strong></span>
            )}
          </div>
        )}

        {localError && <FriendlyErrorCard error={localError} featureHint="Local folder sync" />}
        {localStatus && !localError && <div className="alert ok" role="status">{localStatus}</div>}
      </div>
    </div>
  );
}
