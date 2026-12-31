import { useState } from "react";
import { Clipboard, Copy, Send, ShieldAlert } from "lucide-react";
import type { RuntimeSnapshot } from "../../hooks/useUnifyAgent";
import { ToggleSwitch } from "../ui/Primitives";

interface ClipboardViewProps {
  runtime: RuntimeSnapshot | null;
  onSetPaused: (paused: boolean) => Promise<void>;
  onReadLocal: () => Promise<string | null>;
  onApplyLocal: (text: string) => Promise<boolean | null>;
  onSendToPeer: (peerId: string, text: string) => Promise<string | null>;
}

export function ClipboardView({
  runtime,
  onSetPaused,
  onReadLocal,
  onApplyLocal,
  onSendToPeer,
}: ClipboardViewProps) {
  const peers = runtime?.trusted_peers ?? [];
  const paused = runtime?.clipboard_paused ?? false;
  const [target, setTarget] = useState(() => peers.find(p => p.online)?.peer_id ?? "");
  const [draft, setDraft] = useState("");
  const [history, setHistory] = useState<Array<{ text: string; target: string; at: string }>>([]);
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
        setHistory(h => [{ text: trimmed, target: selectedPeer.name, at: new Date().toLocaleTimeString() }, ...h].slice(0, 25));
      } else {
        const ok = await onApplyLocal(trimmed);
        if (ok === false) throw new Error("Windows clipboard write failed.");
        setStatus("Copied to this PC's clipboard.");
        setHistory(h => [{ text: trimmed, target: "This PC", at: new Date().toLocaleTimeString() }, ...h].slice(0, 25));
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
            <div className="row-title">{paused ? "Clipboard sync paused" : "Clipboard ready"}</div>
            <div className="row-subtitle">
              {paused ? "Incoming and outgoing clipboard requests are blocked." : "Send text securely to any connected device."}
            </div>
          </div>
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <span style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>Private pause</span>
          <ToggleSwitch checked={paused} label="Private pause clipboard" onChange={next => void onSetPaused(next)} />
        </div>
      </div>

      <div className="card" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap", justifyContent: "space-between" }}>
          <select className="select" aria-label="Clipboard target device" value={target} onChange={e => setTarget(e.target.value)}>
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
        {error && <div className="alert danger">{error}</div>}
        {status && <div className="alert ok">{status}</div>}
      </div>

      <section>
        <div className="section-row">
          <h2 className="section-heading">Session history</h2>
        </div>
        {history.length === 0 ? (
          <div className="list-row" style={{ color: "var(--text-secondary)", fontSize: 13 }}>
            Recent clipboard items sent during this session will appear here.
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
