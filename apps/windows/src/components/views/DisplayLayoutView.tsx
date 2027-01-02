import { useCallback, useEffect, useRef, useState } from "react";
import {
  Activity,
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  Info,
  Keyboard,
  Monitor,
  MonitorUp,
  MousePointer2,
  RefreshCw,
  RotateCcw,
  ShieldAlert,
  Square,
  Tablet,
  Unlock,
} from "lucide-react";
import type { MediaSession, RuntimeTrustedPeer } from "../../hooks/useUnifyAgent";
import { ScreenMirrorPanel } from "../ScreenMirrorPanel";
import { DeviceIcon } from "../ui/DeviceIcon";
import { FriendlyErrorCard, ToggleSwitch } from "../ui/Primitives";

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

type EdgeSide = "left" | "right" | "top" | "bottom";

interface EdgeRule {
  peer_id: string;
  peer_name: string;
  edge: EdgeSide;
  enabled: boolean;
}

interface EdgeVirtualRect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

interface EdgeControlStatus {
  enabled: boolean;
  state: string;
  active_peer_id: string | null;
  active_peer_name: string | null;
  active_edge: string | null;
  edge_locked: boolean;
  rules_count: number;
  hook_running: boolean;
  last_error: string | null;
  last_cursor_x?: number | null;
  last_cursor_y?: number | null;
  last_cursor?: [number, number] | { x: number; y: number } | null;
  virtual_rect?: EdgeVirtualRect | [number, number, number, number] | { x: number; y: number; width: number; height: number } | string | null;
  events_seen?: number | null;
  last_edge_triggered?: string | null;
  last_edge?: string | null;
}

type ViewTab = "extend" | "edge" | "both";

type TauriInvokeFn = <T = unknown>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
function getTauriInvoke(): TauriInvokeFn | null {
  const win = window as unknown as { __TAURI_INTERNALS__?: { invoke?: TauriInvokeFn } };
  return typeof win.__TAURI_INTERNALS__?.invoke === "function"
    ? win.__TAURI_INTERNALS__.invoke.bind(win.__TAURI_INTERNALS__)
    : null;
}

