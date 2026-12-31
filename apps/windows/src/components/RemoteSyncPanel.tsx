import { useState } from "react";
import { FolderSync } from "lucide-react";
import type { RuntimeTrustedPeer } from "../hooks/useUnifyAgent";

interface Props {
  peers: RuntimeTrustedPeer[];
  chooseFolder: (destination: boolean) => Promise<string | null>;
  configureDestination: (peerId: string) => Promise<boolean>;
  clearDestination: (peerId: string) => Promise<void>;
  sync: (peerId: string, source: string) => Promise<{ copied_files: number; skipped_unchanged: number; copied_bytes: number; conflict_copies: number }>;
}

export function RemoteSyncPanel({ peers, chooseFolder, configureDestination, clearDestination, sync }: Props) {
  const [target, setTarget] = useState(() => peers.find(p => p.online)?.peer_id ?? peers[0]?.peer_id ?? "");
  const [source, setSource] = useState("");
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState(false);
  const peer = peers.find(item => item.peer_id === target);

  async function perform(action: () => Promise<void>) {
    setBusy(true);
    setStatus("");
    try { await action(); } catch (error) { setStatus(error instanceof Error ? error.message : String(error)); }
    finally { setBusy(false); }
  }

  return (
    <div className="card" style={{ display: "flex", flexDirection: "column", gap: 14 }} aria-live="polite">
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
        <div>
          <h3 className="section-heading">Folder synchronization</h3>
          <p className="page-subtitle" style={{ fontSize: 13 }}>
            Non-destructive sync keeps both copies on conflict and preserves destination-only files.
          </p>
        </div>
        <select className="select" aria-label="Sync peer" value={target} disabled={busy} onChange={e => { setTarget(e.target.value); setStatus(""); }}>
          <option value="">Choose a device…</option>
          {peers.map(item => <option key={item.peer_id} value={item.peer_id}>{item.name} · {item.online ? "Online" : "Offline"}</option>)}
        </select>
      </div>

      {peer && (
        <div style={{ display: "grid", gap: 14 }}>
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            <div style={{ fontSize: 13, fontWeight: 600 }}>Send to {peer.name}</div>
            <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
              <button type="button" className="btn" disabled={busy} onClick={() => void perform(async () => { const path = await chooseFolder(false); if (path) setSource(path); })}>
                Choose source folder
              </button>
              <span style={{ fontSize: 12.5, color: "var(--text-secondary)", overflowWrap: "anywhere", flex: 1 }}>
                {source || "No source selected"}
              </span>
              <button
                type="button"
                className="btn btn-primary"
                disabled={busy || !source || !peer.online}
                onClick={() => void perform(async () => {
                  setStatus("Comparing and synchronizing changed files…");
                  const report = await sync(target, source);
                  setStatus(`${report.copied_files} copied · ${report.skipped_unchanged} unchanged · ${report.conflict_copies} conflict copies`);
                })}
              >
                <FolderSync size={14} /> {busy ? "Syncing…" : "Sync now"}
              </button>
            </div>
          </div>

          <div style={{ borderTop: "1px solid var(--border-subtle)", paddingTop: 12, display: "flex", flexDirection: "column", gap: 8 }}>
            <div style={{ fontSize: 13, fontWeight: 600 }}>Receive from {peer.name}</div>
            <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
              <span style={{ fontSize: 12.5, color: "var(--text-secondary)", overflowWrap: "anywhere", flex: 1 }}>
                {peer.sync_destination || "No receive folder authorized"}
              </span>
              <button type="button" className="btn" disabled={busy} onClick={() => void perform(async () => { if (await configureDestination(target)) setStatus("Receive folder authorized."); })}>
                Choose receive folder
              </button>
              {peer.sync_destination && (
                <button type="button" className="btn btn-danger btn-sm" disabled={busy} onClick={() => void perform(async () => { await clearDestination(target); setStatus("Receive folder removed."); })}>
                  Stop receiving
                </button>
              )}
            </div>
          </div>
        </div>
      )}

      {status && <div className="alert" role="status">{status}</div>}
    </div>
  );
}
