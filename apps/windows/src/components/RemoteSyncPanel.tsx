import { useState } from "react";
import type { RuntimeTrustedPeer } from "../hooks/useUnifyAgent";

interface Props {
  peers: RuntimeTrustedPeer[];
  chooseFolder: (destination: boolean) => Promise<string | null>;
  configureDestination: (peerId: string) => Promise<boolean>;
  clearDestination: (peerId: string) => Promise<void>;
  sync: (peerId: string, source: string) => Promise<{ copied_files: number; skipped_unchanged: number; copied_bytes: number; conflict_copies: number }>;
}

export function RemoteSyncPanel({ peers, chooseFolder, configureDestination, clearDestination, sync }: Props) {
  const [target, setTarget] = useState("");
  const [source, setSource] = useState("");
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState(false);
  const peer = peers.find(item => item.peer_id === target);

  async function perform(action: () => Promise<void>) {
    setBusy(true);
    setStatus("");
    try { await action(); } catch (error) { setStatus(String(error)); }
    finally { setBusy(false); }
  }

  return <section className="card" aria-live="polite">
    <h2>Folder synchronization</h2>
    <p>Choose a trusted device and a source folder. The receiving device must separately authorize its destination folder.</p>
    <select aria-label="Sync peer" value={target} disabled={busy} onChange={e => { setTarget(e.target.value); setStatus(""); }}>
      <option value="">Choose a device</option>
      {peers.map(item => <option key={item.peer_id} value={item.peer_id}>{item.name} · {item.online ? "Online" : "Offline"}</option>)}
    </select>
    {peer && <div style={{ display: "grid", gap: 10, marginTop: 14 }}>
      <h3 style={{ margin: 0 }}>Send from this PC to {peer.name}</h3>
      <div style={{ display: "flex", gap: 10, alignItems: "center" }}>
        <button disabled={busy} onClick={() => void perform(async () => { const path = await chooseFolder(false); if (path) setSource(path); })}>Choose source folder</button>
        <span style={{ overflowWrap: "anywhere" }}>{source || "No source selected"}</span>
      </div>
      <button disabled={busy || !source || !peer.online} onClick={() => void perform(async () => {
        setStatus("Comparing the selected folder and synchronizing changed files…");
        const report = await sync(target, source);
        setStatus(`${report.copied_files} files copied · ${report.skipped_unchanged} unchanged · ${report.conflict_copies} conflict copies · ${report.copied_bytes.toLocaleString()} bytes`);
      })}>{busy ? "Working…" : "Synchronize to device"}</button>
      <h3 style={{ margin: "12px 0 0" }}>Receive from {peer.name} on this PC</h3>
      <p style={{ margin: 0, overflowWrap: "anywhere" }}>{peer.sync_destination || "No receive folder authorized"}</p>
      <div style={{ display: "flex", gap: 8 }}>
        <button disabled={busy} onClick={() => void perform(async () => { if (await configureDestination(target)) setStatus("Receive folder authorized for this device."); })}>Choose receive folder</button>
        <button disabled={busy || !peer.sync_destination} onClick={() => void perform(async () => { await clearDestination(target); setStatus("Receive folder authorization removed."); })}>Stop receiving</button>
      </div>
      <small>Conflicting files keep both copies. Destination-only files are preserved.</small>
    </div>}
    {status && <p role="status">{status}</p>}
  </section>;
}
