import { useEffect, useState } from "react";
import { Keyboard, MousePointer, PenTool, ShieldCheck, Square } from "lucide-react";
import type { RuntimeTrustedPeer } from "../../hooks/useUnifyAgent";
import { PermissionErrorNotice } from "../ui/Primitives";

interface InputLeaseStatus {
  active: boolean;
  expires_at_ms: number;
  left_held: boolean;
  right_held: boolean;
  pen_down: boolean;
}

interface ControlViewProps {
  peers: RuntimeTrustedPeer[];
  getLeaseStatus: () => Promise<InputLeaseStatus | null>;
  grantLease: (seconds: number) => Promise<InputLeaseStatus | null>;
  revokeLease: () => Promise<InputLeaseStatus | null>;
  setPressureCurve: (curve: "soft" | "balanced" | "firm") => Promise<string>;
  sendInput: (peerId: string, action: string, dx: number, dy: number) => Promise<void>;
  onOpenDevicePermissions?: (peerId: string) => void;
}

const PRESSURE_CURVE_KEY = "unify.stylus.pressure_curve.v1";

export function ControlView({ peers, getLeaseStatus, grantLease, revokeLease, setPressureCurve, sendInput, onOpenDevicePermissions }: ControlViewProps) {
  const [target, setTarget] = useState(() => peers.find(p => p.online)?.peer_id ?? peers[0]?.peer_id ?? "");
  const [tab, setTab] = useState<"touchpad" | "stylus">("touchpad");
  const [lease, setLease] = useState<InputLeaseStatus | null>(null);
  const [duration, setDuration] = useState(300);
  const [curve, setCurve] = useState<"soft" | "balanced" | "firm">(() => {
    try {
      const saved = localStorage.getItem(PRESSURE_CURVE_KEY);
      if (saved === "soft" || saved === "firm") return saved;
    } catch { /* ignore */ }
    return "balanced";
  });
  const [status, setStatus] = useState("");
  const [error, setError] = useState("");
  const [typedText, setTypedText] = useState("");

  useEffect(() => {
    void setPressureCurve(curve).catch(() => {});
  }, [curve]);

  useEffect(() => {
    let cancelled = false;
    let inFlight = false;
    const tick = async () => {
      if (cancelled || inFlight || document.hidden) return;
      inFlight = true;
      try {
        const res = await getLeaseStatus();
        if (!cancelled) setLease(res);
      } catch { /* ignore */ }
      finally { inFlight = false; }
    };
    void tick();
    const t = window.setInterval(() => void tick(), 2500);
    return () => { cancelled = true; window.clearInterval(t); };
  }, []);

  const selected = peers.find(p => p.peer_id === target);
  const remainingSec = lease?.active ? Math.max(0, Math.round((lease.expires_at_ms - Date.now()) / 1000)) : 0;

  const dispatch = async (action: string, dx = 0, dy = 0) => {
    if (!selected?.online) return;
    setError("");
    try {
      await sendInput(target, action, dx, dy);
      setStatus(`Sent ${action}`);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      {/* Incoming Input Lease Authorization */}
      <div className="card" style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
        <div>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <ShieldCheck size={16} style={{ color: lease?.active ? "var(--connected)" : "var(--text-muted)" }} />
            <strong>Incoming remote input &amp; stylus lease</strong>
            <span className={`pill ${lease?.active ? "ok" : ""}`}>
              {lease?.active ? `Active (${remainingSec}s left)` : "Locked"}
            </span>
          </div>
          <div className="page-subtitle" style={{ fontSize: 12.5, marginTop: 3 }}>
            Allow paired devices to control this PC&apos;s pointer, keyboard, or Windows Ink stylus. Stops automatically on disconnect or revoke.
          </div>
        </div>
        <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          {!lease?.active ? (
            <>
              <select className="select" aria-label="Lease duration" value={duration} onChange={e => setDuration(Number(e.target.value))}>
                <option value={60}>1 min</option>
                <option value={300}>5 min</option>
                <option value={900}>15 min</option>
                <option value={3600}>1 hour</option>
              </select>
              <button type="button" className="btn btn-primary" onClick={async () => setLease(await grantLease(duration))}>
                Allow Control
              </button>
            </>
          ) : (
            <button type="button" className="btn btn-danger" onClick={async () => setLease(await revokeLease())}>
              <Square size={13} /> Stop &amp; Release All
            </button>
          )}
        </div>
      </div>

      {/* Mode selector + outgoing target */}
      <div className="card card-compact" style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
        <div className="segmented" role="tablist">
          <button type="button" role="tab" aria-selected={tab === "touchpad"} className={tab === "touchpad" ? "active" : ""} onClick={() => setTab("touchpad")}>
            <MousePointer size={13} style={{ verticalAlign: "-2px", marginRight: 5 }} />Touchpad &amp; Keys
          </button>
          <button type="button" role="tab" aria-selected={tab === "stylus"} className={tab === "stylus" ? "active" : ""} onClick={() => setTab("stylus")}>
            <PenTool size={13} style={{ verticalAlign: "-2px", marginRight: 5 }} />Stylus Bridge
          </button>
        </div>
        <select className="select" aria-label="Control target device" value={target} onChange={e => setTarget(e.target.value)}>
          <option value="">Select target peer…</option>
          {peers.map(p => (
            <option key={p.peer_id} value={p.peer_id}>{p.name} · {p.online ? "Online" : "Offline"}</option>
          ))}
        </select>
      </div>

      {error && (
        <PermissionErrorNotice
          message={error}
          peerName={selected?.name}
          featureHint="Remote control & stylus"
          onOpenPermissions={target && onOpenDevicePermissions ? () => onOpenDevicePermissions(target) : undefined}
        />
      )}
      {status && !error && <div className="alert ok">{status}</div>}

      {tab === "touchpad" ? (
        <div className="card" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(120px, 1fr))", gap: 8 }}>
            <button type="button" className="btn" disabled={!selected?.online} onClick={() => void dispatch("left_click")}>Left click</button>
            <button type="button" className="btn" disabled={!selected?.online} onClick={() => void dispatch("right_click")}>Right click</button>
            <button type="button" className="btn" disabled={!selected?.online} onClick={() => void dispatch("prev_slide")}>Prev slide</button>
            <button type="button" className="btn" disabled={!selected?.online} onClick={() => void dispatch("next_slide")}>Next slide</button>
          </div>
          <div style={{ display: "flex", gap: 8 }}>
            <input
              className="input"
              style={{ flex: 1 }}
              placeholder="Send Unicode text to target PC…"
              value={typedText}
              onChange={e => setTypedText(e.target.value)}
            />
            <button
              type="button"
              className="btn btn-primary"
              disabled={!selected?.online || !typedText}
              onClick={() => { void dispatch(`text:${typedText}`); setTypedText(""); }}
            >
              <Keyboard size={14} /> Send text
            </button>
          </div>
        </div>
      ) : (
        <div className="card" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <div style={{ fontSize: 14, fontWeight: 600 }}>Windows Ink Stylus Bridge</div>
          <div style={{ fontSize: 13, color: "var(--text-secondary)" }}>
            Enable the incoming input lease above, then open Unify Stylus on your Android tablet. Pressure, tilt, hover, and eraser events inject directly via Windows Synthetic Pointer Input (`PT_PEN`) onto your extended display or primary screen.
          </div>
          <div className="settings-row">
            <span className="settings-row-title">Pen backend</span>
            <span className="pill ok">CreateSyntheticPointerDevice (PT_PEN)</span>
          </div>
          <div className="settings-row">
            <span className="settings-row-title">Pressure curve</span>
            <select
              className="select"
              aria-label="Stylus pressure curve"
              value={curve}
              onChange={e => {
                const next = e.target.value as "soft" | "balanced" | "firm";
                setCurve(next);
                try { localStorage.setItem(PRESSURE_CURVE_KEY, next); } catch { /* ignore */ }
                setStatus(`Stylus pressure curve set to ${next}.`);
              }}
            >
              <option value="soft">Soft</option>
              <option value="balanced">Balanced</option>
              <option value="firm">Firm</option>
            </select>
          </div>
        </div>
      )}
    </div>
  );
}
