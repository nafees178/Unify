import { useState } from "react";
import { Clipboard, Copy, RefreshCw, Send, ShieldAlert } from "lucide-react";
import type { RuntimeSnapshot } from "../../hooks/useUnifyAgent";
import { PermissionErrorNotice, ToggleSwitch } from "../ui/Primitives";

export interface ClipboardHistoryEntry {
  text: string;
  target: string;
  at: string;
}

interface ClipboardViewProps {
  runtime: RuntimeSnapshot | null;
  autoSync: boolean;
  onAutoSyncChange: (next: boolean) => void;
  target: string;
  onTargetChange: (peerId: string) => void;
  history: ClipboardHistoryEntry[];
  onRecordHistory: (entry: ClipboardHistoryEntry) => void;
  autoStatus: string;
  autoError: string;
  onSetPaused: (paused: boolean) => Promise<void>;
  onReadLocal: () => Promise<string | null>;
  onApplyLocal: (text: string) => Promise<boolean | null>;
  onSendToPeer: (peerId: string, text: string) => Promise<string | null>;
  onOpenDevicePermissions?: (peerId: string) => void;
}

export function ClipboardView({
  runtime,
  autoSync,
  onAutoSyncChange,
  target,
  onTargetChange,
  history,
  onRecordHistory,
  autoStatus,
  autoError,
  onSetPaused,
  onReadLocal,
  onApplyLocal,
  onSendToPeer,
  onOpenDevicePermissions,
}: ClipboardViewProps) {
  const peers = runtime?.trusted_peers ?? [];
  const paused = runtime?.clipboard_paused ?? false;
  const [draft, setDraft] = useState("");
  const [status, setStatus] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  const selectedPeer = peers.find(p => p.peer_id === target);

  async function handleSend() {
    const trimmed = draft.trim();
    if (!trimmed) return;
    setStatus(""); setError("");
    if (/^\d{6,8}$/.test(trimmed)) {
      setError("Looks like a one-time code. Automatic send suppressed for privacy.");
      return;
    }
    setBusy(true);
    try {
      if (target) {
        if (!selectedPeer?.online) throw new Error(`${selectedPeer?.name ?? "Device"} is offline.`);
        await onSendToPeer(target, trimmed);
        setStatus(`Sent to ${selectedPeer.name}.`);
        onRecordHistory({ text: trimmed, target: selectedPeer.name, at: new Date().toLocaleTimeString() });
      } else {
        const ok = await onApplyLocal(trimmed);
        if (ok === false) throw new Error("Windows clipboard write failed.");
        setStatus("Copied to this PC's clipboard.");
        onRecordHistory({ text: trimmed, target: "This PC", at: new Date().toLocaleTimeString() });
      }
      setDraft("");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <div className="card card-compact" style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <div className={`row-icon ${paused ? "warn" : "ok"}`}>
            {paused ? <ShieldAlert size={18} /> : <Clipboard size={18} />}
          </div>
          <div>
            <div className="row-title">{paused ? "Clipboard sync paused" : autoSync ? "Background auto-sync active" : "Clipboard ready"}</div>
            <div className="row-subtitle">
              {paused
                ? "Incoming and outgoing clipboard requests are blocked."
                : autoSync
                  ? `Monitors PC copies across all views and sends to ${selectedPeer?.name ?? "selected device"}.`
                  : "Send text securely to any connected device."}
            </div>
          </div>
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: 16, flexWrap: "wrap" }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <RefreshCw size={13} style={{ color: autoSync && !paused ? "var(--connected)" : "var(--text-muted)" }} />
            <span style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>Auto-sync PC copies</span>
            <ToggleSwitch checked={autoSync} disabled={paused} label="Auto-sync PC clipboard copies" onChange={onAutoSyncChange} />
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <span style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>Private pause</span>
            <ToggleSwitch checked={paused} label="Private pause clipboard" onChange={next => void onSetPaused(next)} />
          </div>
        </div>
      </div>

      <div className="card" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap", justifyContent: "space-between" }}>
          <select className="select" aria-label="Clipboard target device" value={target} onChange={e => onTargetChange(e.target.value)}>
            <option value="">This PC clipboard</option>
            {peers.map(p => (
              <option key={p.peer_id} value={p.peer_id}>{p.name} · {p.online ? "Online" : "Offline"}</option>
            ))}
          </select>
          <button
            type="button"
            className="btn btn-sm"
            onClick={async () => {
              const text = await onReadLocal();
              if (text) setDraft(text);
              else setStatus("Local clipboard is empty or unavailable.");
            }}
          >
            <Copy size={13} /> Paste current PC clipboard
          </button>
        </div>
        <textarea
          className="textarea"
          aria-label="Clipboard text"
          placeholder="Paste or type text to share…"
          value={draft}
          onChange={e => setDraft(e.target.value)}
        />
        <div style={{ display: "flex", justifyContent: "flex-end" }}>
          <button type="button" className="btn btn-primary" disabled={busy || !draft.trim() || (!!target && paused)} onClick={() => void handleSend()}>
            <Send size={14} /> {target ? `Send to ${selectedPeer?.name ?? "device"}` : "Copy locally"}
          </button>
        </div>
        {(error || autoError) && (
          <PermissionErrorNotice
            message={error || autoError}
            peerName={selectedPeer?.name}
            featureHint="Receive clipboard"
            onOpenPermissions={target && onOpenDevicePermissions ? () => onOpenDevicePermissions(target) : undefined}
            onRetry={draft.trim() && !busy ? () => void handleSend() : undefined}
          />
        )}
        {(status || autoStatus) && <div className="alert ok">{status || autoStatus}</div>}
      </div>

      <section>
        <div className="section-row">
          <h2 className="section-heading">History ({history.length})</h2>
        </div>
        {history.length === 0 ? (
          <div className="list-row" style={{ color: "var(--text-secondary)", fontSize: 13 }}>
            Recent clipboard items sent manually or via auto-sync will appear here.
          </div>
        ) : (
          <div className="list-stack">
            {history.map((item, idx) => (
              <div key={`${item.at}-${idx}`} className="list-row">
                <div className="row-body">
                  <div className="row-title" style={{ fontWeight: 500 }}>{item.text}</div>
                  <div className="row-subtitle">To {item.target} · {item.at}</div>
                </div>
                <button type="button" className="btn btn-sm btn-ghost" onClick={() => void onApplyLocal(item.text)}>
                  <Copy size={13} /> Copy
                </button>
              </div>
            ))}
          </div>
        )}
      </section>
    </div>
  );
}
