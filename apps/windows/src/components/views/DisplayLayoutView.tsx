import { useEffect, useState } from "react";
import { Monitor, MonitorUp, RefreshCw, Square, Tablet } from "lucide-react";
import type { MediaSession, RuntimeTrustedPeer } from "../../hooks/useUnifyAgent";
import { ScreenMirrorPanel } from "../ScreenMirrorPanel";

export interface RealDisplayInfo {
  id: string;
  device_name?: string;
  name: string;
  width: number;
  height: number;
  refresh_hz: number;
  x: number;
  y: number;
  orientation?: number;
  primary: boolean;
  is_virtual: boolean;
  is_vdd?: boolean;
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
    driver_responding?: boolean;
    driver_version?: string | null;
    extended_active?: boolean;
    virtual_monitor_available?: boolean;
    pipe_path: string;
    status: string;
    displays: RealDisplayInfo[];
  } | null>;
  startExtendedDisplay: (
    peerId: string,
    width: number,
    height: number,
    fps: number,
    bitrateKbps: number,
    orientation: number,
  ) => Promise<{ session_id: string; encoder: string; monitor: RealDisplayInfo }>;
  stopExtendedDisplay: (sessionId?: string) => Promise<void>;
  requestMirror: (peerId: string, width: number, height: number, fps: number, bitrateKbps: number) => Promise<string>;
  requestCamera: (peerId: string, width: number, height: number, fps: number, bitrateKbps: number) => Promise<string>;
  takePackets: (sessionId: string) => Promise<ArrayBuffer>;
  stopSession: (sessionId: string) => Promise<void>;
  sendInput?: (peerId: string, action: string, dx: number, dy: number) => Promise<void>;
}

const LAYOUT_KEY = "unify.display.layout.v1";

function layoutDisplays(raw: RealDisplayInfo[]): DisplayBox[] {
  if (raw.length === 0) return [];
  let saved: Record<string, { boxX: number; boxY: number }> = {};
  try {
    const rawSaved = localStorage.getItem(LAYOUT_KEY);
    if (rawSaved) saved = JSON.parse(rawSaved);
  } catch { /* ignore */ }
  const scale = 0.075;
  const minX = Math.min(...raw.map(d => d.x));
  const minY = Math.min(...raw.map(d => d.y));
  return raw.map(d => {
    const s = saved[d.device_name ?? d.id];
    return {
      ...d,
      boxX: s?.boxX ?? (28 + Math.round((d.x - minX) * scale)),
      boxY: s?.boxY ?? (56 + Math.round((d.y - minY) * scale)),
      boxW: Math.max(106, Math.min(220, Math.round(d.width * scale))),
      boxH: Math.max(66, Math.min(140, Math.round(d.height * scale))),
    };
  });
}