interface DisplayLayoutViewProps {
  peers: RuntimeTrustedPeer[];
  sessions: MediaSession[];
  focusSection?: "extend" | "mirror" | "camera";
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

type DisplayPresetId = "smooth" | "crisp" | "sharp" | "custom";

const DISPLAY_PRESETS: Array<{ id: Exclude<DisplayPresetId, "custom">; label: string; res: string; fps: number; bitrate: number }> = [
  { id: "smooth", label: "Smooth 720p·60", res: "1280x720", fps: 60, bitrate: 3500 },
  { id: "crisp", label: "Crisp 1080p·60", res: "1920x1080", fps: 60, bitrate: 6000 },
  { id: "sharp", label: "Tablet 7:5·60", res: "1920x1356", fps: 60, bitrate: 7500 },
];

const EDGE_SIDES: EdgeSide[] = ["left", "right", "top", "bottom"];

function layoutDisplays(raw: RealDisplayInfo[], canvasW = 640, canvasH = 260): DisplayBox[] {
  if (raw.length === 0) return [];
  // Always compute monitor boxes strictly from real Windows (x, y, width, height) coordinates
  // so stale localStorage positions can never make Display 1 and Display 2 overlap after snapping.
  const minX = Math.min(...raw.map(d => d.x));
  const minY = Math.min(...raw.map(d => d.y));
  const maxX = Math.max(...raw.map(d => d.x + Math.max(640, d.width)));
  const maxY = Math.max(...raw.map(d => d.y + Math.max(480, d.height)));
  const spanW = Math.max(1, maxX - minX);
  const spanH = Math.max(1, maxY - minY);
  const padX = 28;
  const padY = 24;
  const availW = Math.max(180, canvasW - padX * 2);
  const availH = Math.max(120, canvasH - padY * 2);
  const scale = Math.min(0.085, availW / spanW, availH / spanH);
  const drawW = spanW * scale;
  const drawH = spanH * scale;
  const offsetX = Math.round((canvasW - drawW) / 2);
  const offsetY = Math.round((canvasH - drawH) / 2);
  return raw.map(d => {
    const bw = Math.max(88, Math.round(Math.max(640, d.width) * scale));
    const bh = Math.max(58, Math.round(Math.max(480, d.height) * scale));
    return {
      ...d,
      boxX: offsetX + Math.round((d.x - minX) * scale),
      boxY: offsetY + Math.round((d.y - minY) * scale),
      boxW: bw,
      boxH: bh,
    };
  });
}

function humanizePhase(phase: string): string {
  switch (phase.toLowerCase()) {
    case "pending":
    case "waiting":
    case "awaiting_approval":
      return "Waiting for approval";
    case "starting":
    case "initializing":
      return "Starting";
    case "active":
    case "streaming":
    case "running":
      return "Live";
    case "stopping":
      return "Stopping";
    case "stopped":
      return "Stopped";
    case "failed":
    case "error":
      return "Error";
    default:
      return phase ? phase.replace(/_/g, " ").replace(/^\w/, c => c.toUpperCase()) : "";
  }
}

function detectSnapEdge(dx: number, dy: number): EdgeSide {
  if (Math.abs(dx) >= Math.abs(dy)) {
    return dx < 0 ? "left" : "right";
  }
  return dy < 0 ? "top" : "bottom";
}

function sideDisplayLabel(side: EdgeSide): string {
  switch (side) {
    case "left":
      return "Left";
    case "right":
      return "Right";
    case "top":
      return "Above";
    case "bottom":
      return "Below";
  }
}

function isVirtualDisplay(display: RealDisplayInfo): boolean {
  return Boolean(display.is_virtual || display.is_vdd);
}

function formatEdgeName(edge: string | null | undefined): string {
  if (!edge) return "None yet";
  switch (edge.toLowerCase()) {
    case "left":
      return "Left";
    case "right":
      return "Right";
    case "top":
      return "Top";
    case "bottom":
      return "Bottom";
    default:
      return edge.replace(/_/g, " ").replace(/^\w/, c => c.toUpperCase());
  }
}

function formatCursorCoords(status: EdgeControlStatus | null): string {
  if (!status) return "—";
  if (typeof status.last_cursor_x === "number" && typeof status.last_cursor_y === "number") {
    return `(${status.last_cursor_x}, ${status.last_cursor_y})`;
  }
  if (Array.isArray(status.last_cursor) && status.last_cursor.length >= 2) {
    return `(${status.last_cursor[0]}, ${status.last_cursor[1]})`;
  }
  if (
    status.last_cursor &&
    typeof status.last_cursor === "object" &&
    "x" in status.last_cursor &&
    "y" in status.last_cursor
  ) {
    return `(${status.last_cursor.x}, ${status.last_cursor.y})`;
  }
  return "Waiting for movement";
}

function formatVirtualRect(rect: EdgeControlStatus["virtual_rect"]): string | null {
  if (!rect) return null;
  if (typeof rect === "string") return rect;
  if (Array.isArray(rect) && rect.length >= 4) {
    return `(${rect[0]}, ${rect[1]}) → (${rect[2]}, ${rect[3]})`;
  }
  if ("left" in rect && "top" in rect && "right" in rect && "bottom" in rect) {
    return `(${rect.left}, ${rect.top}) → (${rect.right}, ${rect.bottom})`;
  }
  if ("x" in rect && "y" in rect && "width" in rect && "height" in rect) {
    return `(${rect.x}, ${rect.y}) → (${rect.x + rect.width}, ${rect.y + rect.height})`;
  }
  return null;
}

function plainEnglishEdgeError(raw: string): string {
  const lower = raw.toLowerCase();
  if (lower.includes("accessibility")) {
    return "Unify Accessibility must be turned ON on your phone or tablet for cursor control to work.";
  }
  if (lower.includes("hook") && lower.includes("fail")) {
    return "Windows blocked or failed to start the edge-crossing input hook. Try toggling Edge-Crossing off and back on.";
  }
  if (lower.includes("offline") || lower.includes("unreachable") || lower.includes("not connected")) {
    return "Your paired phone or tablet appears offline. Make sure Unify is open on both devices on the same Wi-Fi.";
  }
  if (lower.includes("timeout") || lower.includes("timed out")) {
    return "The phone or tablet stopped responding to cursor updates. Wake its screen and check Wi-Fi.";
  }
  return raw;
}

function KeyCap({ children }: { children: string }) {
  return (
    <kbd
      style={{
        display: "inline-flex",
        alignItems: "center",
        padding: "2px 6px",
        borderRadius: 5,
        border: "1px solid var(--border-strong, #383842)",
        background: "var(--surface-elevated, #202024)",
        boxShadow: "0 1px 0 rgba(0,0,0,0.45)",
        fontFamily: "ui-monospace, Consolas, monospace",
        fontSize: 11,
        fontWeight: 600,
        color: "var(--text)",
        lineHeight: 1.3,
      }}
    >
      {children}
    </kbd>
  );
}

export function DisplayLayoutView({
  peers,
  sessions,
  focusSection,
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
  const [viewTab, setViewTab] = useState<ViewTab>("both");

  // Extended Display state
  const [driverPresent, setDriverPresent] = useState(false);
  const [driverResponding, setDriverResponding] = useState<boolean | undefined>(undefined);
  const [driverVersion, setDriverVersion] = useState<string | null>(null);
  const [driverExtendedFlag, setDriverExtendedFlag] = useState(false);
  const [extPeer, setExtPeer] = useState(() => androidPeers.find(p => p.online)?.peer_id ?? androidPeers[0]?.peer_id ?? "");
  const [preset, setPreset] = useState<DisplayPresetId>("crisp");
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
  const [diagBackend, setDiagBackend] = useState("");
  const [diagEncoded, setDiagEncoded] = useState(0);
  const [diagTx, setDiagTx] = useState(0);
  const [diagMonitorRes, setDiagMonitorRes] = useState("");
  const [showAdvancedExt, setShowAdvancedExt] = useState(false);

  // Seamless Edge-Crossing state
  const [edgeRules, setEdgeRules] = useState<EdgeRule[]>([]);
  const [edgeStatus, setEdgeStatus] = useState<EdgeControlStatus | null>(null);
  const [edgeBusy, setEdgeBusy] = useState(false);
  const [edgeError, setEdgeError] = useState("");
  const [edgeNotice, setEdgeNotice] = useState("");
  const [draggingPeerId, setDraggingPeerId] = useState<string | null>(null);
  const [hoverEdge, setHoverEdge] = useState<EdgeSide | null>(null);
  const [dragOffset, setDragOffset] = useState<{ x: number; y: number } | null>(null);

  const extendRef = useRef<HTMLDivElement>(null);
  const mirrorRef = useRef<HTMLDivElement>(null);
  const cameraRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLDivElement>(null);
  const spatialRef = useRef<HTMLDivElement>(null);
  const displaysRef = useRef<DisplayBox[]>([]);

  // Scroll to requested section when routed from Overview.
  useEffect(() => {
    if (!focusSection) return;
    if (focusSection === "extend") {
      extendRef.current?.scrollIntoView({ behavior: "smooth", block: "start" });
    } else if (focusSection === "mirror") {
      mirrorRef.current?.scrollIntoView({ behavior: "smooth", block: "start" });
    } else if (focusSection === "camera") {
      cameraRef.current?.scrollIntoView({ behavior: "smooth", block: "start" });
    }
  }, [focusSection]);

  // Load edge-crossing layout + initial status
  const refreshEdgeState = useCallback(async () => {
    const invoke = getTauriInvoke();
    if (!invoke) return;
    try {
      const [rules, status] = await Promise.all([
        invoke<EdgeRule[]>("get_edge_layout").catch(() => null),
        invoke<EdgeControlStatus>("get_edge_control_status").catch(() => null),
      ]);
      if (Array.isArray(rules)) setEdgeRules(rules);
      if (status) setEdgeStatus(status);
    } catch {
      // ignore if backend unavailable
    }
  }, []);

  const refreshEdgeStatusOnly = useCallback(async () => {
    const invoke = getTauriInvoke();
    if (!invoke) return;
    try {
      const status = await invoke<EdgeControlStatus>("get_edge_control_status");
      if (status) setEdgeStatus(status);
    } catch {
      // ignore if backend unavailable
    }
  }, []);

  useEffect(() => {
    void refreshEdgeState();
  }, [refreshEdgeState]);

  // Poll live edge-crossing diagnostics gently every 1s ONLY when Edge-Crossing is enabled.
  useEffect(() => {
    if (!edgeStatus?.enabled) return;
    const timer = window.setInterval(() => {
      if (!document.hidden) void refreshEdgeStatusOnly();
    }, 1000);
    return () => window.clearInterval(timer);
  }, [edgeStatus?.enabled, refreshEdgeStatusOnly]);

  const persistEdgeRules = async (next: EdgeRule[], message?: string) => {
    const invoke = getTauriInvoke();
    setEdgeRules(next);
    setEdgeError("");
    setEdgeNotice("");
    if (!invoke) return;
    setEdgeBusy(true);
    try {
      const saved = await invoke<EdgeRule[]>("set_edge_layout", { rules: next });
      if (Array.isArray(saved)) setEdgeRules(saved);
      const hasEnabledRule = (Array.isArray(saved) ? saved : next).some(r => r.enabled);
      if (hasEnabledRule) {
        const syncedStatus = await invoke<EdgeControlStatus>("set_edge_crossing_enabled", { enabled: true });
        if (syncedStatus) setEdgeStatus(syncedStatus);
      } else {
        await refreshEdgeStatusOnly();
      }
      if (message) setEdgeNotice(message);
    } catch (err) {
      setEdgeError(err instanceof Error ? err.message : String(err));
    } finally {
      setEdgeBusy(false);
    }
  };

  const assignPeerToEdge = async (peer: RuntimeTrustedPeer, edge: EdgeSide | null) => {
    const withoutPeerAndEdge = edgeRules.filter(
      r => r.peer_id !== peer.peer_id && (edge === null || r.edge !== edge),
    );
    const next: EdgeRule[] = edge
      ? [
          ...withoutPeerAndEdge,
          { peer_id: peer.peer_id, peer_name: peer.name, edge, enabled: true },
        ]
      : withoutPeerAndEdge;
    await persistEdgeRules(
      next,
      edge ? `${peer.name} linked to the ${edge} edge of this PC.` : `Removed ${peer.name} from edge-crossing.`,
    );
  };

  const toggleEdgeCrossing = async (enabled: boolean) => {
    const invoke = getTauriInvoke();
    if (!invoke || edgeBusy) return;
    setEdgeBusy(true);
    setEdgeError("");
    setEdgeNotice("");
    try {
      const nextStatus = await invoke<EdgeControlStatus>("set_edge_crossing_enabled", { enabled });
      setEdgeStatus(nextStatus);
      setEdgeNotice(enabled ? "Edge-crossing enabled. Move cursor to a highlighted blue edge to switch." : "Edge-crossing disabled.");
    } catch (err) {
      setEdgeError(err instanceof Error ? err.message : String(err));
    } finally {
      setEdgeBusy(false);
    }
  };

  const handleReleaseCursor = async () => {
    const invoke = getTauriInvoke();
    if (!invoke) return;
    setEdgeError("");
    try {
      await invoke("release_edge_control");
      await refreshEdgeState();
      setEdgeNotice("Cursor returned to this PC.");
    } catch (err) {
      setEdgeError(err instanceof Error ? err.message : String(err));
    }
  };

  // Spatial canvas drag handlers — use window listeners so dragging from sibling dock pills
  // into the canvas never drops pointermove/pointerup events.
  const draggingPeerIdRef = useRef<string | null>(null);
  const hoverEdgeRef = useRef<EdgeSide | null>(null);

  useEffect(() => {
    draggingPeerIdRef.current = draggingPeerId;
    hoverEdgeRef.current = hoverEdge;
  }, [draggingPeerId, hoverEdge]);

  const handleSpatialPointerDown = (e: React.PointerEvent, peerId: string) => {
    e.preventDefault();
    draggingPeerIdRef.current = peerId;
    setDraggingPeerId(peerId);
    const rect = spatialRef.current?.getBoundingClientRect();
    if (rect) {
      setDragOffset({
        x: e.clientX - rect.left,
        y: e.clientY - rect.top,
      });
      const cx = rect.width / 2;
      const cy = rect.height / 2;
      const snapped = detectSnapEdge(e.clientX - rect.left - cx, e.clientY - rect.top - cy);
      hoverEdgeRef.current = snapped;
      setHoverEdge(snapped);
    }
    const onMove = (ev: PointerEvent) => {
      if (!draggingPeerIdRef.current || !spatialRef.current) return;
      const r = spatialRef.current.getBoundingClientRect();
      const lx = ev.clientX - r.left;
      const ly = ev.clientY - r.top;
      setDragOffset({ x: lx, y: ly });
      const dx = lx - r.width / 2;
      const dy = ly - r.height / 2;
      const nextEdge = Math.hypot(dx, dy) < 42 ? null : detectSnapEdge(dx, dy);
      hoverEdgeRef.current = nextEdge;
      setHoverEdge(nextEdge);
    };
    const onUp = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);
      const pid = draggingPeerIdRef.current;
      const targetEdge = hoverEdgeRef.current;
      draggingPeerIdRef.current = null;
      hoverEdgeRef.current = null;
      setDraggingPeerId(null);
      setHoverEdge(null);
      setDragOffset(null);
      if (pid && targetEdge) {
        const peer = peers.find(p => p.peer_id === pid);
        if (peer) void assignPeerToEdge(peer, targetEdge);
      }
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onUp);
  };

