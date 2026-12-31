import { useEffect, useRef, useState } from "react";
import {
  Bell,
  Blocks,
  Clipboard,
  Folder,
  Headphones,
  Home,
  Image as ImageIcon,
  Inbox,
  Monitor,
  MousePointer,
  Phone,
  Search,
  Settings,
  Smartphone,
  Workflow,
} from "lucide-react";
import { useUnifyAgent, type AuditEvent } from "./hooks/useUnifyAgent";
import { WINDOWS_ROUTES, type RouteId } from "./routes/routes";
import { UnifyLogoMark } from "./components/ui/DeviceIcon";
import { OverviewView } from "./components/views/OverviewView";
import { DevicesView } from "./components/views/DevicesView";
import { FilesView } from "./components/views/FilesView";
import { GalleryPanel } from "./components/GalleryPanel";
import { ClipboardView, type ClipboardHistoryEntry } from "./components/views/ClipboardView";
import { NotificationsView } from "./components/views/NotificationsView";
import { CommunicationsPanel } from "./components/CommunicationsPanel";
import { InboxView } from "./components/views/InboxView";
import { DisplayLayoutView } from "./components/views/DisplayLayoutView";
import { MediaPlayerView } from "./components/views/MediaPlayerView";
import { ControlView } from "./components/views/ControlView";
import { AutomationView, ExtensionsView } from "./components/views/AutomationExtensionsView";
import { SettingsView, type SecurityStatus, type SystemComponentsStatus, type ThemeChoice } from "./components/views/SettingsView";
import { RequestCenterDrawer } from "./components/views/RequestCenterDrawer";

interface NoteEntry {
  id: string;
  text: string;
  createdAt: string;
}

const NOTES_STORAGE_KEY = "unify.local.inbox.v1";
const THEME_STORAGE_KEY = "unify.theme.v1";
const CLIP_AUTO_KEY = "unify.clipboard.autosync.v1";
const CLIP_TARGET_KEY = "unify.clipboard.target.v1";
const CLIP_HISTORY_KEY = "unify.clipboard.history.v1";

const ROUTE_ICONS: Record<RouteId, typeof Home> = {
  overview: Home,
  devices: Smartphone,
  files: Folder,
  gallery: ImageIcon,
  clipboard: Clipboard,
  notifications: Bell,
  calls: Phone,
  inbox: Inbox,
  displays: Monitor,
  media: Headphones,
  control: MousePointer,
  automation: Workflow,
  extensions: Blocks,
  settings: Settings,
};

