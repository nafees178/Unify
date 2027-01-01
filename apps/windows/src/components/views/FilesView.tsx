import { useEffect, useState } from "react";
import { CheckCircle2, FileUp, FolderOpen, Send, X } from "lucide-react";

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const fn = (window as { __TAURI_INTERNALS__?: { invoke?: (c: string, a?: Record<string, unknown>) => Promise<T> } }).__TAURI_INTERNALS__?.invoke;
  if (!fn) throw new Error("Tauri runtime unavailable");
  return fn(cmd, args);
}
import type { RuntimeSnapshot } from "../../hooks/useUnifyAgent";
import { LocalBackupPanel } from "../LocalBackupPanel";
import { RemoteSyncPanel } from "../RemoteSyncPanel";
import { formatBytes, formatRelativeTime } from "../ui/DeviceIcon";
import { PermissionErrorNotice, ProgressBar } from "../ui/Primitives";

interface FilesViewProps {
  runtime: RuntimeSnapshot | null;
  onPickAndSend: (peerId: string) => Promise<string>;
  onOpenReceivedFile: (transferId: string, showFolder: boolean) => Promise<void>;
  onOpenReceivedFolder: () => Promise<string | null>;
  chooseSyncFolder: (destination: boolean) => Promise<string | null>;
  configureDestination: (peerId: string) => Promise<boolean>;
  clearDestination: (peerId: string) => Promise<void>;
  syncToPeer: (peerId: string, source: string) => Promise<{ copied_files: number; skipped_unchanged: number; copied_bytes: number; conflict_copies: number }>;
  runLocalBackup: (source: string, destination: string) => Promise<{ copied_files: number; skipped_unchanged: number; copied_bytes: number; conflict_copies: number } | null>;
  onOpenDevicePermissions?: (peerId: string) => void;
}