export function DisplayLayoutView({
  peers,
  sessions,
  getDisplayStatus,
  startExtendedDisplay,
  stopExtendedDisplay,
  requestMirror,
  requestCamera,
  takePackets,
  stopSession,
  sendInput,
}: DisplayLayoutViewProps) {
  const androidPeers = peers.filter(p => ["phone", "tablet", "android"].includes(p.device_type));
  const [driverPresent, setDriverPresent] = useState(false);
  const [driverVersion, setDriverVersion] = useState<string | null>(null);
  const [extendedActive, setExtendedActive] = useState(false);
  const [extPeer, setExtPeer] = useState(() => androidPeers.find(p => p.online)?.peer_id ?? androidPeers[0]?.peer_id ?? "");
  const [extRes, setExtRes] = useState("1920x1080");
  const [extFps, setExtFps] = useState(60);
  const [extBitrate, setExtBitrate] = useState(6000);
  const [extOrientation, setExtOrientation] = useState(0);
  const [extSessionId, setExtSessionId] = useState("");
  const [extEncoder, setExtEncoder] = useState("");
  const [extBusy, setExtBusy] = useState(false);
  const [extError, setExtError] = useState("");
  const [diagText, setDiagText] = useState("");
  const [diagPhase, setDiagPhase] = useState("");
  const [diagStats, setDiagStats] = useState("");

  const fetchDisplayDiag = async (sid?: string) => {
    const fn = (window as { __TAURI_INTERNALS__?: { invoke?: (c: string, a?: Record<string, unknown>) => Promise<unknown> } }).__TAURI_INTERNALS__?.invoke;
    if (!fn) return null;
    try {
      const d = await fn("get_display_session_diagnostics", { sessionId: sid || null }) as {
        capture?: { phase?: string; capture_backend?: string; encoder?: string; frames_encoded?: number; frames_transmitted?: number; last_error?: string | null; ffmpeg_stderr?: string };
        session?: { state?: string; viewer_ready?: boolean; error?: string | null };
      };
      if (d?.capture) {
        setDiagPhase(d.capture.phase || d.session?.state || "");
        setDiagStats(
          `${d.capture.capture_backend || "capture"}/${d.capture.encoder || "auto"} · enc=${d.capture.frames_encoded ?? 0} tx=${d.capture.frames_transmitted ?? 0}`,
        );
        if (d.capture.last_error) setExtError(d.capture.last_error);
        else if (d.session?.error) setExtError(d.session.error);
      } else if (d?.session?.error) {
        setExtError(d.session.error);
      }
      return d;
    } catch {
      return null;
    }
  };

  useEffect(() => {
    if (!extSessionId) return;
    let cancelled = false;
    const tick = async () => {
      if (cancelled || document.hidden) return;
      await fetchDisplayDiag(extSessionId);
    };
    void tick();
    const timer = window.setInterval(() => void tick(), 1500);
    return () => { cancelled = true; window.clearInterval(timer); };
  }, [extSessionId]);

  const [displays, setDisplays] = useState<DisplayBox[]>([]);
  const [selectedId, setSelectedId] = useState("1");
  const [loading, setLoading] = useState(false);
  const [dragState, setDragState] = useState<{ id: string; startX: number; startY: number; origX: number; origY: number } | null>(null);

  const refresh = async () => {
    setLoading(true);
    try {
      const res = await getDisplayStatus();
      if (res) {
        setDriverPresent(Boolean(res.driver_pipe_present || res.virtual_monitor_available));
        setDriverVersion(res.driver_version ?? null);
        setExtendedActive(Boolean(res.extended_active));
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
    const retry = window.setTimeout(() => void refresh(), 1800);
    return () => window.clearTimeout(retry);
  }, []);

  const selected = displays.find(d => d.id === selectedId) ?? displays[0];
  const selectedExtPeer = androidPeers.find(p => p.peer_id === extPeer);

  const handleExtend = async () => {
    if (!selectedExtPeer?.online || extBusy) return;
    setExtBusy(true);
    setExtError("");
    const [w, h] = extRes.split("x").map(Number);
    try {
      const out = await startExtendedDisplay(extPeer, w || 1920, h || 1080, extFps, extBitrate, extOrientation);
      setExtSessionId(out.session_id);
      setExtEncoder(out.encoder);
      setExtendedActive(true);
      await refresh();
    } catch (err) {
      setExtError(err instanceof Error ? err.message : String(err));
    } finally {
      setExtBusy(false);
    }
  };

  const handleStopExtend = async () => {
    setExtBusy(true);
    setExtError("");
    try {
      await stopExtendedDisplay(extSessionId || undefined);
      setExtSessionId("");
      setExtEncoder("");
      setExtendedActive(false);
      await refresh();
    } catch (err) {
      setExtError(err instanceof Error ? err.message : String(err));
    } finally {
      setExtBusy(false);
    }
  };

  const handlePointerDown = (e: React.PointerEvent, item: DisplayBox) => {
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    setSelectedId(item.id);
    setDragState({ id: item.id, startX: e.clientX, startY: e.clientY, origX: item.boxX, origY: item.boxY });
  };

  const handlePointerMove = (e: React.PointerEvent) => {
    if (!dragState) return;
    const dx = e.clientX - dragState.startX;
    const dy = e.clientY - dragState.startY;
    setDisplays(prev => {
      const next = prev.map(d =>
        d.id === dragState.id
          ? {
              ...d,
              boxX: Math.max(8, Math.min(620 - d.boxW, dragState.origX + dx)),
              boxY: Math.max(8, Math.min(232 - d.boxH, dragState.origY + dy)),
            }
          : d,
      );
      try {
        const map: Record<string, { boxX: number; boxY: number }> = {};
        for (const item of next) map[item.device_name ?? item.id] = { boxX: item.boxX, boxY: item.boxY };
        localStorage.setItem(LAYOUT_KEY, JSON.stringify(map));
      } catch { /* ignore */ }
      return next;
    });
  };

  const handlePointerUp = () => setDragState(null);

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      {/* Extended Display Controls (VDD 26.12.3 + hardware H.264 stream) */}
      <div className="card" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
          <div>
            <h3 className="section-heading">Extended display</h3>
            <p className="page-subtitle" style={{ fontSize: 13 }}>
              Add an independent Windows desktop monitor and stream it live to a paired tablet or phone.
            </p>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <span className={`pill ${driverPresent ? "ok" : "warn"}`}>
              {driverPresent
                ? `Virtual Display Driver ${driverVersion ? `v${driverVersion}` : "ready"}`
                : "Virtual display driver not installed"}
            </span>
            {extEncoder && <span className="pill accent">Encoder: {extEncoder}</span>}
          </div>
        </div>

        <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
          <select className="select" aria-label="Target tablet" value={extPeer} disabled={extendedActive || extBusy} onChange={e => setExtPeer(e.target.value)}>
            <option value="">Select tablet or phone…</option>
            {androidPeers.map(p => (
              <option key={p.peer_id} value={p.peer_id}>{p.name} · {p.online ? "Online" : "Offline"}</option>
            ))}
          </select>
          <select className="select" aria-label="Resolution" value={extRes} disabled={extendedActive || extBusy} onChange={e => setExtRes(e.target.value)}>
            <option value="1280x720">1280 × 720 (720p)</option>
            <option value="1920x1080">1920 × 1080 (1080p)</option>
            <option value="2560x1440">2560 × 1440 (1440p)</option>
          </select>
          <select className="select" aria-label="Refresh rate" value={extFps} disabled={extendedActive || extBusy} onChange={e => setExtFps(Number(e.target.value))}>
            <option value={30}>30 FPS</option>
            <option value={60}>60 FPS</option>
          </select>
          <select className="select" aria-label="Orientation" value={extOrientation} disabled={extendedActive || extBusy} onChange={e => setExtOrientation(Number(e.target.value))}>
            <option value={0}>Landscape</option>
            <option value={90}>Portrait</option>
          </select>
          <select className="select" aria-label="Stream bitrate" value={extBitrate} disabled={extendedActive || extBusy} onChange={e => setExtBitrate(Number(e.target.value))}>
            <option value={2500}>2.5 Mbps</option>
            <option value={6000}>6 Mbps</option>
            <option value={12000}>12 Mbps</option>
          </select>
          {!extendedActive ? (
            <button
              type="button"
              className="btn btn-primary"
              disabled={!driverPresent || !selectedExtPeer?.online || extBusy}
              onClick={() => void handleExtend()}
            >
              <MonitorUp size={14} /> Extend Display
            </button>
          ) : (
            <button
              type="button"
              className="btn btn-danger"
              disabled={extBusy}
              onClick={() => void handleStopExtend()}
            >
              <Square size={13} /> Stop &amp; Restore
            </button>
          )}
        </div>
        {diagPhase && (
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8, fontSize: 12.5, color: "var(--text-secondary)", flexWrap: "wrap" }}>
            <span>Phase: <strong>{diagPhase}</strong> {diagStats ? `· ${diagStats}` : ""}</span>
            <button
              type="button"
              className="btn btn-sm btn-ghost"
              onClick={() => {
                void fetchDisplayDiag(extSessionId).then(d => {
                  const payload = JSON.stringify(d ?? {}, null, 2);
                  void navigator.clipboard?.writeText(payload).catch(() => {});
                  setDiagText("Session diagnostics copied to clipboard.");
                });
              }}
            >
              Copy session diagnostics
            </button>
          </div>
        )}
        {diagText && <div style={{ fontSize: 12, color: "var(--ok, #69D6A3)" }}>{diagText}</div>}
        {extError && <div className="alert danger" role="alert">{extError}</div>}
      </div>

      {/* Real Windows Monitor Arrangement */}
      <div className="card" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
          <div>
            <h3 className="section-heading">Display arrangement</h3>
            <p className="page-subtitle" style={{ fontSize: 13 }}>
              Detected Windows monitors ({displays.length}). Drag to save your visual layout.
            </p>
          </div>
          <button type="button" className="btn btn-sm" disabled={loading} onClick={() => void refresh()}>
            <RefreshCw size={13} /> Refresh
          </button>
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
        sendInput={sendInput}
      />

      {/* Continuity Camera (Android -> Windows live H.264 feed) */}
      <ScreenMirrorPanel
        peers={peers}
        sessions={sessions}
        request={requestCamera}
        packets={takePackets}
        stop={stopSession}
        mode="camera"
      />
    </div>
  );
}