export function App() {
  const agent = useUnifyAgent();
  const [activeId, setActiveId] = useState<RouteId>("overview");
  const [selectedPeerId, setSelectedPeerId] = useState<string | null>(null);
  const [showAddModal, setShowAddModal] = useState(false);
  const [showRequests, setShowRequests] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [auditEvents, setAuditEvents] = useState<AuditEvent[]>([]);
  const [localIps, setLocalIps] = useState<string[]>([]);
  const [localBattery, setLocalBattery] = useState<{ percent: number; charging: boolean } | null>(null);
  const [systemComponents, setSystemComponents] = useState<SystemComponentsStatus | null>(null);
  const [securityStatus, setSecurityStatus] = useState<SecurityStatus | null>(null);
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
  const [theme, setTheme] = useState<ThemeChoice>(() => {
    try {
      const saved = localStorage.getItem(THEME_STORAGE_KEY);
      if (saved === "dark" || saved === "light" || saved === "system") return saved;
    } catch {
      // ignore
    }
    return "dark";
  });

  const [notes, setNotes] = useState<NoteEntry[]>(() => {
    try {
      const saved = localStorage.getItem(NOTES_STORAGE_KEY);
      if (saved) return JSON.parse(saved) as NoteEntry[];
    } catch {
      // ignore
    }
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

  // App-level Win32 clipboard auto-sync: continues across all views and while minimized.
  useEffect(() => {
    const paused = agent.runtimeState?.clipboard_paused ?? false;
    const peers = agent.runtimeState?.trusted_peers ?? [];
    const peer = peers.find(p => p.peer_id === clipTarget) ?? peers.find(p => p.online);
    if (!agent.isTauri || !clipAutoSync || paused || !peer?.online) {
      lastClipSeqRef.current = null;
      return;
    }
    let cancelled = false;
    const poll = async () => {
      try {
        const seq = await agent.getClipboardSequence();
        if (cancelled || seq === null) return;
        if (lastClipSeqRef.current === null) {
          lastClipSeqRef.current = seq;
          return;
        }
        if (seq === lastClipSeqRef.current) return;
        lastClipSeqRef.current = seq;
        const text = (await agent.readClipboardText())?.trim();
        if (!text || text === lastClipSentRef.current) return;
        if (/^\d{6,8}$/.test(text)) {
          setClipAutoError("Auto-sync skipped a numeric verification code for privacy.");
          return;
        }
        lastClipSentRef.current = text;
        await agent.sendClipToPeer(peer.peer_id, text);
        setClipAutoError("");
        setClipAutoStatus(`Auto-synced clipboard to ${peer.name}.`);
        setClipHistory(h => [{ text, target: `${peer.name} (auto)`, at: new Date().toLocaleTimeString() }, ...h].slice(0, 40));
      } catch (e) {
        if (!cancelled) setClipAutoError(e instanceof Error ? e.message : String(e));
      }
    };
    void poll();
    const timer = window.setInterval(() => void poll(), 900);
    return () => { cancelled = true; window.clearInterval(timer); };
  }, [agent.isTauri, agent.runtimeState?.clipboard_paused, agent.runtimeState?.trusted_peers, clipAutoSync, clipTarget]);

  // One-shot cached system components fetch (never polled on a tight timer!)
  useEffect(() => {
    if (!agent.isTauri) return;
    agent.checkSystemComponents().then(setSystemComponents).catch(() => {});
    agent.getSecurityStatus().then(setSecurityStatus).catch(() => {});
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
  const pendingCount =
    (runtime?.pending_pairings.length ?? 0) +
    (runtime?.pending_handoffs.length ?? 0) +
    ((runtime?.media_sessions ?? []).filter(s => s.direction === "source" && s.state === "pending").length);

  const current = WINDOWS_ROUTES.find(r => r.id === activeId) ?? WINDOWS_ROUTES[0];
  const workspaceRoutes = WINDOWS_ROUTES.filter(r => r.section === "workspace");
  const continuityRoutes = WINDOWS_ROUTES.filter(r => r.section === "continuity");
  const footerRoutes = WINDOWS_ROUTES.filter(r => r.section === "footer");

  const handleNavigate = (route: RouteId) => {
    setActiveId(route);
    if (route !== "devices") setSelectedPeerId(null);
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

  const statusMode = runtime?.mode ?? "available";
  const statusLabel =
    statusMode === "available"
      ? "Ecosystem online"
      : statusMode === "paused"
        ? "Ecosystem paused"
        : "Ecosystem offline";

  const renderNavBtn = (route: typeof WINDOWS_ROUTES[number]) => {
    const Icon = ROUTE_ICONS[route.id];
    const badge = route.id === "notifications" ? (runtime?.forwarded_notifications.length ?? 0) : 0;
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
        {badge > 0 ? <span className="nav-badge">{badge}</span> : null}
      </button>
    );
  };

  const showGenericHeader = activeId !== "overview" && activeId !== "devices";

  return (
    <div className="app-frame">
      <div className="app-body">
        {/* Sidebar matching mockup */}
        <nav className="sidebar" aria-label="Primary navigation">
          <div className="sidebar-brand">
            <span className="brand-mark"><UnifyLogoMark size={24} /></span>
            <span className="brand-wordmark">unify.</span>
          </div>

          <div className="sidebar-scroll">
            <div className="nav-section">
              <div className="nav-section-label">Workspace</div>
              {workspaceRoutes.map(renderNavBtn)}
            </div>
            <div className="nav-section">
              <div className="nav-section-label">Continuity</div>
              {continuityRoutes.map(renderNavBtn)}
            </div>
          </div>

          <div className="sidebar-footer">
            {footerRoutes.map(renderNavBtn)}
          </div>
        </nav>

        {/* Main column */}
        <div className="workspace-column">
          <header className="topbar">
            <div className="topbar-search">
              <Search size={14} />
              <input
                aria-label="Jump to view"
                placeholder="Search devices or features…"
                value={searchQuery}
                onChange={e => setSearchQuery(e.target.value)}
                onKeyDown={e => {
                  if (e.key === "Enter" && searchQuery.trim()) {
                    const q = searchQuery.trim().toLowerCase();
                    const match = WINDOWS_ROUTES.find(r => r.label.toLowerCase().includes(q));
                    if (match) { handleNavigate(match.id); setSearchQuery(""); }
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

      {/* Bottom status bar matching mockup */}
      <footer className="statusbar">
        <div className="statusbar-group">
          <span className={`status-dot ${statusMode === "available" ? "online" : statusMode === "paused" ? "paused" : "offline"}`} />
          <span>{statusLabel}</span>
        </div>
        <div className="statusbar-group" style={{ color: "var(--text-muted)" }}>
          <span>Local network · Encrypted</span>
        </div>
      </footer>

      <RequestCenterDrawer
        open={showRequests}
        runtime={runtime}
        onClose={() => setShowRequests(false)}
        onAcceptPairing={id => void agent.acceptPairing(id)}
        onRejectPairing={id => void agent.rejectPairing(id)}
        onResolveHandoff={(id, open) => void agent.resolveHandoff(id, open)}
        onApproveAudio={id => void agent.approveWindowsAudio(id)}
        onApproveDisplay={id => {
          const sess = runtime?.media_sessions?.find(s => s.session_id === id);
          if (sess) void agent.approveWindowsDisplay(id, sess.width || 1920, sess.height || 1080, sess.fps || 60, sess.bitrate_kbps || 6000);
        }}
        onStopMedia={id => void agent.stopMediaSession(id)}
      />
    </div>
  );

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
      case "devices":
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
              const res = await agent.requestPairing(host, port);
              if (res) setShowRequests(true);
            }}
            onSetPermission={agent.setNativePermission}
            onRing={async (peerId, start) => { await agent.sendRingToPeer(peerId, start); }}
            onPublishHealth={async peerId => { await agent.publishHealth(peerId); }}
            onSendNote={async (peerId, body) => { await agent.sendNoteToPeer(peerId, body); }}
            onRequestMirror={async peerId => { await agent.requestScreenMirror(peerId, 1280, 720, 20, 2000); }}
            onRequestMic={async peerId => { await agent.requestWirelessMicrophone(peerId); }}
            onRevoke={async peerId => { await agent.revokePeer(peerId); }}
            showAddModal={showAddModal}
            onSetShowAddModal={setShowAddModal}
          />
        );
      case "files":
        return (
          <FilesView
            runtime={runtime}
            onPickAndSend={agent.pickAndSendFiles}
            onOpenReceivedFile={agent.openReceivedFile}
            onOpenReceivedFolder={agent.openReceivedFolder}
            chooseSyncFolder={agent.chooseSyncFolder}
            configureDestination={agent.choosePeerSyncDestination}
            clearDestination={agent.clearPeerSyncDestination}
            syncToPeer={agent.syncFolderToPeer}
            runLocalBackup={agent.runOneWaySync}
            onOpenDevicePermissions={handleSelectDevice}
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
      case "calls":
        return (
          <CommunicationsPanel
            peers={trusted}
            browse={agent.browseContacts}
            offer={agent.offerCommunication}
          />
        );
      case "inbox":
        return (
          <InboxView
            runtime={runtime}
            notes={notes}
            onAddNote={handleAddNote}
            onDeleteNote={handleDeleteNote}
            onSendNoteToPeer={agent.sendNoteToPeer}
            onSendHandoff={agent.sendHandoffToPeer}
            onResolveHandoff={agent.resolveHandoff}
          />
        );
      case "displays":
        return (
          <DisplayLayoutView
            peers={trusted}
            sessions={runtime?.media_sessions ?? []}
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
      case "media":
        return (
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
        );
      case "control":
        return (
          <ControlView
            peers={trusted}
            getLeaseStatus={agent.getInputLeaseStatus}
            grantLease={agent.grantInputLease}
            revokeLease={agent.revokeInputLease}
            setPressureCurve={agent.setStylusPressureCurve}
            sendInput={agent.sendInputToPeer}
            onOpenDevicePermissions={handleSelectDevice}
          />
        );
      case "automation":
        return (
          <AutomationView
            peers={trusted}
            getAutomationState={agent.getAutomationState}
            toggleRule={agent.toggleAutomationRule}
            dryRunRule={agent.dryRunAutomationRule}
            configureProximity={agent.configureProximityLock}
          />
        );
      case "extensions":
        return (
          <ExtensionsView
            listPlugins={agent.listPlugins}
            setPluginEnabled={agent.setPluginEnabled}
          />
        );
      case "settings":
        return (
          <SettingsView
            theme={theme}
            onThemeChange={setTheme}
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
            onSetAvailability={mode => void agent.setAvailability(mode)}
            onSetClipboardPaused={paused => void agent.setClipboardPaused(paused)}
          />
        );
    }
  }
}
