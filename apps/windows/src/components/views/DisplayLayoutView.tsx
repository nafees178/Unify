import { useState } from "react";
import { Monitor, MonitorUp, Tablet } from "lucide-react";
import type { MediaSession, RuntimeTrustedPeer } from "../../hooks/useUnifyAgent";
import { ScreenMirrorPanel } from "../ScreenMirrorPanel";

interface DisplayItem {
  id: string;
  label: string;
  kind: "primary" | "virtual";
  x: number;
  y: number;
  w: number;
  h: number;
  resolution: string;
}

interface DisplayLayoutViewProps {
  peers: RuntimeTrustedPeer[];
  sessions: MediaSession[];
  requestMirror: (peerId: string, width: number, height: number, fps: number, bitrateKbps: number) => Promise<string>;
  takePackets: (sessionId: string) => Promise<ArrayBuffer>;
  stopSession: (sessionId: string) => Promise<void>;
}

export function DisplayLayoutView({
  peers,
  sessions,
  requestMirror,
  takePackets,
  stopSession,
}: DisplayLayoutViewProps) {
  const [displays, setDisplays] = useState<DisplayItem[]>([
    { id: "1", label: "Desktop", kind: "primary", x: 180, y: 74, w: 150, h: 92, resolution: "1920 × 1080" },
    { id: "2", label: "Tablet", kind: "virtual", x: 342, y: 84, w: 112, h: 82, resolution: "1920 × 1200" },
  ]);
  const [selectedId, setSelectedId] = useState("1");
  const [dragState, setDragState] = useState<{ id: string; startX: number; startY: number; origX: number; origY: number } | null>(null);

  const selected = displays.find(d => d.id === selectedId) ?? displays[0];

  const handlePointerDown = (e: React.PointerEvent, item: DisplayItem) => {
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    setSelectedId(item.id);
    setDragState({ id: item.id, startX: e.clientX, startY: e.clientY, origX: item.x, origY: item.y });
  };

  const handlePointerMove = (e: React.PointerEvent) => {
    if (!dragState) return;
    const dx = e.clientX - dragState.startX;
    const dy = e.clientY - dragState.startY;
    setDisplays(prev =>
      prev.map(d =>
        d.id === dragState.id
          ? {
              ...d,
              x: Math.max(8, Math.min(540 - d.w, dragState.origX + dx)),
              y: Math.max(8, Math.min(232 - d.h, dragState.origY + dy)),
            }
          : d,
      ),
    );
  };

  const handlePointerUp = () => setDragState(null);

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      {/* Interactive Monitor Arrangement */}
      <div className="card" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
          <div>
            <h3 className="section-heading">Display arrangement</h3>
            <p className="page-subtitle" style={{ fontSize: 13 }}>
              Drag monitors to match your physical desk layout.
            </p>
          </div>
          <span className="pill warn">Extended display driver pending</span>
        </div>

        <div
          className="display-canvas"
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerUp}
        >
          {displays.map(item => (
            <div
              key={item.id}
              role="button"
              tabIndex={0}
              className={`monitor-box ${item.id === selectedId ? "selected" : ""}`}
              style={{ left: item.x, top: item.y, width: item.w, height: item.h }}
              onPointerDown={e => handlePointerDown(e, item)}
              onClick={() => setSelectedId(item.id)}
              onKeyDown={e => { if (e.key === "Enter" || e.key === " ") setSelectedId(item.id); }}
            >
              {item.kind === "primary" ? <Monitor size={18} /> : <Tablet size={18} />}
              <span style={{ fontSize: 18, marginTop: 2 }}>{item.id}</span>
              <span style={{ fontSize: 10.5, fontWeight: 400, color: "var(--text-secondary)" }}>{item.label}</span>
            </div>
          ))}
        </div>

        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 12, fontSize: 13 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <MonitorUp size={15} style={{ color: "var(--accent)" }} />
            <strong>Display {selected.id}: {selected.label}</strong>
            <span style={{ color: "var(--text-secondary)" }}>· {selected.resolution}</span>
          </div>
          <span style={{ color: "var(--text-muted)", fontSize: 12.5 }}>
            Installing a signed virtual display driver enables true extended monitors in Windows.
          </span>
        </div>
      </div>

      {/* Live Screen Mirroring */}
      <ScreenMirrorPanel
        peers={peers}
        sessions={sessions}
        request={requestMirror}
        packets={takePackets}
        stop={stopSession}
      />
    </div>
  );
}