export function FilesView({
  runtime,
  onPickAndSend,
  onOpenReceivedFile,
  onOpenReceivedFolder,
  chooseSyncFolder,
  configureDestination,
  clearDestination,
  syncToPeer,
  runLocalBackup,
  onOpenDevicePermissions,
}: FilesViewProps) {
  const peers = runtime?.trusted_peers ?? [];
  const transfers = runtime?.transfers ?? [];
  const [target, setTarget] = useState(() => peers.find(p => p.online)?.peer_id ?? peers[0]?.peer_id ?? "");
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("");
  const [error, setError] = useState("");
  const [tab, setTab] = useState<"share" | "sync">("share");
  const [dragActive, setDragActive] = useState(false);
  const [droppedNames, setDroppedNames] = useState<string[]>([]);
  const [receiveFolder, setReceiveFolder] = useState("");

  useEffect(() => {
    void invoke<string>("get_receive_folder").then(setReceiveFolder).catch(() => {});
  }, []);

  async function pickReceiveFolder() {
    try {
      const next = await invoke<string | null>("choose_receive_folder");
      if (next) {
        setReceiveFolder(next);
        setStatus(`Receive folder updated to ${next}`);
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }

  const selectedPeer = peers.find(p => p.peer_id === target);

  async function sendFiles() {
    if (!selectedPeer?.online || busy) return;
    setBusy(true);
    setStatus("");
    setError("");
    try {
      const msg = await onPickAndSend(target);
      if (msg.toLowerCase().includes("sent 0 ") || msg.toLowerCase().startsWith("failed")) {
        setError(msg);
      } else {
        setStatus(msg || `Transfer queued to ${selectedPeer.name}.`);
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
        <div className="segmented" role="tablist">
          <button type="button" role="tab" aria-selected={tab === "share"} className={tab === "share" ? "active" : ""} onClick={() => setTab("share")}>
            Send & Transfers
          </button>
          <button type="button" role="tab" aria-selected={tab === "sync"} className={tab === "sync" ? "active" : ""} onClick={() => setTab("sync")}>
            Folder Sync & Backup
          </button>
        </div>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <button type="button" className="btn btn-sm btn-ghost" title={receiveFolder} onClick={() => void pickReceiveFolder()}>
            Change receive folder
          </button>
          <button type="button" className="btn btn-sm" onClick={() => void onOpenReceivedFolder()}>
            <FolderOpen size={14} /> Open received folder
          </button>
        </div>
      </div>
      {receiveFolder && (
        <div style={{ fontSize: 12, color: "var(--text-secondary)", marginTop: -8 }}>
          Saving incoming files to: <code>{receiveFolder}</code>
        </div>
      )}

      {tab === "share" ? (
        <>
          <div
            className={`drop-zone ${dragActive ? "active" : ""}`}
            onDragOver={e => { e.preventDefault(); setDragActive(true); }}
            onDragLeave={() => setDragActive(false)}
            onDrop={e => {
              e.preventDefault();
              setDragActive(false);
              const names = Array.from(e.dataTransfer.files ?? []).map(f => f.name).filter(Boolean);
              if (names.length > 0) {
                setDroppedNames(names);
                setError("");
                setStatus("");
              } else {
                setDroppedNames([]);
                setStatus("Drop files here, or click Choose files to send them securely.");
              }
            }}
          >
            <div className="row-icon" style={{ width: 48, height: 48, borderRadius: 14 }}>
              <FileUp size={24} />
            </div>
            <div style={{ fontSize: 16, fontWeight: 600 }}>Send files to your devices</div>
            <div style={{ fontSize: 13, color: "var(--text-secondary)", maxWidth: 380 }}>
              Choose a recipient device and pick files to transfer securely over your local network.
            </div>
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap", justifyContent: "center", marginTop: 6 }}>
              <select className="select" aria-label="File recipient" value={target} disabled={busy} onChange={e => setTarget(e.target.value)}>
                <option value="">Select recipient…</option>
                {peers.map(p => (
                  <option key={p.peer_id} value={p.peer_id}>{p.name} · {p.online ? "Online" : "Offline"}</option>
                ))}
              </select>
              <button type="button" className="btn btn-primary" disabled={!selectedPeer?.online || busy} onClick={() => void sendFiles()}>
                <Send size={14} /> {busy ? "Sending…" : "Choose files"}
              </button>
            </div>
          </div>

          {droppedNames.length > 0 && (
            <div className="alert info" role="status" style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10, flexWrap: "wrap" }}>
              <div>
                <strong>Detected {droppedNames.length === 1 ? "file" : `${droppedNames.length} files`}:</strong>{" "}
                {droppedNames.slice(0, 4).join(", ")}{droppedNames.length > 4 ? ` +${droppedNames.length - 4} more` : ""}.{" "}
                <span style={{ color: "var(--text-secondary)" }}>
                  WebView sandboxing hides full file paths on drop — click <strong>Choose files</strong> to select and send them securely.
                </span>
              </div>
              <div style={{ display: "flex", gap: 6 }}>
                <button
                  type="button"
                  className="btn btn-sm btn-primary"
                  disabled={!selectedPeer?.online || busy}
                  onClick={() => { setDroppedNames([]); void sendFiles(); }}
                >
                  Choose files
                </button>
                <button type="button" className="btn btn-sm btn-ghost" onClick={() => setDroppedNames([])}>
                  Dismiss
                </button>
              </div>
            </div>
          )}

          {error && (
            <PermissionErrorNotice
              message={error}
              peerName={selectedPeer?.name}
              featureHint="Receive files"
              onOpenPermissions={target && onOpenDevicePermissions ? () => onOpenDevicePermissions(target) : undefined}
              onRetry={selectedPeer?.online && !busy ? () => void sendFiles() : undefined}
            />
          )}
          {status && <div className="alert ok" role="status">{status}</div>}

          <section>
            <div className="section-row">
              <h2 className="section-heading">Transfer history ({transfers.length})</h2>
            </div>
            {transfers.length === 0 ? (
              <div className="list-row" style={{ color: "var(--text-secondary)", fontSize: 13 }}>
                Files you send and receive will appear here with progress and verification status.
              </div>
            ) : (
              <div className="list-stack">
                {transfers.map(tx => {
                  const pct = tx.total_bytes > 0 ? Math.min(100, Math.round((tx.committed_bytes / tx.total_bytes) * 100)) : 0;
                  const done = tx.state === "completed";
                  const failed = tx.state === "failed" || tx.state === "cancelled" || tx.state === "rejected";
                  return (
                    <div key={tx.transfer_id} className="list-row" style={{ flexDirection: "column", alignItems: "stretch", gap: 8 }}>
                      <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
                        <div className={`row-icon ${done ? "ok" : failed ? "warn" : ""}`}>
                          {done ? <CheckCircle2 size={17} /> : <FileUp size={17} />}
                        </div>
                        <div className="row-body">
                          <div className="row-title">{tx.file_name}</div>
                          <div className="row-subtitle">
                            {tx.direction === "receive" ? "From" : "To"} {tx.peer_name} · {formatBytes(tx.committed_bytes)} / {formatBytes(tx.total_bytes)} ({pct}%) · {tx.state} · {formatRelativeTime(tx.updated_at_ms)}
                          </div>
                        </div>
                        <span className={`pill ${done ? "ok" : failed ? "warn" : "accent"}`}>
                          {done ? "Verified" : failed ? tx.state : `${pct}%`}
                        </span>
                        {!done && !failed && (
                          <button
                            type="button"
                            className="btn btn-sm btn-ghost"
                            onClick={() => void invoke("cancel_file_transfer", { transferId: tx.transfer_id }).catch((err: unknown) => setError(String(err)))}
                          >
                            <X size={13} /> Cancel
                          </button>
                        )}
                        {tx.saved_path && (
                          <div style={{ display: "flex", gap: 6 }}>
                            <button type="button" className="btn btn-sm" onClick={() => void onOpenReceivedFile(tx.transfer_id, false)}>Open</button>
                            <button type="button" className="btn btn-sm btn-ghost" onClick={() => void onOpenReceivedFile(tx.transfer_id, true)}>Folder</button>
                          </div>
                        )}
                      </div>
                      {!done && !failed && <ProgressBar value={pct} tone="accent" />}
                    </div>
                  );
                })}
              </div>
            )}
          </section>
        </>
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          <RemoteSyncPanel
            peers={peers}
            chooseFolder={chooseSyncFolder}
            configureDestination={configureDestination}
            clearDestination={clearDestination}
            sync={syncToPeer}
          />
          <LocalBackupPanel chooseFolder={chooseSyncFolder} runBackup={runLocalBackup} />
        </div>
      )}
    </div>
  );
}
