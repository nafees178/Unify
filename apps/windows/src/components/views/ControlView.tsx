import { useState } from "react";
import { Keyboard, MousePointer, PenTool } from "lucide-react";
import type { RuntimeTrustedPeer } from "../../hooks/useUnifyAgent";

export function ControlView({ peers }: { peers: RuntimeTrustedPeer[] }) {
  const [target, setTarget] = useState(() => peers.find(p => p.online)?.peer_id ?? peers[0]?.peer_id ?? "");
  const [tab, setTab] = useState<"touchpad" | "stylus">("touchpad");
  const [lastGesture, setLastGesture] = useState("Move across the pad to preview input tracking.");

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <div className="card card-compact" style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
        <div className="segmented" role="tablist">
          <button type="button" role="tab" aria-selected={tab === "touchpad"} className={tab === "touchpad" ? "active" : ""} onClick={() => setTab("touchpad")}>
            <MousePointer size={13} style={{ verticalAlign: "-2px", marginRight: 5 }} />Touchpad
          </button>
          <button type="button" role="tab" aria-selected={tab === "stylus"} className={tab === "stylus" ? "active" : ""} onClick={() => setTab("stylus")}>
            <PenTool size={13} style={{ verticalAlign: "-2px", marginRight: 5 }} />Stylus Bridge
          </button>
        </div>
        <select className="select" aria-label="Control target device" value={target} onChange={e => setTarget(e.target.value)}>
          <option value="">Select device…</option>
          {peers.map(p => (
            <option key={p.peer_id} value={p.peer_id}>{p.name} · {p.online ? "Online" : "Offline"}</option>
          ))}
        </select>
      </div>

      <div className="alert warn">
        Authenticated peer-to-peer input lease transport is in progress. No remote input is being sent right now.
      </div>

      {tab === "touchpad" ? (
        <div className="card" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <div
            onPointerMove={e => {
              if (e.buttons > 0) setLastGesture(`Dragging (${Math.round(e.nativeEvent.offsetX)}, ${Math.round(e.nativeEvent.offsetY)})`);
            }}
            onClick={() => setLastGesture("Left click")}
            onContextMenu={e => { e.preventDefault(); setLastGesture("Right click"); }}
            style={{
              height: 260,
              borderRadius: "var(--radius-md)",
              background: "var(--sidebar)",
              border: "1px solid var(--border)",
              display: "grid",
              placeItems: "center",
              color: "var(--text-muted)",
              cursor: "crosshair",
              userSelect: "none",
            }}
          >
            <div style={{ textAlign: "center" }}>
              <MousePointer size={28} strokeWidth={1.5} style={{ marginBottom: 8 }} />
              <div style={{ fontSize: 13.5 }}>{lastGesture}</div>
            </div>
          </div>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr auto", gap: 8 }}>
            <button type="button" className="btn" onClick={() => setLastGesture("Left click")}>Left click</button>
            <button type="button" className="btn" onClick={() => setLastGesture("Right click")}>Right click</button>
            <button type="button" className="btn"><Keyboard size={15} /> Keyboard</button>
          </div>
        </div>
      ) : (
        <div className="card" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <div style={{ fontSize: 14, fontWeight: 600 }}>Tablet stylus bridge</div>
          <div style={{ fontSize: 13, color: "var(--text-secondary)" }}>
            Use your Android tablet with pressure and tilt sensitivity once the Windows Ink bridge is enabled.
          </div>
          <div className="settings-row">
            <span className="settings-row-title">Pressure curve</span>
            <select className="select" defaultValue="balanced">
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