  const handleSpatialPointerMove = (_e: React.PointerEvent) => {
    // Handled via window pointermove while dragging.
  };

  const handleSpatialPointerUp = () => {
    // Handled via window pointerup while dragging.
  };

  // Extended Display status logic — strictly tied to an actual live/pending session or
  // currently attached virtual monitor so stale diagnostics can never lock the UI on Stop & Restore.
  const activeExtSession = sessions.find(
    s => s.kind === "windows_display" && (extSessionId ? s.session_id === extSessionId : (s.state === "active" || s.state === "pending")),
  );
  const liveSessionState = activeExtSession?.state ?? "";
  const isActuallyActive =
    liveSessionState === "active" ||
    (driverExtendedFlag && !activeExtSession);
  const isWaitingForApproval =
    !isActuallyActive && liveSessionState === "pending";
  const hasExtSession = isActuallyActive || isWaitingForApproval;

  // Reset stale telemetry when no extended display session is active anymore.
  useEffect(() => {
    if (activeExtSession || driverExtendedFlag) return;
    if (extSessionId || diagPhase || diagEncoded > 0 || diagTx > 0 || diagMonitorRes) {
      setExtSessionId("");
      setExtEncoder("");
      setDiagPhase("");
      setDiagBackend("");
      setDiagEncoded(0);
      setDiagTx(0);
      setDiagMonitorRes("");
    }
  }, [activeExtSession, driverExtendedFlag]);

  const fetchDisplayDiag = async (sid?: string) => {
    const fn = getTauriInvoke();
    if (!fn) return null;
    try {
      const d = await fn<{
        capture?: { session_id?: string; phase?: string; capture_backend?: string; encoder?: string; monitor_width?: number; monitor_height?: number; frames_encoded?: number; frames_transmitted?: number; last_error?: string | null; ffmpeg_stderr?: string } | null;
        session?: { state?: string; viewer_ready?: boolean; error?: string | null } | null;
      }>("get_display_session_diagnostics", { sessionId: sid || null });
      if (d?.capture) {
        const enc = d.capture.frames_encoded ?? 0;
        const tx = d.capture.frames_transmitted ?? 0;
        setDiagBackend(d.capture.capture_backend || "");
        if (d.capture.encoder) setExtEncoder(d.capture.encoder);
        if (d.capture.monitor_width && d.capture.monitor_height) {
          setDiagMonitorRes(`${d.capture.monitor_width}×${d.capture.monitor_height}`);
        }
        setDiagEncoded(enc);
        setDiagTx(tx);
        if ((tx > 0 || enc > 0) && d.capture.phase === "streaming") {
          setDiagPhase("Streaming live");
          if (!d.capture.last_error) setExtError("");
        } else {
          setDiagPhase(d.capture.phase || d.session?.state || "");
          if (d.capture.last_error) setExtError(d.capture.last_error);
          else if (d.session?.error) setExtError(d.session.error);
          else if (d.capture.phase === "stopped") setExtError("");
        }
      } else if (d?.session) {
        setDiagEncoded(0);
        setDiagTx(0);
        setDiagMonitorRes("");
        if (d.session.state) setDiagPhase(d.session.state);
        if (d.session.state === "active" && !d.session.error) setExtError("");
        else if (d.session.error) setExtError(d.session.error);
      } else {
        setDiagEncoded(0);
        setDiagTx(0);
        setDiagMonitorRes("");
        setDiagPhase("");
      }
      return d;
    } catch {
      return null;
    }
  };

  useEffect(() => {
    const trackedId = extSessionId || activeExtSession?.session_id || "";
    if (!trackedId) return;
    let cancelled = false;
    const tick = async () => {
      if (cancelled || document.hidden) return;
      await fetchDisplayDiag(trackedId);
    };
    void tick();
    const timer = window.setInterval(() => void tick(), 1500);
    return () => { cancelled = true; window.clearInterval(timer); };
  }, [extSessionId, activeExtSession?.session_id]);

  const [displays, setDisplays] = useState<DisplayBox[]>([]);
  displaysRef.current = displays;
  const [selectedId, setSelectedId] = useState("1");
  const [loading, setLoading] = useState(false);
  const [dragState, setDragState] = useState<{ id: string; startX: number; startY: number; origX: number; origY: number } | null>(null);
  const [posBusy, setPosBusy] = useState(false);
  const [posNotice, setPosNotice] = useState("");
  const [posError, setPosError] = useState("");

  // Auto-select the first online Android peer when peers load or the selected peer goes offline.
  const onlineAndroidKey = androidPeers.filter(p => p.online).map(p => p.peer_id).join(",");
  const allAndroidKey = androidPeers.map(p => p.peer_id).join(",");
  useEffect(() => {
    if (hasExtSession) return;
    const current = androidPeers.find(p => p.peer_id === extPeer);
    if (current?.online) return;
    const firstOnline = androidPeers.find(p => p.online);
    if (firstOnline) {
      setExtPeer(firstOnline.peer_id);
    } else if (!current && androidPeers.length > 0) {
      setExtPeer(androidPeers[0].peer_id);
    }
  }, [onlineAndroidKey, allAndroidKey, extPeer, hasExtSession]);

  const applyRealDisplays = (rawDisplays: RealDisplayInfo[]) => {
    const cw = Math.max(360, canvasRef.current?.clientWidth ?? 640);
    const ch = Math.max(220, canvasRef.current?.clientHeight ?? 260);
    const mapped = layoutDisplays(rawDisplays, cw, ch);
    setDisplays(mapped);
    if (mapped.length > 0 && !mapped.some(d => d.id === selectedId)) {
      const firstVirtual = mapped.find(isVirtualDisplay);
      setSelectedId((firstVirtual ?? mapped[0]).id);
    }
  };

