import { useCallback, useEffect, useRef, useState } from "react";
import {
  Bell,
  Camera,
  Clipboard,
  FolderSync,
  Headphones,
  Home,
  Image as ImageIcon,
  Monitor,
  MonitorPlay,
  Phone,
  Search,
  Send,
  Settings,
  Smartphone,
  Upload,
  Workflow,
} from "lucide-react";
import { useUnifyAgent, type AuditEvent } from "./hooks/useUnifyAgent";
import {
  WINDOWS_ROUTES,
  resolveRoute,
  type PrimaryRouteId,
  type RouteId,
  type SettingsTabId,
} from "./routes/routes";
import { UnifyLogoMark } from "./components/ui/DeviceIcon";
import { StatusDot } from "./components/ui/Primitives";
import { OverviewView } from "./components/views/OverviewView";
import { DevicesView } from "./components/views/DevicesView";
import { SendFilesView } from "./components/views/SendFilesView";
import { FolderSyncView } from "./components/views/FolderSyncView";
import { GalleryPanel } from "./components/GalleryPanel";
import { DisplayLayoutView } from "./components/views/DisplayLayoutView";
import { ScreenMirrorView } from "./components/views/ScreenMirrorView";
import { CameraStudioView } from "./components/views/CameraStudioView";
import { ClipboardView, type ClipboardHistoryEntry } from "./components/views/ClipboardView";
import { NotificationsView } from "./components/views/NotificationsView";
import { CommunicationsPanel } from "./components/CommunicationsPanel";
import { InboxView } from "./components/views/InboxView";
import { MediaPlayerView } from "./components/views/MediaPlayerView";
import { ControlView } from "./components/views/ControlView";
import { AutomationView, ExtensionsView } from "./components/views/AutomationExtensionsView";
import {
  SettingsView,
  type SecurityStatus,
  type SystemComponentsStatus,
  type ThemeChoice,
} from "./components/views/SettingsView";
import { PairingRequestModal, RequestCenterDrawer } from "./components/views/RequestCenterDrawer";
import { SegmentedControl } from "./components/ui/Primitives";

interface NoteEntry {
  id: string;
  text: string;
  createdAt: string;
}

interface TauriInternals {
  invoke?: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
  transformCallback?: (cb: (event: unknown) => void, once?: boolean) => number;
}

function getTauriInternals(): TauriInternals | null {
  const win = window as unknown as { __TAURI_INTERNALS__?: TauriInternals };
  return win.__TAURI_INTERNALS__ ?? null;
}

async function invokeTauri<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const invoke = getTauriInternals()?.invoke;
  if (typeof invoke !== "function") {
    throw new Error("Unify desktop runtime unavailable");
  }
  return invoke<T>(cmd, args);
}

function extractDroppedPaths(payload: unknown): string[] {
  if (Array.isArray(payload)) {
    return payload.filter((p): p is string => typeof p === "string" && p.length > 0);
  }
  if (payload && typeof payload === "object" && "paths" in payload) {
    const raw = (payload as { paths?: unknown }).paths;
    if (Array.isArray(raw)) {
      return raw.filter((p): p is string => typeof p === "string" && p.length > 0);
    }
  }
  return [];
}

const NOTES_STORAGE_KEY = "unify.local.inbox.v1";
const THEME_STORAGE_KEY = "unify.theme.v1";
const CLIP_AUTO_KEY = "unify.clipboard.autosync.v1";
const CLIP_TARGET_KEY = "unify.clipboard.target.v1";
const CLIP_HISTORY_KEY = "unify.clipboard.history.v1";

const ROUTE_ICONS: Record<PrimaryRouteId, typeof Home> = {
  overview: Home,
  send: Send,
  gallery: ImageIcon,
  displays: Monitor,
  mirror: MonitorPlay,
  camera: Camera,
  sync: FolderSync,
  clipboard: Clipboard,
  notifications: Bell,
  comms: Phone,
  media_control: Headphones,
  automation: Workflow,
  devices: Smartphone,
  settings: Settings,
};

const QUICK_JUMP_TARGETS: Array<{ keywords: string; route: RouteId; label: string }> = [
  { keywords: "overview home dashboard", route: "overview", label: "Overview" },
  { keywords: "send files drop transfer", route: "send", label: "Send Files" },
  { keywords: "gallery photos videos albums", route: "gallery", label: "Gallery" },
  { keywords: "displays extend monitor layout", route: "displays", label: "Displays" },
  { keywords: "screen mirror phone", route: "mirror", label: "Screen Mirror" },
  { keywords: "camera mic microphone webcam audio", route: "camera", label: "Camera & Mic" },
  { keywords: "folder sync backup", route: "sync", label: "Folder Sync" },
  { keywords: "devices pair qr radar", route: "devices", label: "Devices" },
  { keywords: "clipboard copy paste", route: "clipboard", label: "Clipboard" },
  { keywords: "notifications alerts", route: "notifications", label: "Notifications" },
  { keywords: "calls contacts messages", route: "calls", label: "Calls & Contacts" },
  { keywords: "inbox notes links handoff", route: "inbox", label: "Inbox & Links" },
  { keywords: "media player volume", route: "media", label: "Media" },
  { keywords: "control touchpad keyboard stylus", route: "control", label: "Remote Control" },
  { keywords: "automation rules proximity lock", route: "automation", label: "Automation" },
  { keywords: "extensions plugins", route: "extensions", label: "Extensions" },
  { keywords: "settings drivers permissions appearance theme diagnostics", route: "settings", label: "Settings" },
];

