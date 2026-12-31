import { useEffect, useState } from "react";
import { Monitor, MonitorUp, RefreshCw, Tablet } from "lucide-react";
import type { MediaSession, RuntimeTrustedPeer } from "../../hooks/useUnifyAgent";
import { ScreenMirrorPanel } from "../ScreenMirrorPanel";

export interface RealDisplayInfo {
  id: string;
  name: string;
  width: number;
  height: number;
  refresh_hz: number;
  x: number;
  y: number;
  primary: boolean;
  is_virtual: boolean;
}

interface DisplayBox extends RealDisplayInfo {
  boxX: number;
  boxY: number;
  boxW: number;
  boxH: number;
}

interface DisplayLayoutViewProps {
  peers: RuntimeTrustedPeer[];
  sessions: MediaSession[];
  getDisplayStatus: () => Promise<{
    driver_pipe_present: boolean;
    pipe_path: string;
    status: string;
    displays: RealDisplayInfo[];
  } | null>;
  requestMirror: (peerId: string, width: number, height: number, fps: number, bitrateKbps: number) => Promise<string>;
  takePackets: (sessionId: string) => Promise<ArrayBuffer>;
  stopSession: (sessionId: string) => Promise<void>;
}

function layoutDisplays(raw: RealDisplayInfo[]): DisplayBox[] {
  if (raw.length === 0) return [];
  const scale = 0.075;
  const minX = Math.min(...raw.map(d => d.x));
  const minY = Math.min(...raw.map(d => d.y));
  return raw.map(d => ({
    ...d,
    boxX: 28 + Math.round((d.x - minX) * scale),
    boxY: 56 + Math.round((d.y - minY) * scale),
    boxW: Math.max(106, Math.min(220, Math.round(d.width * scale))),
    boxH: Math.max(66, Math.min(140, Math.round(d.height * scale))),
  }));
}

export function DisplayLayoutView({
  peers,
  sessions,
  getDisplayStatus,
  requestMirror,
  takePackets,
  stopSession,
}: DisplayLayoutViewProps) {
  const [driverPresent, setDriverPresent] = useState(false);
  const [displays, setDisplays] = useState<DisplayBox[]>([]);
  const [selectedId, setSelectedId] = useState("1");
  const [loading, setLoading] = useState(false);
  const [dragState, setDragState] = useState<{ id: string; startX: number; startY: number; origX: number; origY: number } | null>(null);

  const refresh = async () => {
    setLoading(true);
    try {
      const res = await getDisplayStatus();
      if (res) {
        setDriverPresent(res.driver_pipe_present);
        const mapped = layoutDisplays(res.displays);
        setDisplays(mapped);
        if (mapped.length > 0 && !mapped.some(d => d.id === selectedId)) {
          setSelectedId(mapped[0].id);
        }
      }
    } catch {
      // ignore transient error
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void refresh();
  }, []);

  const selected = displays.find(d => d.id === selectedId) ?? displays[0];

  const handlePointerDown = (e: React.PointerEvent, item: DisplayBox) => {
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    setSelectedId(item.id);
    setDragState({ id: item.id, startX: e.clientX, startY: e.clientY, origX: item.boxX, origY: item.boxY });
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
              boxX: Math.max(8, Math.min(620 - d.boxW, dragState.origX + dx)),
              boxY: Math.max(8, Math.min(232 - d.boxH, dragState.origY + dy)),
            }
          : d,
      ),
    );
  };

  const handlePointerUp = () => setDragState(null);

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      {/* Real Windows Monitor Arrangement */}
      <div className="card" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
          <div>
            <h3 className="section-heading">Display arrangement</h3>
            <p className="page-subtitle" style={{ fontSize: 13 }}>
              Detected Windows monitors ({displays.length}). Drag to preview placement.
            </p>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <span className={`pill ${driverPresent ? "ok" : "warn"}`}>
              {driverPresent ? "Virtual display driver detected" : "Virtual display driver not installed"}
            </span>
            <button type="button" className="btn btn-sm" disabled={loading} onClick={() => void refresh()}>
              <RefreshCw size={13} /> Refresh
            </button>
          </div>
        </div>

        <div
          className="display-canvas"
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerUp}
        >
          {displays.length === 0 ? (
            <div style={{ width: "100%", height: "100%", display: "grid", placeItems: "center", color: "var(--text-muted)", fontSize: 13 }}>
              {loading ? "Enumerating Windows displays…" : "Open inside Unify Desktop to inspect connected monitors."}
            </div>
          ) : (
            displays.map(item => (
              <div
                key={item.id}
                role="button"
                tabIndex={0}
                className={`monitor-box ${item.id === selectedId ? "selected" : ""}`}
                style={{ left: item.boxX, top: item.boxY, width: item.boxW, height: item.boxH }}
                onPointerDown={e => handlePointerDown(e, item)}
                onClick={() => setSelectedId(item.id)}
                onKeyDown={e => { if (e.key === "Enter" || e.key === " ") setSelectedId(item.id); }}
              >
                {item.is_virtual ? <Tablet size={16} /> : <Monitor size={16} />}
                <span style={{ fontSize: 16, marginTop: 2 }}>{item.id}</span>
                <span style={{ fontSize: 10, fontWeight: 400, color: "var(--text-secondary)" }}>
                  {item.width}×{item.height}
                </span>
              </div>
            ))
          )}
        </div>

        {selected ? (
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 12, fontSize: 13 }}>
            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
              <MonitorUp size={15} style={{ color: "var(--accent)" }} />
              <strong>Display {selected.id}: {selected.name}</strong>
              <span style={{ color: "var(--text-secondary)" }}>
                · {selected.width} × {selected.height} · {selected.refresh_hz} Hz
                {selected.primary ? " · Primary" : ""}
                {selected.is_virtual ? " · Virtual" : ""}
              </span>
            </div>
            {!driverPresent && (
              <span style={{ color: "var(--text-muted)", fontSize: 12.5 }}>
                Check Settings → System Components to see Virtual Display Driver status.
              </span>
            )}
          </div>
        ) : null}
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