  const refresh = async (_clearSavedForDevice?: string) => {
    setLoading(true);
    try {
      try { localStorage.removeItem(LAYOUT_KEY); } catch { /* ignore */ }
      const res = await getDisplayStatus();
      if (res) {
        setDriverPresent(Boolean(res.driver_pipe_present || res.virtual_monitor_available));
        setDriverResponding(res.driver_responding);
        setDriverVersion(res.driver_version ?? null);
        setDriverExtendedFlag(Boolean(res.extended_active));
        applyRealDisplays(res.displays);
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

  // Auto-refresh real Windows monitor list whenever a session goes live/stops (including modal approvals).
  const activeSessionKey = sessions
    .filter(s => s.kind === "windows_display")
    .map(s => `${s.session_id}:${s.state}`)
    .join(",");
  useEffect(() => {
    const t = window.setTimeout(() => { void refresh(); }, 600);
    return () => window.clearTimeout(t);
  }, [activeSessionKey, isActuallyActive]);

  const selected = displays.find(d => d.id === selectedId) ?? displays[0];
  const selectedExtPeer = androidPeers.find(p => p.peer_id === extPeer);
  const primaryDisplay = displays.find(d => d.primary) ?? displays[0];
  const activeVirtualDisplay =
    (selected && isVirtualDisplay(selected) ? selected : undefined) ??
    displays.find(isVirtualDisplay);

  const moveVirtualDisplay = async (target: DisplayBox, side: EdgeSide) => {
    const invoke = getTauriInvoke();
    setPosError("");
    setPosNotice("");
    if (!invoke) {
      setPosError("Desktop runtime unavailable");
      return;
    }
    const deviceName = target.device_name ?? target.id;
    setPosBusy(true);
    try {
      const updated = await invoke<RealDisplayInfo[]>("set_virtual_display_position", { deviceName, side });
      setPosNotice(`Moved Display ${target.id} (${target.name}) to ${sideDisplayLabel(side)} of main display`);
      if (Array.isArray(updated) && updated.length > 0) {
        applyRealDisplays(updated);
      } else {
        await refresh();
      }
    } catch (err) {
      setPosError(err instanceof Error ? err.message : String(err));
    } finally {
      setPosBusy(false);
    }
  };

  const nativeResForPeer = (peer?: RuntimeTrustedPeer): { res: string; fps: number; bitrate: number } => {
    if (!peer) return { res: "1920x1080", fps: 60, bitrate: 6000 };
    const isTab =
      peer.device_type === "tablet" ||
      /pad|opd|tab/i.test(peer.name);
    if (isTab) return { res: "1920x1356", fps: 60, bitrate: 7000 };
    return { res: "1920x1080", fps: 60, bitrate: 6000 };
  };

  // Auto-select device-matched resolution whenever the selected target device changes.
  useEffect(() => {
    if (hasExtSession || !extPeer) return;
    const p = androidPeers.find(x => x.peer_id === extPeer);
    if (!p) return;
    const matched = nativeResForPeer(p);
    setExtRes(matched.res);
    setExtFps(matched.fps);
    setExtBitrate(matched.bitrate);
    setPreset(matched.res === "1920x1356" ? "sharp" : "crisp");
  }, [extPeer]);

  const applyPreset = (id: DisplayPresetId) => {
    setPreset(id);
    if (id === "custom") {
      const matched = nativeResForPeer(androidPeers.find(p => p.peer_id === extPeer));
      setExtRes(matched.res);
      setExtFps(matched.fps);
      setExtBitrate(matched.bitrate);
      return;
    }
    const found = DISPLAY_PRESETS.find(p => p.id === id);
    if (found) {
      setExtRes(found.res);
      setExtFps(found.fps);
      setExtBitrate(found.bitrate);
    }
  };

  const handleExtend = async (override?: { res: string; fps: number; bitrate: number }) => {
    if (!selectedExtPeer?.online || extBusy) return;
    setExtBusy(true);
    setExtError("");
    setDiagText("");
    const useRes = override?.res ?? extRes;
    const useFps = override?.fps ?? extFps;
    const useBitrate = override?.bitrate ?? extBitrate;
    const [w, h] = useRes.split("x").map(Number);
    try {
      const out = await startExtendedDisplay(extPeer, w || 1920, h || 1080, useFps, useBitrate, extOrientation);
      setExtSessionId(out.session_id);
      setExtEncoder(out.encoder);
      setDiagPhase("pending");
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
      await stopExtendedDisplay(extSessionId || activeExtSession?.session_id || undefined);
      setExtSessionId("");
      setExtEncoder("");
      setDiagPhase("");
      setDiagBackend("");
      setDiagEncoded(0);
      setDiagTx(0);
      await refresh();
    } catch (err) {
      setExtError(err instanceof Error ? err.message : String(err));
    } finally {
      setExtBusy(false);
    }
  };

  const handleRetrySafeSettings = async () => {
    setPreset("custom");
    setExtRes("1280x720");
    setExtFps(30);
    setExtBitrate(2500);
    if (hasExtSession) {
      await handleStopExtend();
    }
    await handleExtend({ res: "1280x720", fps: 30, bitrate: 2500 });
  };

  const handleRestartVirtualDisplay = async () => {
    const invoke = getTauriInvoke();
    setExtBusy(true);
    setExtError("");
    setDiagText("");
    try {
      if (hasExtSession) {
        await stopExtendedDisplay(extSessionId || activeExtSession?.session_id || undefined);
      }
      setExtSessionId("");
      setDiagPhase("");
      setDiagEncoded(0);
      setDiagTx(0);
      setDiagMonitorRes("");
      if (invoke) {
        const [w, h] = extRes.split("x").map(Number);
        const status = await invoke<{
          driver_pipe_present: boolean;
          driver_responding?: boolean;
          driver_version?: string | null;
          extended_active?: boolean;
          displays: RealDisplayInfo[];
        }>("restart_virtual_display_driver", {
          width: w || 1920,
          height: h || 1356,
          refreshHz: extFps || 60,
          minCount: 2,
        });
        setDriverPresent(Boolean(status.driver_pipe_present));
        setDriverResponding(status.driver_responding);
        setDriverVersion(status.driver_version ?? null);
        setDriverExtendedFlag(Boolean(status.extended_active));
        applyRealDisplays(status.displays);
        setDiagText("Virtual Display Driver restarted with 2 virtual monitors + native tablet/phone resolutions (1920×1356, 1920×864, 1920×1080).");
      } else {
        await refresh();
        setDiagText("Virtual display state refreshed.");
      }
    } catch (err) {
      setExtError(err instanceof Error ? err.message : String(err));
    } finally {
      setExtBusy(false);
    }
  };

  const handleCopyDiagnostics = () => {
    void fetchDisplayDiag(extSessionId || activeExtSession?.session_id).then(d => {
      const payload = JSON.stringify({
        driverPresent,
        driverResponding,
        driverVersion,
        isActuallyActive,
        isWaitingForApproval,
        preset,
        resolution: extRes,
        fps: extFps,
        bitrateKbps: extBitrate,
        edgeStatus,
        edgeRules,
        diagnostics: d ?? {},
      }, null, 2);
      void navigator.clipboard?.writeText(payload).catch(() => {});
      setDiagText("Display diagnostics copied to clipboard.");
    });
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
    const bounds = canvasRef.current?.getBoundingClientRect();
    const maxCanvasW = bounds ? Math.max(200, bounds.width) : 620;
    const maxCanvasH = bounds ? Math.max(120, bounds.height) : 232;
    setDisplays(prev =>
      prev.map(d =>
        d.id === dragState.id
          ? {
              ...d,
              boxX: Math.max(8, Math.min(maxCanvasW - d.boxW - 8, dragState.origX + dx)),
              boxY: Math.max(8, Math.min(maxCanvasH - d.boxH - 8, dragState.origY + dy)),
            }
          : d,
      ),
    );
  };

  const handlePointerUp = () => {
    if (!dragState) return;
    const currentDisplays = displaysRef.current;
    const dragged = currentDisplays.find(d => d.id === dragState.id);
    const primary = currentDisplays.find(d => d.primary) ?? currentDisplays[0];
    setDragState(null);
    if (dragged && primary && dragged.id !== primary.id && isVirtualDisplay(dragged)) {
      const dragCx = dragged.boxX + dragged.boxW / 2;
      const dragCy = dragged.boxY + dragged.boxH / 2;
      const primCx = primary.boxX + primary.boxW / 2;
      const primCy = primary.boxY + primary.boxH / 2;
      const side = detectSnapEdge(dragCx - primCx, dragCy - primCy);
      void moveVirtualDisplay(dragged, side);
    } else {
      // Re-snap strictly to real OS coordinates so Display 1 can never drift over Display 2.
      applyRealDisplays(currentDisplays);
    }
  };

  const showExtend = viewTab === "extend" || viewTab === "both";
  const showEdge = viewTab === "edge" || viewTab === "both";

  const statusPillTone = isActuallyActive ? "ok" : isWaitingForApproval ? "info" : driverPresent ? "ok" : "warn";
  const statusPillLabel = isActuallyActive
    ? "Live"
    : isWaitingForApproval
      ? "Waiting for approval"
      : driverPresent
        ? `Driver ready${driverVersion ? ` v${driverVersion}` : ""}`
        : "Driver not installed";

  const assignedRuleByEdge = (edge: EdgeSide) => edgeRules.find(r => r.edge === edge && r.enabled);
  const unassignedPeers = androidPeers.filter(p => !edgeRules.some(r => r.peer_id === p.peer_id && r.enabled));
  const edgeStateLabel = edgeStatus?.state === "remote_active"
    ? `Controlling ${edgeStatus.active_peer_name ?? "device"}`
    : edgeStatus?.state === "locked" || edgeStatus?.edge_locked
      ? "Edge locked"
      : edgeStatus?.enabled
        ? "Watching edges"
        : "Off";

  const renderEdgeSlot = (edge: EdgeSide) => {
    const rule = assignedRuleByEdge(edge);
    const peer = rule ? peers.find(p => p.peer_id === rule.peer_id) : undefined;
    const isHovered = hoverEdge === edge && draggingPeerId !== null;
    const isActiveRemote = edgeStatus?.active_edge === edge && edgeStatus?.state === "remote_active";
    const isVertical = edge === "top" || edge === "bottom";

    const iconForEdge =
      edge === "left" ? <ArrowLeft size={13} /> :
      edge === "right" ? <ArrowRight size={13} /> :
      edge === "top" ? <ArrowUp size={13} /> :
      <ArrowDown size={13} />;

    return (
      <div
        style={{
          minWidth: isVertical ? 148 : 132,
          minHeight: isVertical ? 60 : 96,
          padding: "10px 12px",
          borderRadius: 10,
          border: isHovered || isActiveRemote
            ? "1.5px solid var(--accent, #3B82F6)"
            : rule
              ? "1px solid rgba(59, 130, 246, 0.5)"
              : "1px dashed var(--border-strong, #32323a)",
          background: isHovered || isActiveRemote
            ? "rgba(59, 130, 246, 0.16)"
            : rule
              ? "rgba(20, 20, 23, 0.94)"
              : "rgba(20, 20, 23, 0.55)",
          boxShadow: isHovered || isActiveRemote
            ? "0 0 22px rgba(59, 130, 246, 0.35)"
            : rule
              ? "0 0 12px rgba(59, 130, 246, 0.14)"
              : "none",
          display: "flex",
          flexDirection: "column",
          alignItems: "center",
          justifyContent: "center",
          gap: 5,
          textAlign: "center",
          cursor: rule && peer ? "grab" : "default",
          transition: "all 140ms ease",
          userSelect: "none",
        }}
        onPointerDown={rule && peer ? e => handleSpatialPointerDown(e, peer.peer_id) : undefined}
      >
        {rule ? (
          <>
            <div style={{ display: "flex", alignItems: "center", gap: 6, color: "var(--accent, #3B82F6)" }}>
              <DeviceIcon type={peer?.device_type ?? "phone"} size={15} />
              <span
                className="status-dot"
                style={{ background: peer?.online ? "var(--connected, #22c55e)" : "var(--text-muted)" }}
              />
            </div>
            <div style={{ fontSize: 12.5, fontWeight: 600, color: "var(--text)", maxWidth: 120, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
              {rule.peer_name}
            </div>
            <button
              type="button"
              className="btn btn-sm btn-ghost"
              style={{ height: 20, padding: "0 6px", fontSize: 10.5, color: "var(--text-muted)" }}
              onPointerDown={e => e.stopPropagation()}
              onClick={() => {
                if (peer) void assignPeerToEdge(peer, null);
                else void persistEdgeRules(edgeRules.filter(r => r.edge !== edge));
              }}
            >
              Unlink
            </button>
          </>
        ) : (
          <div style={{ display: "flex", alignItems: "center", gap: 4, fontSize: 11.5, color: isHovered ? "var(--accent, #3B82F6)" : "var(--text-muted)" }}>
            {iconForEdge}
            <span style={{ textTransform: "capitalize" }}>{edge} edge</span>
          </div>
        )}
      </div>
    );
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      {/* Top Segmented Mode Toggle */}
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
        <div className="segmented" role="tablist" aria-label="Display layout mode">
          <button
            type="button"
            role="tab"
            aria-selected={viewTab === "both"}
            className={viewTab === "both" ? "active" : ""}
            onClick={() => setViewTab("both")}
          >
            Both
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={viewTab === "extend"}
            className={viewTab === "extend" ? "active" : ""}
            onClick={() => setViewTab("extend")}
          >
            Extended Display
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={viewTab === "edge"}
            className={viewTab === "edge" ? "active" : ""}
            onClick={() => setViewTab("edge")}
          >
            Edge-Crossing
          </button>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <span className="pill" style={{ fontVariantNumeric: "tabular-nums" }}>
            <span className="status-dot" style={{ background: edgeStatus?.enabled ? "var(--connected, #22c55e)" : "var(--text-muted)" }} />
            Edge: {edgeStateLabel}
          </span>
          <span className={`pill ${statusPillTone}`}>
            <span className={`status-dot ${isActuallyActive ? "online" : isWaitingForApproval ? "paused" : driverPresent ? "online" : "offline"}`} />
            {statusPillLabel}
          </span>
        </div>
      </div>

      {/* Spatial Multi-Device Edge-Crossing Canvas */}
      {showEdge && (
        <section
          className="card"
          style={{
            display: "flex",
            flexDirection: "column",
            gap: 14,
            background: "var(--surface, #141417)",
            borderColor: "var(--border, #26262b)",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
            <div>
              <h3 className="section-heading" style={{ display: "flex", alignItems: "center", gap: 8 }}>
                <MousePointer2 size={16} style={{ color: "var(--accent, #3B82F6)" }} />
                Seamless edge-crossing
              </h3>
              <p className="page-subtitle" style={{ fontSize: 13 }}>
                Drag your phone or tablet to any side of this PC. Glide the cursor across the glowing blue edge to control it with your PC mouse and keyboard.
              </p>
            </div>
            <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
              <span style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                {edgeStatus?.enabled ? "Active" : "Paused"}
              </span>
              <ToggleSwitch
                checked={Boolean(edgeStatus?.enabled)}
                disabled={edgeBusy}
                label="Enable seamless edge-crossing"
                onChange={next => void toggleEdgeCrossing(next)}
              />
            </div>
          </div>

          {/* Crisp .dot-canvas Spatial Arrangement */}
          <div
            ref={spatialRef}
            className="dot-canvas"
            onPointerMove={handleSpatialPointerMove}
            onPointerUp={handleSpatialPointerUp}
            onPointerCancel={handleSpatialPointerUp}
            style={{
              position: "relative",
              borderRadius: 12,
              border: "1px solid var(--border, #26262b)",
              backgroundColor: "#09090B",
              backgroundImage: "radial-gradient(rgba(161, 161, 170, 0.22) 1px, transparent 1px)",
              backgroundSize: "18px 18px",
              padding: "24px 18px",
              minHeight: 300,
              display: "grid",
              gridTemplateColumns: "1fr auto 1fr",
              gridTemplateRows: "auto auto auto",
              alignItems: "center",
              justifyItems: "center",
              gap: 14,
              overflow: "hidden",
            }}
          >
            {/* Top Edge Slot */}
            <div style={{ gridColumn: "2", gridRow: "1" }}>
              {renderEdgeSlot("top")}
            </div>

            {/* Left Edge Slot */}
            <div style={{ gridColumn: "1", gridRow: "2", justifySelf: "end" }}>
              {renderEdgeSlot("left")}
            </div>

            {/* Central PC Monitor Block with Glowing Signal Blue Edge Bars */}
            <div
              style={{
                gridColumn: "2",
                gridRow: "2",
                position: "relative",
                width: 196,
                height: 118,
                borderRadius: 10,
                border: "1.5px solid var(--border-strong, #3f3f46)",
                background: "linear-gradient(180deg, #18181b 0%, #111114 100%)",
                boxShadow: "0 12px 32px rgba(0, 0, 0, 0.55)",
                display: "flex",
                flexDirection: "column",
                alignItems: "center",
                justifyContent: "center",
                gap: 5,
              }}
            >
              {/* Glowing edge highlight strips */}
              {EDGE_SIDES.map(side => {
                const linked = Boolean(assignedRuleByEdge(side));
                const hot = (hoverEdge === side && draggingPeerId !== null) || (edgeStatus?.active_edge === side && edgeStatus?.state === "remote_active");
                if (!linked && !hot) return null;
                const posStyle: React.CSSProperties =
                  side === "left"
                    ? { left: -2, top: 10, bottom: 10, width: 4 }
                    : side === "right"
                      ? { right: -2, top: 10, bottom: 10, width: 4 }
                      : side === "top"
                        ? { top: -2, left: 10, right: 10, height: 4 }
                        : { bottom: -2, left: 10, right: 10, height: 4 };
                return (
                  <div
                    key={side}
                    aria-hidden="true"
                    style={{
                      position: "absolute",
                      borderRadius: 999,
                      background: hot ? "#60A5FA" : "var(--accent, #3B82F6)",
                      boxShadow: hot
                        ? "0 0 14px 3px rgba(59, 130, 246, 0.9)"
                        : "0 0 10px 1px rgba(59, 130, 246, 0.65)",
                      ...posStyle,
                    }}
                  />
                );
              })}

              <Monitor size={22} style={{ color: "var(--accent, #3B82F6)" }} />
              <div style={{ fontSize: 13.5, fontWeight: 650, color: "var(--text)" }}>This PC</div>
              <div style={{ fontSize: 11, color: "var(--text-secondary)", fontVariantNumeric: "tabular-nums" }}>
                {primaryDisplay ? `${primaryDisplay.width}×${primaryDisplay.height}` : "Primary display"}
              </div>
            </div>

            {/* Right Edge Slot */}
            <div style={{ gridColumn: "3", gridRow: "2", justifySelf: "start" }}>
              {renderEdgeSlot("right")}
            </div>

            {/* Bottom Edge Slot */}
            <div style={{ gridColumn: "2", gridRow: "3" }}>
              {renderEdgeSlot("bottom")}
            </div>

            {/* Live dragged ghost pill */}
            {draggingPeerId && dragOffset && (
              <div
                style={{
                  position: "absolute",
                  left: dragOffset.x,
                  top: dragOffset.y,
                  transform: "translate(-50%, -50%)",
                  pointerEvents: "none",
                  padding: "6px 12px",
                  borderRadius: 999,
                  background: "var(--accent, #3B82F6)",
                  color: "#fff",
                  fontSize: 12,
                  fontWeight: 600,
                  boxShadow: "0 8px 24px rgba(59, 130, 246, 0.45)",
                  zIndex: 10,
                }}
              >
                {peers.find(p => p.peer_id === draggingPeerId)?.name ?? "Device"}
                {hoverEdge ? ` → ${hoverEdge}` : ""}
              </div>
            )}
          </div>

          {/* Unassigned Devices Dock + Quick Edge Assign Buttons */}
          {androidPeers.length === 0 ? (
            <div style={{ fontSize: 12.5, color: "var(--text-muted)" }}>
              Pair an Android phone or tablet under <strong>Devices</strong> to place it around your PC canvas.
            </div>
          ) : (
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
              <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                <span style={{ fontSize: 12, color: "var(--text-muted)" }}>
                  {unassignedPeers.length > 0 ? "Drag onto canvas:" : "All devices placed."}
                </span>
                {unassignedPeers.map(peer => (
                  <div
                    key={peer.peer_id}
                    onPointerDown={e => handleSpatialPointerDown(e, peer.peer_id)}
                    style={{
                      display: "inline-flex",
                      alignItems: "center",
                      gap: 7,
                      padding: "6px 11px",
                      borderRadius: 999,
                      background: "var(--surface-elevated, #202024)",
                      border: "1px solid var(--border-strong, #32323a)",
                      fontSize: 12.5,
                      fontWeight: 500,
                      color: "var(--text)",
                      cursor: "grab",
                      userSelect: "none",
                    }}
                  >
                    <DeviceIcon type={peer.device_type} size={14} />
                    <span>{peer.name}</span>
                    <span
                      className="status-dot"
                      style={{ background: peer.online ? "var(--connected, #22c55e)" : "var(--text-muted)" }}
                    />
                  </div>
                ))}
              </div>

              {/* Direct 1-click edge editor for every paired device */}
              <div style={{ display: "flex", flexDirection: "column", gap: 6, width: "100%", marginTop: 4 }}>
                {androidPeers.map(peer => {
                  const currentRule = edgeRules.find(r => r.peer_id === peer.peer_id && r.enabled);
                  const currentEdge = currentRule?.edge ?? null;
                  return (
                    <div
                      key={`edge-row-${peer.peer_id}`}
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 10,
                        flexWrap: "wrap",
                        padding: "8px 12px",
                        borderRadius: 10,
                        background: "rgba(9, 9, 11, 0.45)",
                        border: "1px solid var(--border, #26262b)",
                      }}
                    >
                      <div style={{ display: "inline-flex", alignItems: "center", gap: 7, fontSize: 12.5, fontWeight: 500, color: "var(--text)" }}>
                        <DeviceIcon type={peer.device_type} size={14} />
                        <span>{peer.name}</span>
                        <span
                          className="status-dot"
                          style={{ background: peer.online ? "var(--connected, #22c55e)" : "var(--text-muted)" }}
                        />
                      </div>
                      <div style={{ display: "inline-flex", alignItems: "center", gap: 4, flexWrap: "wrap" }}>
                        {EDGE_SIDES.map(side => {
                          const active = currentEdge === side;
                          return (
                            <button
                              key={side}
                              type="button"
                              disabled={edgeBusy}
                              className={`preset-pill ${active ? "active" : ""}`}
                              style={{ padding: "3px 10px", fontSize: 11.5, textTransform: "capitalize" }}
                              onClick={() => void assignPeerToEdge(peer, side)}
                            >
                              {side}
                            </button>
                          );
                        })}
                        <button
                          type="button"
                          disabled={edgeBusy || !currentEdge}
                          className="preset-pill"
                          style={{ padding: "3px 10px", fontSize: 11.5, opacity: currentEdge ? 1 : 0.45 }}
                          onClick={() => void assignPeerToEdge(peer, null)}
                        >
                          Off
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          )}

          {/* Safety Bar: Ctrl+Alt+Home Panic Escape + Release Cursor */}
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 12,
              flexWrap: "wrap",
              padding: "10px 14px",
              borderRadius: 10,
              background: "var(--surface-elevated, #202024)",
              border: "1px solid var(--border-subtle, #26262b)",
            }}
          >
            <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap", fontSize: 12.5, color: "var(--text-secondary)" }}>
              <Keyboard size={14} style={{ color: "var(--accent, #3B82F6)" }} />
              <span>Panic escape:</span>
              <span style={{ display: "inline-flex", alignItems: "center", gap: 3 }}>
                <KeyCap>Ctrl</KeyCap>+<KeyCap>Alt</KeyCap>+<KeyCap>Home</KeyCap>
                <span style={{ color: "var(--text-muted)", margin: "0 2px" }}>/</span>
                <KeyCap>Esc</KeyCap>
              </span>
              <span style={{ color: "var(--text-muted)" }}>·</span>
              <span style={{ display: "inline-flex", alignItems: "center", gap: 3 }}>
                Toggle edge-lock: <KeyCap>Ctrl</KeyCap>+<KeyCap>Alt</KeyCap>+<KeyCap>L</KeyCap>
              </span>
            </div>

            <button
              type="button"
              className="btn btn-sm"
              style={{
                borderColor: edgeStatus?.state === "remote_active" ? "var(--accent, #3B82F6)" : undefined,
                color: edgeStatus?.state === "remote_active" ? "var(--accent, #3B82F6)" : undefined,
              }}
              onClick={() => void handleReleaseCursor()}
            >
              <Unlock size={13} /> Release cursor
            </button>
          </div>

          {/* Live Edge-Crossing Diagnostics (polled every 1s only when enabled) */}
          {edgeStatus?.enabled && (
            <div
              style={{
                display: "flex",
                flexDirection: "column",
                gap: 8,
                padding: "11px 14px",
                borderRadius: 10,
                background: "rgba(9, 9, 11, 0.72)",
                border: "1px solid var(--border, #26262b)",
              }}
              aria-live="polite"
            >
              <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 12, fontWeight: 600, color: "var(--text-secondary)" }}>
                <Activity size={13} style={{ color: "var(--accent, #3B82F6)" }} />
                Live diagnostics
              </div>

              <div className="telemetry-strip">
                <span className="telemetry-pill">
                  <span
                    className="status-dot"
                    style={{ background: edgeStatus.hook_running ? "var(--connected, #22c55e)" : "#f59e0b" }}
                  />
                  Hook running:{" "}
                  <strong style={{ color: edgeStatus.hook_running ? "var(--connected, #22c55e)" : "#f59e0b" }}>
                    {edgeStatus.hook_running ? "Yes" : "Paused"}
                  </strong>
                </span>

                <span className="telemetry-pill" style={{ fontVariantNumeric: "tabular-nums" }}>
                  Last cursor: <strong>{formatCursorCoords(edgeStatus)}</strong>
                  {formatVirtualRect(edgeStatus.virtual_rect) && (
                    <span style={{ color: "var(--text-muted)", marginLeft: 4 }}>
                      in {formatVirtualRect(edgeStatus.virtual_rect)}
                    </span>
                  )}
                </span>

                <span className="telemetry-pill" style={{ fontVariantNumeric: "tabular-nums" }}>
                  Events seen: <strong>{typeof edgeStatus.events_seen === "number" ? edgeStatus.events_seen.toLocaleString() : "—"}</strong>
                </span>

                <span className="telemetry-pill">
                  Last edge triggered:{" "}
                  <strong>{formatEdgeName(edgeStatus.last_edge_triggered ?? edgeStatus.last_edge ?? edgeStatus.active_edge)}</strong>
                </span>

                <span className="telemetry-pill">
                  Linked edges:{" "}
                  <strong style={{ color: (edgeStatus.rules_count ?? 0) > 0 ? "var(--connected, #22c55e)" : "#f59e0b" }}>
                    {edgeStatus.rules_count ?? 0}
                  </strong>
                </span>
              </div>

              {(edgeStatus.rules_count ?? 0) === 0 && (
                <div style={{ fontSize: 12, color: "#f59e0b", marginTop: 2 }}>
                  No edges are linked yet — assign a phone or tablet to Left, Right, Top, or Bottom above so your cursor can cross over.
                </div>
              )}

              <div style={{ display: "flex", alignItems: "center", gap: 7, fontSize: 12, color: "var(--text-secondary)" }}>
                <Info size={13} style={{ color: "var(--accent, #3B82F6)", flexShrink: 0 }} />
                <span>
                  <strong>Unify Accessibility must be ON on the phone/tablet</strong> for the cursor to appear when crossing edges.
                </span>
              </div>
            </div>
          )}

          {edgeNotice && !edgeError && <div className="alert ok" role="status">{edgeNotice}</div>}
          {(edgeError || edgeStatus?.last_error) && (
            <FriendlyErrorCard
              error={edgeError ? plainEnglishEdgeError(edgeError) : plainEnglishEdgeError(edgeStatus?.last_error ?? "")}
              featureHint="Edge-crossing control"
            />
          )}
        </section>
      )}

      {/* Extended Display Controls & Monitor Arrangement */}
      {showExtend && (
        <>
          <div
            ref={extendRef}
            className="card"
            style={{
              display: "flex",
              flexDirection: "column",
              gap: 14,
              background: "var(--surface, #141417)",
              borderColor: focusSection === "extend" ? "var(--accent-border, rgba(59, 130, 246, 0.45))" : "var(--border, #26262b)",
            }}
          >
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
              <div>
                <h3 className="section-heading">Extended display</h3>
                <p className="page-subtitle" style={{ fontSize: 13 }}>
                  Add a second independent Windows desktop monitor and stream it smoothly to your tablet or phone.
                </p>
              </div>
              <span className={`pill ${statusPillTone}`}>
                <span className={`status-dot ${isActuallyActive ? "online" : isWaitingForApproval ? "paused" : driverPresent ? "online" : "offline"}`} />
                {statusPillLabel}
              </span>
            </div>

            {!driverPresent && (
              <div className="alert warn" role="status">
                <ShieldAlert size={16} style={{ flexShrink: 0, marginTop: 1 }} />
                <div>
                  <strong>Virtual Display Driver isn&apos;t ready yet.</strong>{" "}
                  Install or repair it under <strong>Settings → System Components</strong> to extend your Windows desktop to a tablet or phone.
                </div>
              </div>
            )}

            <div className="preset-strip" role="group" aria-label="Extended display presets">
              {DISPLAY_PRESETS.map(p => (
                <button
                  key={p.id}
                  type="button"
                  className={`preset-pill ${preset === p.id ? "active" : ""}`}
                  disabled={hasExtSession || extBusy}
                  onClick={() => applyPreset(p.id)}
                >
                  {p.label}
                </button>
              ))}
              <button
                type="button"
                className={`preset-pill ${preset === "custom" ? "active" : ""}`}
                disabled={hasExtSession || extBusy}
                onClick={() => applyPreset("custom")}
              >
                Custom
              </button>
            </div>

            <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
              <select className="select" aria-label="Target tablet" value={extPeer} disabled={hasExtSession || extBusy} onChange={e => setExtPeer(e.target.value)}>
                <option value="">Select tablet or phone…</option>
                {androidPeers.map(p => (
                  <option key={p.peer_id} value={p.peer_id}>{p.name} · {p.online ? "Online" : "Offline"}</option>
                ))}
              </select>

              <button
                type="button"
                className="btn btn-sm btn-ghost"
                onClick={() => setShowAdvancedExt(v => !v)}
              >
                {showAdvancedExt || preset === "custom" ? "Hide advanced" : "Advanced"}
              </button>

              {!hasExtSession ? (
                <button
                  type="button"
                  className="btn btn-primary"
                  style={{ background: "var(--accent, #3B82F6)", borderColor: "var(--accent, #3B82F6)", color: "#fff" }}
                  disabled={!driverPresent || !selectedExtPeer?.online || extBusy}
                  onClick={() => void handleExtend()}
                >
                  <MonitorUp size={14} /> {extBusy ? "Starting…" : "Extend Display"}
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

            <div style={{ fontSize: 12.5, color: "var(--text-muted)", display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
              <span>
                Audio playback on your second monitor: open <strong style={{ color: "var(--text-secondary)" }}>Tools → Audio → Listen to PC</strong> on your tablet or phone (auto-popup approval appears here).
              </span>
            </div>

            {(showAdvancedExt || preset === "custom") && (
              <div
                style={{
                  display: "flex",
                  gap: 8,
                  flexWrap: "wrap",
                  alignItems: "center",
                  padding: "10px 12px",
                  borderRadius: 10,
                  background: "rgba(9, 9, 11, 0.55)",
                  border: "1px solid var(--border, #26262b)",
                }}
              >
                <span style={{ fontSize: 12, color: "var(--text-muted)", marginRight: 4 }}>Advanced:</span>
                <select className="select" aria-label="Orientation" value={extOrientation} disabled={hasExtSession || extBusy} onChange={e => setExtOrientation(Number(e.target.value))}>
                  <option value={0}>Landscape</option>
                  <option value={90}>Portrait</option>
                </select>
                <select className="select" aria-label="Resolution" value={extRes} disabled={hasExtSession || extBusy} onChange={e => setExtRes(e.target.value)}>
                  <option value="1280x720">1280 × 720 (16:9 Phone/PC)</option>
                  <option value="1920x1080">1920 × 1080 (16:9 Full HD)</option>
                  <option value="1920x1356">1920 × 1356 (7:5 OnePlus Pad / Tablet)</option>
                  <option value="1920x1200">1920 × 1200 (16:10 Tablet)</option>
                  <option value="1600x1200">1600 × 1200 (4:3 iPad/Tablet)</option>
                  <option value="1920x864">1920 × 864 (20:9 Tall Phone)</option>
                  <option value="2560x1440">2560 × 1440 (16:9 QHD)</option>
                </select>
                <select className="select" aria-label="Refresh rate" value={extFps} disabled={hasExtSession || extBusy} onChange={e => setExtFps(Number(e.target.value))}>
                  <option value={30}>30 FPS</option>
                  <option value={60}>60 FPS</option>
                </select>
                <select className="select" aria-label="Stream bitrate" value={extBitrate} disabled={hasExtSession || extBusy} onChange={e => setExtBitrate(Number(e.target.value))}>
                  <option value={2500}>2.5 Mbps</option>
                  <option value={6000}>6 Mbps</option>
                  <option value={10000}>10 Mbps</option>
                  <option value={12000}>12 Mbps</option>
                </select>
                <button
                  type="button"
                  className="btn btn-sm"
                  disabled={extBusy}
                  title="Restart the Virtual Display Driver (UAC) so newly selected custom resolutions like 1920×1356 load into Windows"
                  onClick={() => void handleRestartVirtualDisplay()}
                >
                  <RotateCcw size={13} /> Apply &amp; restart driver
                </button>
              </div>
            )}

            {(hasExtSession || diagPhase) && (
              <div className="telemetry-strip">
                {diagPhase && (
                  <span className="telemetry-pill">
                    Phase <strong>{humanizePhase(diagPhase)}</strong>
                  </span>
                )}
                <span className="telemetry-pill">
                  Mode{" "}
                  <strong>
                    {diagMonitorRes && diagMonitorRes !== extRes.replace("x", "×")
                      ? `${diagMonitorRes} (fallback for ${extRes.replace("x", "×")})`
                      : `${extRes.replace("x", "×")} · ${extFps} FPS`}
                  </strong>
                </span>
                {diagMonitorRes && diagMonitorRes !== extRes.replace("x", "×") && (
                  <button
                    type="button"
                    className="btn btn-sm"
                    disabled={extBusy}
                    title="Restart Virtual Display Driver (one-time UAC) to load native resolutions and enable 3 monitors"
                    onClick={() => void handleRestartVirtualDisplay()}
                  >
                    <RotateCcw size={12} /> Unlock {extRes.replace("x", "×")} &amp; 3rd monitor
                  </button>
                )}
                <span className="telemetry-pill">
                  Frames <strong>{diagEncoded} enc / {diagTx} tx</strong>
                </span>
                {(extEncoder || diagBackend) && (
                  <span className="telemetry-pill">
                    Encoder <strong>{extEncoder || diagBackend}</strong>
                  </span>
                )}
                <button type="button" className="btn btn-sm btn-ghost" onClick={handleCopyDiagnostics}>
                  Copy diagnostics
                </button>
              </div>
            )}

            {diagText && <div className="alert ok" role="status">{diagText}</div>}

            {extError && (
              <FriendlyErrorCard
                error={extError}
                peerName={selectedExtPeer?.name}
                featureHint="Extended display"
                onRetry={selectedExtPeer?.online && !extBusy ? () => void handleRetrySafeSettings() : undefined}
                retryLabel="Retry safe settings"
                extraActions={(
                  <>
                    <button type="button" className="btn btn-sm" disabled={extBusy} onClick={() => void handleRestartVirtualDisplay()}>
                      <RotateCcw size={13} /> Restart virtual display
                    </button>
                    <button type="button" className="btn btn-sm btn-ghost" onClick={handleCopyDiagnostics}>
                      Copy diagnostics
                    </button>
                  </>
                )}
              />
            )}
          </div>

          {/* Real Windows Monitor Arrangement */}
          <div
            className="card"
            style={{
              display: "flex",
              flexDirection: "column",
              gap: 14,
              background: "var(--surface, #141417)",
              borderColor: "var(--border, #26262b)",
            }}
          >
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
              <div>
                <h3 className="section-heading">Windows monitor arrangement</h3>
                <p className="page-subtitle" style={{ fontSize: 13 }}>
                  Detected Windows monitors ({displays.length}). Drag the virtual monitor around your main display or snap it to a side to move it in Windows Display Settings.
                </p>
              </div>
              <button type="button" className="btn btn-sm" disabled={loading || posBusy} onClick={() => void refresh()}>
                <RefreshCw size={13} /> Refresh
              </button>
            </div>

            {activeVirtualDisplay ? (
              <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                <span style={{ fontSize: 12, color: "var(--text-muted)" }}>
                  Snap Display {activeVirtualDisplay.id} ({activeVirtualDisplay.name}):
                </span>
                {(
                  [
                    { side: "left" as EdgeSide, label: "Snap Left", icon: <ArrowLeft size={13} /> },
                    { side: "right" as EdgeSide, label: "Snap Right", icon: <ArrowRight size={13} /> },
                    { side: "top" as EdgeSide, label: "Snap Above", icon: <ArrowUp size={13} /> },
                    { side: "bottom" as EdgeSide, label: "Snap Below", icon: <ArrowDown size={13} /> },
                  ]
                ).map(btn => (
                  <button
                    key={btn.side}
                    type="button"
                    className="btn btn-sm"
                    disabled={posBusy}
                    onClick={() => void moveVirtualDisplay(activeVirtualDisplay, btn.side)}
                  >
                    {btn.icon}
                    {btn.label}
                  </button>
                ))}
              </div>
            ) : (
              displays.length > 0 && (
                <div style={{ fontSize: 12, color: "var(--text-muted)" }}>
                  Start Extended Display above to attach and reposition the virtual monitor in Windows Display Settings.
                </div>
              )
            )}

            {posNotice && !posError && <div className="alert ok" role="status">{posNotice}</div>}
            {posError && (
              <FriendlyErrorCard
                error={posError}
                featureHint="Windows monitor arrangement"
              />
            )}

            <div
              ref={canvasRef}
              className="display-canvas dot-canvas"
              onPointerMove={handlePointerMove}
              onPointerUp={handlePointerUp}
              onPointerCancel={handlePointerUp}
              style={{
                backgroundColor: "#09090B",
                backgroundImage: "radial-gradient(rgba(161, 161, 170, 0.2) 1px, transparent 1px)",
                backgroundSize: "18px 18px",
                borderColor: "var(--border, #26262b)",
              }}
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
                    style={{
                      left: item.boxX,
                      top: item.boxY,
                      width: item.boxW,
                      height: item.boxH,
                      borderColor: item.id === selectedId ? "var(--accent, #3B82F6)" : undefined,
                      background: item.id === selectedId ? "rgba(59, 130, 246, 0.14)" : "var(--surface, #141417)",
                    }}
                    onPointerDown={e => handlePointerDown(e, item)}
                    onClick={() => setSelectedId(item.id)}
                    onKeyDown={e => { if (e.key === "Enter" || e.key === " ") setSelectedId(item.id); }}
                  >
                    {item.is_virtual ? <Tablet size={16} /> : <Monitor size={16} />}
                    <span style={{ fontSize: 16, marginTop: 2 }}>{item.id}</span>
                    <span style={{ fontSize: 10, fontWeight: 400, color: "var(--text-secondary)", fontVariantNumeric: "tabular-nums" }}>
                      {item.width}×{item.height}
                    </span>
                  </div>
                ))
              )}
            </div>

            {selected ? (
              <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 12, fontSize: 13 }}>
                <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                  <MonitorUp size={15} style={{ color: "var(--accent, #3B82F6)" }} />
                  <strong>Display {selected.id}: {selected.name}</strong>
                  <span style={{ color: "var(--text-secondary)", fontVariantNumeric: "tabular-nums" }}>
                    · {selected.width} × {selected.height} · {selected.refresh_hz} Hz
                    {selected.primary ? " · Primary" : ""}
                    {selected.is_virtual ? " · Virtual" : ""}
                  </span>
                </div>
              </div>
            ) : null}
          </div>
        </>
      )}

      {/* Keep legacy inline mirror/camera sections ONLY when explicitly routed via focusSection */}
      {focusSection === "mirror" && (
        <div ref={mirrorRef}>
          <ScreenMirrorPanel
            peers={peers}
            sessions={sessions}
            request={requestMirror}
            packets={takePackets}
            stop={stopSession}
            sendInput={sendInput}
          />
        </div>
      )}

      {focusSection === "camera" && (
        <div ref={cameraRef}>
          <ScreenMirrorPanel
            peers={peers}
            sessions={sessions}
            request={requestCamera}
            packets={takePackets}
            stop={stopSession}
            mode="camera"
          />
        </div>
      )}
    </div>
  );
}