export function App() {
  const agent = useUnifyAgent();
  const [activeId, setActiveId] = useState<PrimaryRouteId>("overview");
  const [settingsTab, setSettingsTab] = useState<SettingsTabId>("appearance");
  const [commsSub, setCommsSub] = useState<"calls" | "inbox">("calls");
  const [mediaSub, setMediaSub] = useState<"media" | "control">("media");
  const [autoSub, setAutoSub] = useState<"automation" | "extensions">("automation");
  const [selectedPeerId, setSelectedPeerId] = useState<string | null>(null);
  const [showAddModal, setShowAddModal] = useState(false);
  const [showRequests, setShowRequests] = useState(false);
  const [drawerError, setDrawerError] = useState<string | null>(null);
  const [searchQuery, setSearchQuery] = useState("");
  const [auditEvents, setAuditEvents] = useState<AuditEvent[]>([]);
  const [localIps, setLocalIps] = useState<string[]>([]);
  const [localBattery, setLocalBattery] = useState<{ percent: number; charging: boolean } | null>(null);
  const [systemComponents, setSystemComponents] = useState<SystemComponentsStatus | null>(null);
  const [securityStatus, setSecurityStatus] = useState<SecurityStatus | null>(null);
  const [receiveFolder, setReceiveFolder] = useState("");
  const [droppedPaths, setDroppedPaths] = useState<string[]>([]);
  const [isDraggingFiles, setIsDraggingFiles] = useState(false);

  // Auto-popup Pairing & Permission Modal state
  const [dismissedPairingIds, setDismissedPairingIds] = useState<Record<string, boolean>>({});
  const [acceptedPairingIds, setAcceptedPairingIds] = useState<Record<string, boolean>>({});
  const [dismissedMediaIds, setDismissedMediaIds] = useState<Record<string, boolean>>({});
  const [mediaModalError, setMediaModalError] = useState<string | null>(null);
  const [allowRecommended, setAllowRecommended] = useState(true);
  const [pairingModalError, setPairingModalError] = useState<string | null>(null);
  const pendingGrantRef = useRef<Map<string, { remotePeerId: string; allowRecommended: boolean }>>(new Map());

  const [clipAutoSync, setClipAutoSync] = useState(() => {
    try {
      const saved = localStorage.getItem(CLIP_AUTO_KEY);
      return saved === null ? true : saved === "true";
    } catch { return true; }
  });
  const [clipTarget, setClipTarget] = useState(() => {
    try { return localStorage.getItem(CLIP_TARGET_KEY) ?? ""; } catch { return ""; }
  });
  const [clipHistory, setClipHistory] = useState<ClipboardHistoryEntry[]>(() => {
    try {
      const saved = localStorage.getItem(CLIP_HISTORY_KEY);
      if (saved) return JSON.parse(saved) as ClipboardHistoryEntry[];
    } catch { /* ignore */ }
    return [];
  });
  const [clipAutoStatus, setClipAutoStatus] = useState("");
  const [clipAutoError, setClipAutoError] = useState("");
  const lastClipSeqRef = useRef<number | null>(null);
  const lastClipSentRef = useRef<string>("");
  const trustedPeersRef = useRef(agent.runtimeState?.trusted_peers ?? []);
  trustedPeersRef.current = agent.runtimeState?.trusted_peers ?? [];
  const clipTargetRef = useRef(clipTarget);
  clipTargetRef.current = clipTarget;
  const clipboardFnsRef = useRef({
    getClipboardSequence: agent.getClipboardSequence,
    readClipboardText: agent.readClipboardText,
    sendClipToPeer: agent.sendClipToPeer,
  });
  clipboardFnsRef.current = {
    getClipboardSequence: agent.getClipboardSequence,
    readClipboardText: agent.readClipboardText,
    sendClipToPeer: agent.sendClipToPeer,
  };

  const [theme, setTheme] = useState<ThemeChoice>(() => {
    try {
      const saved = localStorage.getItem(THEME_STORAGE_KEY);
      if (saved === "dark" || saved === "light" || saved === "system") return saved;
    } catch { /* ignore */ }
    return "dark";
  });

  const [notes, setNotes] = useState<NoteEntry[]>(() => {
    try {
      const saved = localStorage.getItem(NOTES_STORAGE_KEY);
      if (saved) return JSON.parse(saved) as NoteEntry[];
    } catch { /* ignore */ }
    return [];
  });

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", theme);
    try { localStorage.setItem(THEME_STORAGE_KEY, theme); } catch { /* ignore */ }
  }, [theme]);

  useEffect(() => {
    try { localStorage.setItem(NOTES_STORAGE_KEY, JSON.stringify(notes)); } catch { /* ignore */ }
  }, [notes]);

  useEffect(() => {
    try { localStorage.setItem(CLIP_AUTO_KEY, String(clipAutoSync)); } catch { /* ignore */ }
  }, [clipAutoSync]);

  useEffect(() => {
    try { localStorage.setItem(CLIP_TARGET_KEY, clipTarget); } catch { /* ignore */ }
  }, [clipTarget]);

  useEffect(() => {
    try { localStorage.setItem(CLIP_HISTORY_KEY, JSON.stringify(clipHistory)); } catch { /* ignore */ }
  }, [clipHistory]);

  // Listen to native Tauri 2 drag-and-drop events ("unify://drag-enter|drop|leave")
  useEffect(() => {
    if (!agent.isTauri) return;
    const internals = getTauriInternals();
    if (typeof internals?.invoke !== "function" || typeof internals?.transformCallback !== "function") {
      return;
    }
    let disposed = false;
    const unlisteners: Array<() => void> = [];

    const subscribe = async (eventName: string, handler: (payload: unknown) => void) => {
      try {
        const cbId = internals.transformCallback!((evt: unknown) => {
          const payload = evt && typeof evt === "object" && "payload" in evt
            ? (evt as { payload: unknown }).payload
            : evt;
          handler(payload);
        }, false);
        const unlistenId = await internals.invoke!<number>("plugin:event|listen", {
          event: eventName,
          target: { kind: "Any" },
          handler: cbId,
        });
        if (disposed) {
          void internals.invoke!("plugin:event|unlisten", { event: eventName, eventId: unlistenId }).catch(() => {});
          return;
        }
        unlisteners.push(() => {
          void internals.invoke!("plugin:event|unlisten", { event: eventName, eventId: unlistenId }).catch(() => {});
        });
      } catch {
        // Event plugin not enabled or unsupported — fail silently.
      }
    };

    void subscribe("unify://drag-enter", () => setIsDraggingFiles(true));
    void subscribe("unify://drag-leave", () => setIsDraggingFiles(false));
    void subscribe("unify://drag-drop", payload => {
      setIsDraggingFiles(false);
      const paths = extractDroppedPaths(payload);
      if (paths.length > 0) {
        setDroppedPaths(prev => Array.from(new Set([...prev, ...paths])));
        setActiveId("send");
      }
    });

    return () => {
      disposed = true;
      for (const fn of unlisteners) fn();
    };
  }, [agent.isTauri]);

  // App-level Win32 clipboard auto-sync
  useEffect(() => {
    const paused = agent.runtimeState?.clipboard_paused ?? false;
    if (!agent.isTauri || !clipAutoSync || paused) {
      lastClipSeqRef.current = null;
      return;
    }
    let cancelled = false;
    let inFlight = false;
    const poll = async () => {
      if (cancelled || inFlight || document.hidden) return;
      const peers = trustedPeersRef.current;
      const targetId = clipTargetRef.current;
      const peer = peers.find(p => p.peer_id === targetId) ?? peers.find(p => p.online);
      if (!peer?.online) {
        lastClipSeqRef.current = null;
        return;
      }
      inFlight = true;
      try {
        const seq = await clipboardFnsRef.current.getClipboardSequence();
        if (cancelled || seq === null) return;
        if (lastClipSeqRef.current === null) {
          lastClipSeqRef.current = seq;
          return;
        }
        if (seq === lastClipSeqRef.current) return;
        lastClipSeqRef.current = seq;
        const text = (await clipboardFnsRef.current.readClipboardText())?.trim();
        if (!text || text === lastClipSentRef.current) return;
        if (/^\d{6,8}$/.test(text)) {
          setClipAutoError("Auto-sync skipped a numeric verification code for privacy.");
          return;
        }
        lastClipSentRef.current = text;
        await clipboardFnsRef.current.sendClipToPeer(peer.peer_id, text);
        setClipAutoError("");
        setClipAutoStatus(`Auto-synced clipboard to ${peer.name}.`);
        setClipHistory(h => [{ text, target: `${peer.name} (auto)`, at: new Date().toLocaleTimeString() }, ...h].slice(0, 40));
      } catch (e) {
        if (!cancelled) setClipAutoError(e instanceof Error ? e.message : String(e));
      } finally {
        inFlight = false;
      }
    };
    const onVisibility = () => {
      if (!document.hidden) void poll();
    };
    document.addEventListener("visibilitychange", onVisibility);
    void poll();
    const timer = window.setInterval(() => void poll(), 900);
    return () => {
      cancelled = true;
      document.removeEventListener("visibilitychange", onVisibility);
      window.clearInterval(timer);
    };
  }, [agent.isTauri, agent.runtimeState?.clipboard_paused, clipAutoSync]);

  // One-shot cached system components, security status, and receive folder fetch
  useEffect(() => {
    if (!agent.isTauri) return;
    agent.checkSystemComponents().then(setSystemComponents).catch(() => {});
    agent.getSecurityStatus().then(setSecurityStatus).catch(() => {});
    invokeTauri<string>("get_receive_folder").then(setReceiveFolder).catch(() => {});
    const t = window.setTimeout(() => {
      agent.checkSystemComponents().then(setSystemComponents).catch(() => {});
    }, 3500);
    return () => window.clearTimeout(t);
  }, [agent.isTauri]);

  useEffect(() => {
    if (!agent.isTauri) return;
    let cancelled = false;
    let inFlight = false;
    const poll = async () => {
      if (cancelled || inFlight || document.hidden) return;
      inFlight = true;
      try {
        const [rows, evts, ips, h] = await Promise.allSettled([
          agent.listNotes(),
          agent.listAuditEvents(),
          agent.listLocalInterfaces(),
          agent.getLocalHealth(),
        ]);
        if (cancelled) return;
        if (rows.status === "fulfilled" && rows.value) {
          setNotes(rows.value.map(r => ({
            id: r.id,
            text: r.text,
            createdAt: new Date(r.created_at_ms).toLocaleTimeString(),
          })));
        }
        if (evts.status === "fulfilled" && evts.value) setAuditEvents(evts.value);
        if (ips.status === "fulfilled" && ips.value) setLocalIps(ips.value);
        if (h.status === "fulfilled" && h.value && h.value.available && h.value.battery_percent != null) {
          setLocalBattery({ percent: h.value.battery_percent, charging: Boolean(h.value.charging) });
        }
      } finally {
        inFlight = false;
      }
    };
    void poll();
    const timer = window.setInterval(() => void poll(), 8000);
    return () => { cancelled = true; window.clearInterval(timer); };
  }, [agent.isTauri]);

  const runtime = agent.runtimeState;
  const trusted = runtime?.trusted_peers ?? [];
  const onlineCount = trusted.filter(p => p.online).length;
  const pendingPairings = runtime?.pending_pairings ?? [];

  const grantRecommendedForPeer = useCallback(async (peerIdHex: string) => {
    await invokeTauri("grant_recommended_permissions", { peerIdHex });
    await agent.refreshRuntime();
  }, [agent]);

  // Auto-apply recommended permissions as soon as a tracked pairing finishes and becomes trusted
  useEffect(() => {
    const activePairingIds = new Set(pendingPairings.map(p => p.request_id));
    setDismissedPairingIds(prev => {
      let changed = false;
      const next: Record<string, boolean> = {};
      for (const [id, v] of Object.entries(prev)) {
        if (activePairingIds.has(id)) next[id] = v;
        else changed = true;
      }
      return changed ? next : prev;
    });
    setAcceptedPairingIds(prev => {
      let changed = false;
      const next: Record<string, boolean> = {};
      for (const [id, v] of Object.entries(prev)) {
        if (activePairingIds.has(id)) next[id] = v;
        else changed = true;
      }
      return changed ? next : prev;
    });

    if (pendingGrantRef.current.size === 0) return;
    for (const [reqId, intent] of Array.from(pendingGrantRef.current.entries())) {
      const stillPending = activePairingIds.has(reqId);
      const trustedMatch = trusted.find(p => p.peer_id === intent.remotePeerId);
      if (!stillPending && trustedMatch) {
        pendingGrantRef.current.delete(reqId);
        if (intent.allowRecommended) {
          void grantRecommendedForPeer(trustedMatch.peer_id).catch(() => {});
        }
      } else if (!stillPending && !trustedMatch) {
        // Pairing rejected or expired before becoming trusted.
        pendingGrantRef.current.delete(reqId);
      }
    }
  }, [pendingPairings, trusted, grantRecommendedForPeer]);

  const activeAutoPairing =
    pendingPairings.find(p => !dismissedPairingIds[p.request_id]) ?? null;

  const handleAcceptPairing = async (reqId: string, grantRec = allowRecommended) => {
    setPairingModalError(null);
    setDrawerError(null);
    const req = pendingPairings.find(p => p.request_id === reqId);
    if (req) {
      pendingGrantRef.current.set(reqId, {
        remotePeerId: req.remote_peer_id,
        allowRecommended: grantRec,
      });
    }
    setAcceptedPairingIds(prev => ({ ...prev, [reqId]: true }));
    try {
      await agent.acceptPairing(reqId);
      if (grantRec && req) {
        // Attempt immediately in case pairing completed synchronously
        await grantRecommendedForPeer(req.remote_peer_id).catch(() => {});
      }
    } catch (err) {
      pendingGrantRef.current.delete(reqId);
      setAcceptedPairingIds(prev => {
        const next = { ...prev };
        delete next[reqId];
        return next;
      });
      const msg = err instanceof Error ? err.message : String(err);
      setPairingModalError(msg);
      setDrawerError(msg);
    }
  };

  const handleRejectPairing = async (reqId: string) => {
    setPairingModalError(null);
    setDrawerError(null);
    pendingGrantRef.current.delete(reqId);
    try {
      await agent.rejectPairing(reqId);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setPairingModalError(msg);
      setDrawerError(msg);
    }
  };

  const pendingCount =
    pendingPairings.length +
    (runtime?.pending_handoffs.length ?? 0) +
    ((runtime?.media_sessions ?? []).filter(s => s.direction === "source" && s.state === "pending" && !s.initiated_locally).length);

  const current = WINDOWS_ROUTES.find(r => r.id === activeId) ?? WINDOWS_ROUTES[0];
  const primaryRoutes = WINDOWS_ROUTES.filter(r => r.section === "primary");
  const continuityRoutes = WINDOWS_ROUTES.filter(r => r.section === "continuity");

  const handleNavigate = (route: RouteId, focusHint?: string) => {
    const resolved = resolveRoute(route, focusHint);
    setActiveId(resolved.route);
    if (resolved.route !== "devices") {
      setSelectedPeerId(null);
    }
    if (resolved.settingsTab) {
      setSettingsTab(resolved.settingsTab);
    }
    if (resolved.route === "comms") {
      if (resolved.focus === "inbox") setCommsSub("inbox");
      if (resolved.focus === "calls") setCommsSub("calls");
    }
    if (resolved.route === "media_control") {
      if (resolved.focus === "control") setMediaSub("control");
      if (resolved.focus === "media" || resolved.focus === "player") setMediaSub("media");
    }
    if (resolved.route === "automation") {
      if (resolved.focus === "extensions") setAutoSub("extensions");
      if (resolved.focus === "automation") setAutoSub("automation");
    }
  };

  const handleSelectDevice = (peerId: string) => {
    setSelectedPeerId(peerId);
    setActiveId("devices");
  };

  const handleAddDevice = () => {
    setSelectedPeerId(null);
    setActiveId("devices");
    setShowAddModal(true);
  };

  const handleAddNote = async (text: string) => {
    const id = (await agent.saveNote(text)) ?? crypto.randomUUID();
    setNotes(prev => [{ id, text, createdAt: new Date().toLocaleTimeString() }, ...prev]);
  };

  const handleDeleteNote = async (id: string) => {
    setNotes(prev => prev.filter(n => n.id !== id));
    if (agent.isTauri) await agent.deleteNote(id).catch(() => {});
  };

  const handleSendPaths = async (peerId: string, paths: string[]): Promise<{ sent: number; errors: string[] }> => {
    try {
      const res = await invokeTauri<{ sent?: number; errors?: string[] } | string>("send_files_to_peer", {
        peerIdHex: peerId,
        paths,
      });
      await agent.refreshRuntime();
      if (typeof res === "string") return { sent: paths.length, errors: [] };
      return {
        sent: Number(res?.sent ?? paths.length),
        errors: Array.isArray(res?.errors) ? res.errors : [],
      };
    } catch (err) {
      return {
        sent: 0,
        errors: [err instanceof Error ? err.message : String(err)],
      };
    }
  };

  const handleChooseReceiveFolder = async () => {
    try {
      const next = await invokeTauri<string | null>("choose_receive_folder");
      if (next) setReceiveFolder(next);
    } catch { /* ignore */ }
  };

  const handleCancelTransfer = async (transferId: string) => {
    await invokeTauri("cancel_file_transfer", { transferId });
    await agent.refreshRuntime();
  };

  const handleRegisterVirtualCamera = async (): Promise<string> => {
    const res = await invokeTauri<string | null>("register_virtual_camera");
    return typeof res === "string" && res.trim()
      ? res
      : "Unify Virtual Camera registered.";
  };

  const statusMode = runtime?.mode ?? "available";
  const statusLabel =
    statusMode === "available"
      ? "Ecosystem online"
      : statusMode === "paused"
        ? "Ecosystem paused"
        : "Ecosystem offline";

  const showGenericHeader = activeId !== "overview" && activeId !== "devices";

  return (
    <div className="app-frame">
      <div className="app-body">
        {/* Clean 7-Destination Sidebar */}
        <nav className="sidebar" aria-label="Primary navigation">
          <div className="sidebar-brand">
            <span className="brand-mark"><UnifyLogoMark size={22} /></span>
            <span className="brand-wordmark">unify.</span>
          </div>

          <div className="sidebar-scroll">
            <div className="nav-section">
              <div className="nav-section-label">Core</div>
              {primaryRoutes.map(route => {
                const Icon = ROUTE_ICONS[route.id];
                return (
                  <button
                    key={route.id}
                    type="button"
                    className={`nav-item ${activeId === route.id ? "active" : ""}`}
                    aria-current={activeId === route.id ? "page" : undefined}
                    onClick={() => handleNavigate(route.id)}
                  >
                    <Icon size={16} strokeWidth={1.85} />
                    <span>{route.label}</span>
                  </button>
                );
              })}
            </div>

            <div className="nav-section">
              <div className="nav-section-label">Continuity</div>
              {continuityRoutes.map(route => {
                const Icon = ROUTE_ICONS[route.id];
                const badgeCount =
                  route.id === "notifications"
                    ? (() => {
                        let dismissed: Record<string, boolean> = {};
                        try {
                          const raw = localStorage.getItem("unify.notifications.dismissed_ids.v1");
                          if (raw) dismissed = JSON.parse(raw);
                        } catch { /* ignore */ }
                        return (runtime?.forwarded_notifications ?? []).filter(n => !dismissed[n.notification_id]).length;
                      })()
                    : route.id === "comms"
                      ? (runtime?.pending_handoffs.length ?? 0)
                      : 0;
                return (
                  <button
                    key={route.id}
                    type="button"
                    className={`nav-item ${activeId === route.id ? "active" : ""}`}
                    aria-current={activeId === route.id ? "page" : undefined}
                    onClick={() => handleNavigate(route.id)}
                  >
                    <Icon size={16} strokeWidth={1.85} />
                    <span>{route.label}</span>
                    {badgeCount > 0 ? <span className="nav-badge">{badgeCount}</span> : null}
                  </button>
                );
              })}
            </div>
          </div>

          <div className="sidebar-footer">
            <button
              type="button"
              className={`sidebar-peer-pill ${activeId === "devices" ? "active" : ""}`}
              onClick={() => handleNavigate("devices")}
              aria-current={activeId === "devices" ? "page" : undefined}
            >
              <StatusDot tone={onlineCount > 0 ? "online" : "offline"} />
              <span style={{ flex: 1, textAlign: "left" }}>Devices</span>
              <span style={{ fontSize: 11, color: "var(--text-muted)", fontVariantNumeric: "tabular-nums" }}>
                {onlineCount}/{trusted.length}
              </span>
            </button>
            <button
              type="button"
              className={`nav-item ${activeId === "settings" ? "active" : ""}`}
              aria-current={activeId === "settings" ? "page" : undefined}
              onClick={() => handleNavigate("settings")}
            >
              <Settings size={16} strokeWidth={1.85} />
              <span>Settings</span>
            </button>
          </div>
        </nav>

        {/* Main Workspace Column */}
        <div className="workspace-column">
          <header className="topbar">
            <div className="topbar-search">
              <Search size={14} />
              <input
                aria-label="Jump to view"
                placeholder="Jump to feature or setting…"
                value={searchQuery}
                onChange={e => setSearchQuery(e.target.value)}
                onKeyDown={e => {
                  if (e.key === "Enter" && searchQuery.trim()) {
                    const q = searchQuery.trim().toLowerCase();
                    const match = QUICK_JUMP_TARGETS.find(
                      t => t.label.toLowerCase().includes(q) || t.keywords.includes(q),
                    );
                    if (match) {
                      handleNavigate(match.route);
                      setSearchQuery("");
                    }
                  }
                }}
              />
            </div>

            <div className="topbar-actions">
              <button
                type="button"
                className="btn-icon"
                aria-label={`Incoming requests${pendingCount ? ` (${pendingCount})` : ""}`}
                onClick={() => setShowRequests(true)}
              >
                <Bell size={17} />
                {pendingCount > 0 ? <span className="dot-badge" /> : null}
              </button>
            </div>
          </header>

          <main className="main-scroll">
            {showGenericHeader ? (
              <div className="main-container">
                <div className="page-header">
                  <div>
                    <h1 className="page-title">{current.label}</h1>
                    <p className="page-subtitle">{current.description}</p>
                  </div>
                </div>
                {renderContent()}
              </div>
            ) : (
              renderContent()
            )}
          </main>
        </div>
      </div>

      {/* Bottom Status Bar */}
      <footer className="statusbar">
        <div className="statusbar-group">
          <StatusDot tone={statusMode === "available" ? "online" : statusMode === "paused" ? "warn" : "offline"} />
          <span>{statusLabel}</span>
        </div>
        <div className="statusbar-group" style={{ color: "var(--text-muted)" }}>
          <span>Local network · Encrypted</span>
        </div>
      </footer>

      {/* Global Native Drag & Drop Overlay */}
      {isDraggingFiles && (
        <div className="global-drop-overlay" aria-live="polite">
          <Upload size={34} style={{ color: "var(--accent)" }} />
          <span>Drop files to send</span>
          <span style={{ fontSize: 13, fontWeight: 400, color: "var(--text-secondary)" }}>
            Opens Send Files with your items queued
          </span>
        </div>
      )}

      {/* Floating Live File Transfer Progress Card */}
      {(() => {
        const liveTransfers = (runtime?.transfers ?? []).filter(
          t => t.state === "transferring" || t.state === "awaiting" || t.state === "pending" || t.state === "in_progress",
        );
        if (liveTransfers.length === 0) return null;
        return (
          <div
            aria-live="polite"
            style={{
              position: "fixed",
              right: 20,
              bottom: 52,
              width: 320,
              zIndex: 85,
              display: "flex",
              flexDirection: "column",
              gap: 8,
              padding: 12,
              borderRadius: 14,
              background: "var(--surface-elevated)",
              border: "1px solid var(--border)",
              boxShadow: "0 16px 40px rgba(0,0,0,0.45)",
            }}
          >
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", fontSize: 12, fontWeight: 600 }}>
              <span>{liveTransfers.length === 1 ? "File transfer" : `${liveTransfers.length} active transfers`}</span>
              <button
                type="button"
                className="btn btn-sm btn-ghost"
                style={{ padding: "2px 6px", fontSize: 11.5 }}
                onClick={() => setActiveId("send")}
              >
                View all
              </button>
            </div>
            {liveTransfers.slice(0, 3).map(t => {
              const pct = t.total_bytes > 0 ? Math.min(100, Math.round((t.committed_bytes / t.total_bytes) * 100)) : 0;
              return (
                <div key={t.transfer_id} style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                  <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8, fontSize: 12.5 }}>
                    <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", fontWeight: 500 }}>
                      {t.file_name}
                    </span>
                    <span style={{ color: "var(--text-muted)", fontVariantNumeric: "tabular-nums", flexShrink: 0 }}>
                      {pct}%
                    </span>
                  </div>
                  <div style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
                    {t.direction === "inbound" || t.direction === "receive" ? "Receiving from" : "Sending to"} {t.peer_name}
                  </div>
                  <div style={{ height: 3, borderRadius: 99, background: "var(--border)", overflow: "hidden" }}>
                    <div style={{ height: "100%", width: `${pct}%`, background: "var(--accent)", transition: "width 180ms ease" }} />
                  </div>
                </div>
              );
            })}
          </div>
        );
      })()}

      {/* Auto-Popup Centered Pairing & Permission Modal */}
      <PairingRequestModal
        pairing={activeAutoPairing}
        accepted={activeAutoPairing ? Boolean(acceptedPairingIds[activeAutoPairing.request_id]) : false}
        allowRecommended={allowRecommended}
        error={pairingModalError}
        onAllowRecommendedChange={setAllowRecommended}
        onAccept={(id, grantRec) => void handleAcceptPairing(id, grantRec)}
        onReject={id => void handleRejectPairing(id)}
        onDismiss={id => {
          setPairingModalError(null);
          setDismissedPairingIds(prev => ({ ...prev, [id]: true }));
        }}
      />

      {/* Auto-Popup Incoming Extended Display / PC Audio Approval Modal */}
      {(() => {
        const req = activeAutoPairing
          ? null
          : (runtime?.media_sessions ?? []).find(
              s =>
                s.direction === "source" &&
                s.state === "pending" &&
                !s.initiated_locally &&
                (s.kind === "windows_display" || s.kind === "windows_audio") &&
                !dismissedMediaIds[s.session_id],
            ) ?? null;
        if (!req) return null;
        const peerName =
          runtime?.trusted_peers.find(p => p.peer_id === req.peer_id)?.name ?? "Paired device";
        const isDisplay = req.kind === "windows_display";
        return (
          <div
            role="dialog"
            aria-modal="true"
            aria-label={isDisplay ? "Extended display request" : "Audio stream request"}
            style={{
              position: "fixed",
              inset: 0,
              zIndex: 90,
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              background: "rgba(0,0,0,0.62)",
              backdropFilter: "blur(6px)",
              padding: 20,
            }}
          >
            <div
              className="card"
              style={{
                width: "100%",
                maxWidth: 440,
                background: "var(--surface, #141417)",
                border: "1px solid var(--border-subtle, #27272a)",
                borderRadius: 16,
                padding: 22,
                display: "flex",
                flexDirection: "column",
                gap: 14,
                boxShadow: "0 24px 64px rgba(0,0,0,0.6)",
              }}
            >
              <div>
                <h3 className="section-heading" style={{ marginBottom: 6 }}>
                  {isDisplay ? "Extend display to device?" : "Share PC audio to device?"}
                </h3>
                <p className="page-subtitle" style={{ fontSize: 13.5, lineHeight: 1.5 }}>
                  <strong>{peerName}</strong>{" "}
                  {isDisplay
                    ? `is requesting a ${req.width || 1920}×${req.height || 1080} · ${req.fps || 60} FPS extended monitor.`
                    : "wants to listen to this PC's audio over your local Wi-Fi."}
                </p>
              </div>
              {mediaModalError && (
                <div className="alert error" style={{ fontSize: 12.5 }}>{mediaModalError}</div>
              )}
              <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", flexWrap: "wrap" }}>
                <button
                  type="button"
                  className="btn"
                  onClick={() => {
                    setMediaModalError(null);
                    setDismissedMediaIds(prev => ({ ...prev, [req.session_id]: true }));
                  }}
                >
                  Not now
                </button>
                <button
                  type="button"
                  className="btn btn-danger"
                  onClick={() => {
                    setMediaModalError(null);
                    setDismissedMediaIds(prev => ({ ...prev, [req.session_id]: true }));
                    void agent.stopMediaSession(req.session_id).catch(() => {});
                  }}
                >
                  Decline
                </button>
                <button
                  type="button"
                  className="btn btn-primary"
                  style={{ background: "var(--accent, #3B82F6)", borderColor: "var(--accent, #3B82F6)", color: "#fff" }}
                  onClick={() => {
                    setMediaModalError(null);
                    setDismissedMediaIds(prev => ({ ...prev, [req.session_id]: true }));
                    if (isDisplay) {
                      setActiveId("displays");
                      void agent
                        .approveWindowsDisplay(
                          req.session_id,
                          req.width || 1920,
                          req.height || 1080,
                          req.fps || 60,
                          req.bitrate_kbps || 6000,
                        )
                        .catch(err => setMediaModalError(err instanceof Error ? err.message : String(err)));
                    } else {
                      void agent
                        .approveWindowsAudio(req.session_id)
                        .catch(err => setMediaModalError(err instanceof Error ? err.message : String(err)));
                    }
                  }}
                >
                  {isDisplay ? "Accept & Extend" : "Share Audio"}
                </button>
              </div>
            </div>
          </div>
        );
      })()}

      <RequestCenterDrawer
        open={showRequests}
        runtime={runtime}
        error={drawerError}
        onClearError={() => setDrawerError(null)}
        onClose={() => { setShowRequests(false); setDrawerError(null); }}
        onAcceptPairing={(id, grantRec) => void handleAcceptPairing(id, grantRec ?? true)}
        onRejectPairing={id => void handleRejectPairing(id)}
        onResolveHandoff={(id, open) => {
          setDrawerError(null);
          void agent.resolveHandoff(id, open).catch(err => setDrawerError(err instanceof Error ? err.message : String(err)));
        }}
        onApproveAudio={id => {
          setDrawerError(null);
          void agent.approveWindowsAudio(id).catch(err => setDrawerError(err instanceof Error ? err.message : String(err)));
        }}
        onApproveDisplay={id => {
          const sess = runtime?.media_sessions?.find(s => s.session_id === id);
          if (!sess) return;
          setDrawerError(null);
          void agent
            .approveWindowsDisplay(id, sess.width || 1920, sess.height || 1080, sess.fps || 60, sess.bitrate_kbps || 6000)
            .catch(err => setDrawerError(err instanceof Error ? err.message : String(err)));
        }}
        onStopMedia={id => {
          setDrawerError(null);
          void agent.stopMediaSession(id).catch(err => setDrawerError(err instanceof Error ? err.message : String(err)));
        }}
      />
    </div>
  );

  function renderDevicesView(embedded = false) {
    return (
      <DevicesView
        runtime={runtime}
        selectedPeerId={selectedPeerId}
        onSelectPeer={setSelectedPeerId}
        onNavigate={handleNavigate}
        getQrBootstrap={agent.getQrBootstrap}
        getConnectionDetails={agent.getConnectionDetails}
        restartListener={agent.restartListener}
        diagnoseEndpoint={agent.diagnoseEndpoint}
        onRequestPairing={async (host, port) => {
          await agent.requestPairing(host, port);
        }}
        onAcceptPairing={async reqId => {
          await handleAcceptPairing(reqId, true);
        }}
        onRejectPairing={async reqId => {
          await handleRejectPairing(reqId);
        }}
        onSetPermission={agent.setNativePermission}
        onGrantRecommended={grantRecommendedForPeer}
        onRefreshRuntime={agent.refreshRuntime}
        onRing={async (peerId, start) => { await agent.sendRingToPeer(peerId, start); }}
        onPublishHealth={async peerId => { await agent.publishHealth(peerId); }}
        onSendNote={async (peerId, body) => { await agent.sendNoteToPeer(peerId, body); }}
        onRequestMirror={async peerId => { await agent.requestScreenMirror(peerId, 1280, 720, 20, 2000); }}
        onRequestMic={async peerId => { await agent.requestWirelessMicrophone(peerId); }}
        onRevoke={async peerId => { await agent.revokePeer(peerId); }}
        showAddModal={showAddModal}
        onSetShowAddModal={setShowAddModal}
        embedded={embedded}
      />
    );
  }

  function renderContent() {
    switch (activeId) {
      case "overview":
        return (
          <OverviewView
            runtime={runtime}
            localBattery={localBattery}
            onNavigate={handleNavigate}
            onSelectDevice={handleSelectDevice}
            onAddDevice={handleAddDevice}
            onStopSession={id => void agent.stopMediaSession(id)}
          />
        );
      case "send":
        return (
          <SendFilesView
            peers={trusted}
            transfers={runtime?.transfers ?? []}
            receiveFolder={receiveFolder}
            droppedPaths={droppedPaths}
            onClearDroppedPaths={() => setDroppedPaths([])}
            onSendPaths={handleSendPaths}
            onPickAndSend={agent.pickAndSendFiles}
            onCancelTransfer={handleCancelTransfer}
            onOpenFolder={async () => { await agent.openReceivedFolder(); }}
            onChooseReceiveFolder={handleChooseReceiveFolder}
          />
        );
      case "gallery":
        return (
          <GalleryPanel
            peers={trusted}
            browse={agent.browseGallery}
            download={agent.downloadGalleryItem}
          />
        );
      case "displays":
        return (
          <DisplayLayoutView
            peers={trusted}
            sessions={runtime?.media_sessions ?? []}
            focusSection="extend"
            getDisplayStatus={agent.getVirtualDisplayStatus}
            startExtendedDisplay={agent.startExtendedDisplay}
            stopExtendedDisplay={agent.stopExtendedDisplay}
            requestMirror={agent.requestScreenMirror}
            requestCamera={agent.requestContinuityCamera}
            takePackets={agent.takeScreenPackets}
            stopSession={agent.stopMediaSession}
            sendInput={agent.sendInputToPeer}
          />
        );
      case "mirror":
        return (
          <ScreenMirrorView
            peers={trusted}
            sessions={runtime?.media_sessions ?? []}
            request={agent.requestScreenMirror}
            packets={agent.takeScreenPackets}
            stop={agent.stopMediaSession}
            sendInput={agent.sendInputToPeer}
          />
        );
      case "camera":
        return (
          <CameraStudioView
            peers={trusted}
            sessions={runtime?.media_sessions ?? []}
            requestCamera={agent.requestContinuityCamera}
            requestMic={agent.requestWirelessMicrophone}
            packets={agent.takeScreenPackets}
            stop={agent.stopMediaSession}
          />
        );
      case "sync":
        return (
          <FolderSyncView
            peers={trusted}
            onChooseSyncFolder={async () => (await agent.chooseSyncFolder(false)) ?? ""}
            onChoosePeerSyncDest={async peerId => {
              await agent.choosePeerSyncDestination(peerId);
              await agent.refreshRuntime();
              return "";
            }}
            onClearPeerSyncDest={agent.clearPeerSyncDestination}
            onSyncFolderToPeer={agent.syncFolderToPeer}
            onRunOneWaySync={agent.runOneWaySync}
          />
        );
      case "clipboard":
        return (
          <ClipboardView
            runtime={runtime}
            autoSync={clipAutoSync}
            onAutoSyncChange={setClipAutoSync}
            target={clipTarget}
            onTargetChange={setClipTarget}
            history={clipHistory}
            onRecordHistory={entry => setClipHistory(h => [entry, ...h].slice(0, 40))}
            autoStatus={clipAutoStatus}
            autoError={clipAutoError}
            onSetPaused={agent.setClipboardPaused}
            onReadLocal={agent.readClipboardText}
            onApplyLocal={agent.applyClipboardText}
            onSendToPeer={agent.sendClipToPeer}
            onOpenDevicePermissions={handleSelectDevice}
          />
        );
      case "notifications":
        return <NotificationsView runtime={runtime} />;
      case "comms":
        return (
          <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
            <div>
              <SegmentedControl
                ariaLabel="Calls and Inbox"
                value={commsSub}
                onChange={setCommsSub}
                options={[
                  { value: "calls", label: "Calls & Contacts" },
                  { value: "inbox", label: "Inbox & Links", badge: runtime?.pending_handoffs.length ?? 0 },
                ]}
              />
            </div>
            {commsSub === "calls" ? (
              <CommunicationsPanel
                peers={trusted}
                browse={agent.browseContacts}
                offer={agent.offerCommunication}
              />
            ) : (
              <InboxView
                runtime={runtime}
                notes={notes}
                onAddNote={handleAddNote}
                onDeleteNote={handleDeleteNote}
                onSendNoteToPeer={agent.sendNoteToPeer}
                onSendHandoff={agent.sendHandoffToPeer}
                onResolveHandoff={agent.resolveHandoff}
              />
            )}
          </div>
        );
      case "media_control":
        return (
          <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
            <div>
              <SegmentedControl
                ariaLabel="Media and Remote Control"
                value={mediaSub}
                onChange={setMediaSub}
                options={[
                  { value: "media", label: "Media & Audio" },
                  { value: "control", label: "Remote Control" },
                ]}
              />
            </div>
            {mediaSub === "media" ? (
              <MediaPlayerView
                peers={trusted}
                sessions={runtime?.media_sessions ?? []}
                onLocalCommand={agent.sendMediaKey}
                onRemoteCommand={agent.sendMediaToPeer}
                requestMic={agent.requestWirelessMicrophone}
                approveAudio={agent.approveWindowsAudio}
                takePackets={agent.takeScreenPackets}
                stopSession={agent.stopMediaSession}
              />
            ) : (
              <ControlView
                peers={trusted}
                getLeaseStatus={agent.getInputLeaseStatus}
                grantLease={agent.grantInputLease}
                revokeLease={agent.revokeInputLease}
                setPressureCurve={agent.setStylusPressureCurve}
                sendInput={agent.sendInputToPeer}
                onOpenDevicePermissions={handleSelectDevice}
              />
            )}
          </div>
        );
      case "automation":
        return (
          <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
            <div>
              <SegmentedControl
                ariaLabel="Automation and Extensions"
                value={autoSub}
                onChange={setAutoSub}
                options={[
                  { value: "automation", label: "Automation" },
                  { value: "extensions", label: "Extensions" },
                ]}
              />
            </div>
            {autoSub === "automation" ? (
              <AutomationView
                peers={trusted}
                getAutomationState={agent.getAutomationState}
                toggleRule={agent.toggleAutomationRule}
                dryRunRule={agent.dryRunAutomationRule}
                configureProximity={agent.configureProximityLock}
              />
            ) : (
              <ExtensionsView
                listPlugins={agent.listPlugins}
                setPluginEnabled={agent.setPluginEnabled}
              />
            )}
          </div>
        );
      case "devices":
        return renderDevicesView(false);
      case "settings":
        return (
          <SettingsView
            theme={theme}
            onThemeChange={setTheme}
            activeTab={settingsTab}
            onTabChange={setSettingsTab}
            runtime={runtime}
            status={agent.status}
            securityStatus={securityStatus}
            localIps={localIps}
            auditEvents={auditEvents}
            systemComponents={systemComponents}
            onRefreshComponents={async () => {
              const next = await agent.refreshSystemComponents();
              if (next) setSystemComponents(next);
            }}
            onInstallComponent={agent.installSystemComponent}
            onUninstallComponent={agent.uninstallSystemComponent}
            onRegisterVirtualCamera={handleRegisterVirtualCamera}
            onSetAvailability={mode => void agent.setAvailability(mode)}
            onSetClipboardPaused={paused => void agent.setClipboardPaused(paused)}
          />
        );
    }
  }
}
