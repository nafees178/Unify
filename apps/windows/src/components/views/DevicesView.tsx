import { useEffect, useState } from "react";
import {
  ArrowLeft,
  Battery,
  BatteryCharging,
  Bell,
  Check,
  Clipboard,
  FileUp,
  FolderSync,
  HeartPulse,
  Image as ImageIcon,
  Loader2,
  Mic,
  MonitorPlay,
  Plus,
  QrCode,
  Send,
  Shield,
  ShieldCheck,
  Trash2,
  Volume2,
} from "lucide-react";
import type { RuntimeSnapshot, RuntimeTrustedPeer } from "../../hooks/useUnifyAgent";
import { formatSasCode } from "../../lib/errorCopy";
import type { RouteId } from "../../routes/routes";
import { QrCodeCard } from "../QrCodeCard";
import { DeviceIcon, formatBytes, formatRelativeTime } from "../ui/DeviceIcon";
import { EmptyState, FriendlyErrorCard, StatusDot, ToggleSwitch } from "../ui/Primitives";

export interface ConnectionDetails {
  device_name: string;
  runtime_running: boolean;
  local_ip: string | null;
  local_port: number;
  interfaces: Array<{ name: string; ip: string; kind: string; preferred: boolean }>;
  local_short_id: string;
  protocol_version: string;
  discovered_count: number;
  trusted_count: number;
  online_count: number;
  last_error: string | null;
}

interface DevicesViewProps {
  runtime: RuntimeSnapshot | null;
  selectedPeerId: string | null;
  onSelectPeer: (peerId: string | null) => void;
  onNavigate: (route: RouteId, focusHint?: string) => void;
  getQrBootstrap: () => Promise<string | null>;
  getConnectionDetails: () => Promise<ConnectionDetails | null>;
  restartListener: () => Promise<number | null>;
  diagnoseEndpoint: (host: string, port: number) => Promise<{ reachable: boolean; status: string; detail: string; elapsed_ms: number } | null>;
  onRequestPairing: (host: string, port: number) => Promise<void>;
  onAcceptPairing?: (reqId: string) => Promise<void>;
  onRejectPairing?: (reqId: string) => Promise<void>;
  onSetPermission: (peerId: string, feature: string, enabled: boolean) => Promise<void>;
  onGrantRecommended?: (peerId: string) => Promise<void>;
  onRefreshRuntime?: () => Promise<void>;
  onRing: (peerId: string, start: boolean) => Promise<void>;
  onPublishHealth: (peerId: string) => Promise<void>;
  onSendNote: (peerId: string, body: string) => Promise<void>;
  onRequestMirror: (peerId: string) => Promise<void>;
  onRequestMic: (peerId: string) => Promise<void>;
  onRevoke: (peerId: string) => Promise<void>;
  showAddModal: boolean;
  onSetShowAddModal: (show: boolean) => void;
  embedded?: boolean;
}

const RECOMMENDED_KEYS = [
  "files",
  "clipboard",
  "input",
  "gallery",
  "ring",
  "handoff",
  "notifications",
  "media",
  "health",
  "health_share",
];

const PERMISSION_ITEMS: Array<{ key: string; label: string; desc: string; sensitive?: boolean }> = [
  { key: "files", label: "File transfers", desc: "Auto-accept incoming files from this device." },
  { key: "clipboard", label: "Clipboard", desc: "Allow incoming text to be applied to this PC's clipboard." },
  { key: "input", label: "Remote control & stylus", desc: "Allow mouse, keyboard, touchpad, and stylus input on this PC.", sensitive: true },
  { key: "gallery", label: "Gallery access", desc: "Allow browsing and downloading shared photos and videos." },
  { key: "ring", label: "Find Device", desc: "Allow this device to ring this PC." },
  { key: "handoff", label: "Link handoff", desc: "Allow incoming URL open offers." },
  { key: "notifications", label: "Notifications", desc: "Show forwarded notifications from this device." },
  { key: "media", label: "Media controls", desc: "Allow remote play/pause and volume commands." },
  { key: "health", label: "Device health", desc: "Receive battery and storage status updates." },
  { key: "health_share", label: "Share PC health", desc: "Send this PC's battery and storage status to this device." },
  { key: "contacts", label: "Contacts access", desc: "Allow querying shared contact lists.", sensitive: true },
  { key: "communications", label: "Calls & messaging offers", desc: "Allow dial or message handoff requests.", sensitive: true },
];

function getTauriInvoke(): (<T>(cmd: string, args?: Record<string, unknown>) => Promise<T>) | null {
  const win = window as unknown as {
    __TAURI_INTERNALS__?: { invoke?: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T> };
  };
  return typeof win.__TAURI_INTERNALS__?.invoke === "function"
    ? win.__TAURI_INTERNALS__.invoke.bind(win.__TAURI_INTERNALS__)
    : null;
}

function formatCountdown(expiresAtMs: number, nowMs: number): { label: string; expiring: boolean } {
  const remaining = Math.max(0, Math.ceil((expiresAtMs - nowMs) / 1000));
  if (remaining === 0) return { label: "Expired", expiring: true };
  const mins = Math.floor(remaining / 60);
  const secs = remaining % 60;
  return {
    label: mins > 0 ? `Expires in ${mins}m ${secs.toString().padStart(2, "0")}s` : `Expires in ${secs}s`,
    expiring: remaining <= 20,
  };
}

function hasAllRecommended(peer: RuntimeTrustedPeer): boolean {
  return RECOMMENDED_KEYS.every(k => peer.allowed_native_actions.includes(k));
}

export function DevicesView({
  runtime,
  selectedPeerId,
  onSelectPeer,
  onNavigate,
  getQrBootstrap,
  getConnectionDetails,
  restartListener,
  diagnoseEndpoint,
  onRequestPairing,
  onAcceptPairing,
  onRejectPairing,
  onSetPermission,
  onGrantRecommended,
  onRefreshRuntime,
  onRing,
  onPublishHealth,
  onSendNote,
  onRequestMirror,
  onRequestMic,
  onRevoke,
  showAddModal,
  onSetShowAddModal,
  embedded = false,
}: DevicesViewProps) {
  const [manualAddr, setManualAddr] = useState("");
  const [noteDraft, setNoteDraft] = useState("");
  const [actionStatus, setActionStatus] = useState("");
  const [actionError, setActionError] = useState("");
  const [permError, setPermError] = useState("");
  const [permStatus, setPermStatus] = useState("");
  const [pairStatus, setPairStatus] = useState("");
  const [pairError, setPairError] = useState("");
  const [diagResult, setDiagResult] = useState("");
  const [conn, setConn] = useState<ConnectionDetails | null>(null);
  const [showTroubleshooter, setShowTroubleshooter] = useState(false);
  const [busy, setBusy] = useState(false);
  const [grantBusyId, setGrantBusyId] = useState<string | null>(null);
  const [acceptedReqIds, setAcceptedReqIds] = useState<Record<string, boolean>>({});
  const [nowMs, setNowMs] = useState(() => Date.now());

  const trusted = runtime?.trusted_peers ?? [];
  const discovered = runtime?.discovered_peers ?? [];
  const pendingPairings = runtime?.pending_pairings ?? [];
  const activeModalPairing = showAddModal ? pendingPairings[0] : undefined;
  const selectedPeer: RuntimeTrustedPeer | undefined = trusted.find(p => p.peer_id === selectedPeerId);

  useEffect(() => {
    if (!activeModalPairing) return;
    setNowMs(Date.now());
    const timer = window.setInterval(() => setNowMs(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [activeModalPairing?.request_id]);

  useEffect(() => {
    const active = new Set(pendingPairings.map(p => p.request_id));
    setAcceptedReqIds(prev => {
      let changed = false;
      const next: Record<string, boolean> = {};
      for (const [id, v] of Object.entries(prev)) {
        if (active.has(id)) next[id] = v;
        else changed = true;
      }
      return changed ? next : prev;
    });
  }, [pendingPairings]);

  const loadConn = async () => {
    try {
      const next = await getConnectionDetails();
      if (next) setConn(next);
    } catch { /* ignore */ }
  };

  const handleGrantRecommended = async (peer: RuntimeTrustedPeer) => {
    setGrantBusyId(peer.peer_id);
    setPermError("");
    setPermStatus("");
    setActionError("");
    try {
      if (onGrantRecommended) {
        await onGrantRecommended(peer.peer_id);
      } else {
        const invoke = getTauriInvoke();
        if (!invoke) throw new Error("Unify desktop runtime unavailable");
        await invoke("grant_recommended_permissions", { peerIdHex: peer.peer_id });
      }
      await onRefreshRuntime?.();
      setPermStatus(`Enabled all recommended permissions for ${peer.name}.`);
      setActionStatus(`Enabled all recommended permissions for ${peer.name}.`);
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      setPermError(msg);
      setActionError(msg);
    } finally {
      setGrantBusyId(null);
    }
  };

  const pairWithEndpoint = async (host: string, port: number, displayName?: string) => {
    setBusy(true);
    setPairError("");
    setPairStatus(`Contacting ${displayName ?? `${host}:${port}`}…`);
    try {
      await onRequestPairing(host, port);
      setPairStatus(`Pairing request sent${displayName ? ` to ${displayName}` : ""}. Confirm the 6-digit code to finish.`);
    } catch (e) {
      setPairStatus("");
      setPairError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleManualPair = async () => {
    setPairError("");
    setPairStatus("");
    const parts = manualAddr.trim().split(":");
    const host = parts[0]?.trim();
    const port = Number(parts[1] ?? "");
    if (!host || !Number.isInteger(port) || port <= 0 || port > 65535) {
      setPairError("Enter a valid address and port, like 192.168.0.105:42420.");
      return;
    }
    await pairWithEndpoint(host, port);
    setManualAddr("");
  };

  const handleDiagnoseManual = async () => {
    setDiagResult("");
    const parts = manualAddr.trim().split(":");
    const host = parts[0]?.trim();
    const port = Number(parts[1] ?? "");
    if (!host || !Number.isInteger(port) || port <= 0 || port > 65535) {
      setDiagResult("Enter IP:port (from Android Add device → Details) to test reachability.");
      return;
    }
    const res = await diagnoseEndpoint(host, port);
    if (res) setDiagResult(`${res.status} (${res.elapsed_ms} ms): ${res.detail}`);
  };

  const wrapperClass = embedded ? "" : "main-container";
  const wrapperStyle = embedded ? { display: "flex", flexDirection: "column" as const, gap: 18 } : undefined;

  if (selectedPeer) {
    const health = selectedPeer.health;
    const isFresh = health ? Date.now() - health.sampled_at_ms <= health.stale_after_ms : false;
    const recommendedReady = hasAllRecommended(selectedPeer);
    return (
      <div className={wrapperClass} style={wrapperStyle}>
        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <button type="button" className="btn btn-ghost btn-sm" onClick={() => onSelectPeer(null)}>
            <ArrowLeft size={15} /> All devices
          </button>
        </div>

        <div className="card" style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 16, flexWrap: "wrap" }}>
          <div style={{ display: "flex", alignItems: "center", gap: 14 }}>
            <div className="row-icon" style={{ width: 50, height: 50, borderRadius: 12 }}>
              <DeviceIcon type={selectedPeer.device_type} size={26} />
            </div>
            <div>
              <h1 className="page-title" style={{ fontSize: 21 }}>{selectedPeer.name}</h1>
              <div style={{ display: "flex", alignItems: "center", gap: 12, marginTop: 4, fontSize: 12.5, color: "var(--text-secondary)", fontVariantNumeric: "tabular-nums" }}>
                <span style={{ display: "inline-flex", alignItems: "center", gap: 6, color: selectedPeer.online ? "var(--connected)" : "var(--text-muted)" }}>
                  <StatusDot tone={selectedPeer.online ? "online" : "offline"} />
                  {selectedPeer.online ? "Connected" : "Offline"}
                </span>
                {isFresh && health?.battery_percent != null && (
                  <span style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
                    {health.charging ? <BatteryCharging size={14} /> : <Battery size={14} />}
                    {health.battery_percent}%
                  </span>
                )}
                {isFresh && health?.storage_free_bytes != null && health?.storage_total_bytes != null && (
                  <span>{formatBytes(health.storage_free_bytes)} free of {formatBytes(health.storage_total_bytes)}</span>
                )}
              </div>
            </div>
          </div>

          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            <button
              type="button"
              className="btn btn-sm"
              disabled={!selectedPeer.online}
              onClick={async () => {
                setActionStatus(""); setActionError("");
                try { await onRing(selectedPeer.peer_id, true); setActionStatus(`Ringing ${selectedPeer.name}.`); }
                catch (e) { setActionError(e instanceof Error ? e.message : String(e)); }
              }}
            >
              <Volume2 size={14} /> Find device
            </button>
            <button
              type="button"
              className="btn btn-sm"
              disabled={!selectedPeer.online}
              onClick={async () => {
                setActionStatus(""); setActionError("");
                try { await onPublishHealth(selectedPeer.peer_id); setActionStatus(`Shared PC health with ${selectedPeer.name}.`); }
                catch (e) { setActionError(e instanceof Error ? e.message : String(e)); }
              }}
            >
              <HeartPulse size={14} /> Share health
            </button>
            <button
              type="button"
              className="btn btn-danger btn-sm"
              onClick={async () => {
                await onRevoke(selectedPeer.peer_id);
                onSelectPeer(null);
              }}
            >
              <Trash2 size={14} /> Remove
            </button>
          </div>
        </div>

        {actionError && <FriendlyErrorCard error={actionError} peerName={selectedPeer.name} />}
        {actionStatus && <div className="alert ok">{actionStatus}</div>}

        <div className="quick-grid" style={{ gridTemplateColumns: "repeat(auto-fill, minmax(126px, 1fr))" }}>
          <button type="button" className="quick-tile" onClick={() => onNavigate("send")}><FileUp size={19} />Send Files</button>
          <button type="button" className="quick-tile" onClick={() => onNavigate("gallery")}><ImageIcon size={19} />Gallery</button>
          <button type="button" className="quick-tile" onClick={() => onNavigate("clipboard")}><Clipboard size={19} />Clipboard</button>
          <button
            type="button"
            className="quick-tile"
            disabled={!selectedPeer.online}
            onClick={async () => {
              setActionStatus(""); setActionError("");
              try {
                await onRequestMirror(selectedPeer.peer_id);
                setActionStatus(`Screen-sharing request sent to ${selectedPeer.name}.`);
                onNavigate("mirror");
              } catch (e) {
                setActionError(e instanceof Error ? e.message : String(e));
              }
            }}
          >
            <MonitorPlay size={19} />Mirror
          </button>
          <button
            type="button"
            className="quick-tile"
            disabled={!selectedPeer.online}
            onClick={async () => {
              setActionStatus(""); setActionError("");
              try {
                await onRequestMic(selectedPeer.peer_id);
                setActionStatus(`Microphone request sent to ${selectedPeer.name}.`);
                onNavigate("camera", "mic");
              } catch (e) {
                setActionError(e instanceof Error ? e.message : String(e));
              }
            }}
          >
            <Mic size={19} />Mic
          </button>
          <button type="button" className="quick-tile" onClick={() => onNavigate("sync")}><FolderSync size={19} />Sync</button>
          <button type="button" className="quick-tile" onClick={() => onNavigate("notifications")}><Bell size={19} />Alerts</button>
        </div>

        <div className="card" style={{ display: "flex", gap: 10, alignItems: "center" }}>
          <input
            className="input"
            style={{ flex: 1 }}
            placeholder={`Send a quick note to ${selectedPeer.name}…`}
            value={noteDraft}
            onChange={e => setNoteDraft(e.target.value)}
            onKeyDown={e => {
              if (e.key === "Enter" && noteDraft.trim()) {
                void onSendNote(selectedPeer.peer_id, noteDraft.trim()).then(() => {
                  setActionStatus(`Note delivered to ${selectedPeer.name}.`);
                  setNoteDraft("");
                }).catch(err => setActionError(String(err)));
              }
            }}
          />
          <button
            type="button"
            className="btn btn-primary"
            disabled={!selectedPeer.online || !noteDraft.trim()}
            onClick={async () => {
              try {
                await onSendNote(selectedPeer.peer_id, noteDraft.trim());
                setActionStatus(`Note delivered to ${selectedPeer.name}.`);
                setNoteDraft("");
              } catch (err) {
                setActionError(err instanceof Error ? err.message : String(err));
              }
            }}
          >
            <Send size={14} /> Send
          </button>
        </div>

        <div className="card">
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap", marginBottom: 6 }}>
            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
              <Shield size={16} style={{ color: "var(--accent)" }} />
              <h3 className="section-heading">Permissions for {selectedPeer.name}</h3>
            </div>
            <button
              type="button"
              className={`btn btn-sm ${recommendedReady ? "" : "btn-primary"}`}
              disabled={grantBusyId === selectedPeer.peer_id || recommendedReady}
              onClick={() => void handleGrantRecommended(selectedPeer)}
            >
              {grantBusyId === selectedPeer.peer_id ? (
                <Loader2 size={13} style={{ animation: "spin 1s linear infinite" }} />
              ) : (
                <ShieldCheck size={14} />
              )}
              {recommendedReady ? "Recommended enabled" : "Allow all recommended"}
            </button>
          </div>
          <p className="page-subtitle" style={{ fontSize: 12.5, marginBottom: 10 }}>
            Newly paired devices start with all standard capabilities enabled by default. Use <strong>Allow all recommended</strong> to quickly re-enable them, or toggle individual permissions below.
          </p>
          {permStatus && !permError && <div className="alert ok" style={{ marginBottom: 10 }}>{permStatus}</div>}
          {permError && (
            <div style={{ marginBottom: 10 }}>
              <FriendlyErrorCard
                error={permError}
                peerName={selectedPeer.name}
                featureHint="Updating device permission"
                extraActions={<button type="button" className="btn btn-sm" onClick={() => setPermError("")}>Dismiss</button>}
              />
            </div>
          )}
          <div>
            {PERMISSION_ITEMS.map(item => {
              const enabled = selectedPeer.allowed_native_actions.includes(item.key);
              return (
                <div key={item.key} className="settings-row">
                  <div>
                    <div className="settings-row-title" style={{ display: "flex", alignItems: "center", gap: 6 }}>
                      {item.label}
                      {item.sensitive && <span className="pill warn" style={{ fontSize: 10.5, padding: "1px 6px" }}>Sensitive</span>}
                    </div>
                    <div className="settings-row-desc">{item.desc}</div>
                  </div>
                  <ToggleSwitch
                    checked={enabled}
                    label={`${item.label} for ${selectedPeer.name}`}
                    onChange={next => {
                      setPermError("");
                      setPermStatus("");
                      void onSetPermission(selectedPeer.peer_id, item.key, next).catch(err => {
                        setPermError(err instanceof Error ? err.message : String(err));
                      });
                    }}
                  />
                </div>
              );
            })}
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className={wrapperClass} style={wrapperStyle}>
      <div className="page-header">
        <div>
          {embedded ? (
            <h2 className="section-heading">Devices</h2>
          ) : (
            <h1 className="page-title">Devices</h1>
          )}
          <p className="page-subtitle">Manage paired devices and discover nearby phones or tablets.</p>
        </div>
        <button type="button" className="btn btn-primary" onClick={() => onSetShowAddModal(true)}>
          <Plus size={15} strokeWidth={2.5} /> Add device
        </button>
      </div>

      {actionStatus && !actionError && <div className="alert ok">{actionStatus}</div>}
      {actionError && <FriendlyErrorCard error={actionError} />}

      {/* Nearby Devices Radar Card */}
      <section className="radar-card" aria-label="Nearby devices radar">
        <div className="radar-stage">
          <div className="radar-ring radar-ring-1" />
          <div className="radar-ring radar-ring-2" />
          <div className="radar-ring radar-ring-3" />
          <div className="radar-core">
            <DeviceIcon type="desktop" size={22} />
            <span>{runtime?.device_name ?? "This PC"}</span>
          </div>
        </div>

        {discovered.length === 0 ? (
          <div style={{ textAlign: "center", fontSize: 13, color: "var(--text-secondary)", maxWidth: 420 }}>
            Scanning your local Wi-Fi for nearby Unify devices… Open Unify on your phone or tablet, or click <strong>Add device</strong> to scan a QR code.
          </div>
        ) : (
          <div className="radar-nodes">
            {discovered.map(d => (
              <button
                key={d.temp_id}
                type="button"
                className="radar-node"
                disabled={busy}
                onClick={() => void pairWithEndpoint(d.host, d.port, d.display_name)}
              >
                <span className="radar-node-dot" />
                <DeviceIcon type={d.device_type} size={15} />
                <span>{d.display_name}</span>
              </button>
            ))}
          </div>
        )}
      </section>

      <section>
        <div className="section-row">
          <div>
            <h2 className="section-heading">Paired devices ({trusted.length})</h2>
            <p className="page-subtitle" style={{ fontSize: 12.5, marginTop: 2 }}>
              Newly paired devices start with all standard capabilities enabled by default.
            </p>
          </div>
        </div>
        {trusted.length === 0 ? (
          <EmptyState
            icon={<QrCode size={30} strokeWidth={1.5} />}
            title="No paired devices yet"
            description="Tap a nearby device on the radar above or add your Android phone or tablet using a QR code."
            action={<button type="button" className="btn btn-primary" onClick={() => onSetShowAddModal(true)}>Add device</button>}
          />
        ) : (
          <div className="list-stack">
            {trusted.map(peer => {
              const recommendedReady = hasAllRecommended(peer);
              return (
                <div
                  key={peer.peer_id}
                  className="list-row card-interactive"
                  role="button"
                  tabIndex={0}
                  onClick={() => onSelectPeer(peer.peer_id)}
                  onKeyDown={e => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      onSelectPeer(peer.peer_id);
                    }
                  }}
                >
                  <div className="row-icon">
                    <DeviceIcon type={peer.device_type} size={19} />
                  </div>
                  <div className="row-body">
                    <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                      <span className="row-title">{peer.name}</span>
                      <StatusDot tone={peer.online ? "online" : "offline"} />
                      <span style={{ fontSize: 12, color: peer.online ? "var(--connected)" : "var(--text-muted)" }}>
                        {peer.online ? "Connected" : "Offline"}
                      </span>
                    </div>
                    <div className="row-subtitle" style={{ fontVariantNumeric: "tabular-nums" }}>
                      {peer.allowed_native_actions.length} permissions enabled
                      {peer.last_seen_ms ? ` · Seen ${formatRelativeTime(peer.last_seen_ms)}` : ""}
                    </div>
                  </div>
                  <button
                    type="button"
                    className={`btn btn-sm ${recommendedReady ? "" : "btn-primary"}`}
                    disabled={grantBusyId === peer.peer_id || recommendedReady}
                    onClick={e => {
                      e.stopPropagation();
                      void handleGrantRecommended(peer);
                    }}
                  >
                    {grantBusyId === peer.peer_id ? (
                      <Loader2 size={13} style={{ animation: "spin 1s linear infinite" }} />
                    ) : (
                      <ShieldCheck size={13} />
                    )}
                    {recommendedReady ? "Recommended" : "Allow all recommended"}
                  </button>
                </div>
              );
            })}
          </div>
        )}
      </section>

      <section>
        <div className="section-row">
          <h2 className="section-heading">Nearby unpaired devices ({discovered.length})</h2>
          <div style={{ display: "flex", gap: 8 }}>
            <button
              type="button"
              className="btn btn-sm"
              disabled={busy}
              onClick={async () => {
                setBusy(true);
                setPairError("");
                setPairStatus("Restarting local discovery…");
                try {
                  const port = await restartListener();
                  await loadConn();
                  setPairStatus(port ? `Discovery restarted on port ${port}.` : "Discovery refreshed.");
                } catch (e) {
                  setPairStatus("");
                  setPairError(e instanceof Error ? e.message : String(e));
                } finally {
                  setBusy(false);
                }
              }}
            >
              Retry discovery
            </button>
            <button
              type="button"
              className="btn btn-sm btn-ghost"
              onClick={() => {
                const next = !showTroubleshooter;
                setShowTroubleshooter(next);
                if (next) void loadConn();
              }}
            >
              Troubleshooting
            </button>
          </div>
        </div>
        {pairError && <div style={{ marginBottom: 8 }}><FriendlyErrorCard error={pairError} /></div>}
        {pairStatus && !pairError && <div className="alert ok" role="status" style={{ marginBottom: 8 }}>{pairStatus}</div>}
        {discovered.length === 0 ? (
          <div className="list-row" style={{ color: "var(--text-secondary)", fontSize: 13 }}>
            Looking for nearby devices… Make sure Unify is open on both devices and they are on the same local Wi-Fi.
          </div>
        ) : (
          <div className="list-stack">
            {discovered.map(d => (
              <div key={d.temp_id} className="list-row">
                <div className="row-icon"><DeviceIcon type={d.device_type} size={18} /></div>
                <div className="row-body">
                  <div className="row-title">{d.display_name}</div>
                  <div className="row-subtitle" style={{ fontVariantNumeric: "tabular-nums" }}>{d.host}:{d.port} · Available nearby</div>
                </div>
                <button
                  type="button"
                  className="btn btn-primary btn-sm"
                  disabled={busy}
                  onClick={() => void pairWithEndpoint(d.host, d.port, d.display_name)}
                >
                  {busy ? "Connecting…" : "Pair"}
                </button>
              </div>
            ))}
          </div>
        )}
      </section>

      {showTroubleshooter && (
        <section className="card" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8, flexWrap: "wrap" }}>
            <h2 className="section-heading">Connection details &amp; troubleshooting</h2>
            <div style={{ display: "flex", gap: 8 }}>
              <button type="button" className="btn btn-sm" onClick={() => void loadConn()}>Refresh</button>
              <button
                type="button"
                className="btn btn-sm btn-ghost"
                onClick={() => {
                  const text = JSON.stringify(conn ?? runtime, null, 2);
                  void navigator.clipboard.writeText(text).catch(() => {});
                  setPairStatus("Copied redacted connection diagnostics.");
                }}
              >
                Copy report
              </button>
            </div>
          </div>
          <div style={{ fontSize: 13, color: "var(--text-secondary)", display: "grid", gap: 4 }}>
            <div>Runtime: <strong>{conn?.runtime_running ?? runtime?.running ? "Running" : "Starting"}</strong> · Protocol: <strong>v{conn?.protocol_version ?? "1.0"}</strong></div>
            <div>
              Primary LAN endpoint:{" "}
              <strong style={{ fontFamily: "ui-monospace, Consolas, monospace" }}>
                {conn?.local_ip && conn.local_port ? `${conn.local_ip}:${conn.local_port}` : `Port ${runtime?.local_port ?? "—"}`}
              </strong>
            </div>
            <div>Active LAN interfaces: {conn?.interfaces?.length ? conn.interfaces.map(i => `${i.name}: ${i.ip}`).join(", ") : "None detected"}</div>
            <div>Discovered nearby: {discovered.length} · Trusted: {trusted.length}</div>
            {conn?.last_error && <FriendlyErrorCard error={conn.last_error} />}
          </div>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
            <input
              className="input"
              style={{ flex: 1, minWidth: 220 }}
              placeholder="Test endpoint e.g. 192.168.0.105:42420"
              value={manualAddr}
              onChange={e => setManualAddr(e.target.value)}
            />
            <button type="button" className="btn btn-sm" onClick={() => void handleDiagnoseManual()}>Test TCP</button>
          </div>
          {diagResult && <div className="alert">{diagResult}</div>}
        </section>
      )}

      {/* Add Device Modal */}
      {showAddModal && (
        <div className="modal-backdrop" role="dialog" aria-modal="true" aria-label="Add device" onClick={() => onSetShowAddModal(false)}>
          <div className="modal-card" onClick={e => e.stopPropagation()}>
            {activeModalPairing ? (
              (() => {
                const accepted = Boolean(acceptedReqIds[activeModalPairing.request_id]);
                const countdown = formatCountdown(activeModalPairing.expires_at_ms, nowMs);
                return (
                  <>
                    <div>
                      <h2 className="section-heading">Verify {activeModalPairing.remote_name}</h2>
                      <p className="page-subtitle" style={{ fontSize: 13 }}>
                        {accepted
                          ? `Waiting for ${activeModalPairing.remote_name} to confirm the code on its screen…`
                          : "Confirm this 6-digit verification code matches on both devices."}
                      </p>
                    </div>
                    <div className="sas-code-box">
                      <div className="sas-digits">{formatSasCode(activeModalPairing.sas_code)}</div>
                      <div className={`sas-countdown ${countdown.expiring ? "expiring" : ""}`}>{countdown.label}</div>
                    </div>
                    {pairError && <FriendlyErrorCard error={pairError} />}
                    {accepted ? (
                      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                        <span className="pill info">
                          <Loader2 size={12} style={{ animation: "spin 1s linear infinite" }} />
                          Waiting for {activeModalPairing.remote_name}…
                        </span>
                        <button
                          type="button"
                          className="btn btn-sm btn-ghost"
                          onClick={async () => {
                            try { await onRejectPairing?.(activeModalPairing.request_id); }
                            catch (err) { setPairError(err instanceof Error ? err.message : String(err)); }
                          }}
                        >
                          Cancel
                        </button>
                      </div>
                    ) : (
                      <div style={{ display: "flex", gap: 8 }}>
                        <button
                          type="button"
                          className="btn btn-primary"
                          style={{ flex: 1 }}
                          disabled={countdown.label === "Expired" || !onAcceptPairing}
                          onClick={async () => {
                            setPairError("");
                            setAcceptedReqIds(prev => ({ ...prev, [activeModalPairing.request_id]: true }));
                            try {
                              await onAcceptPairing?.(activeModalPairing.request_id);
                            } catch (err) {
                              setAcceptedReqIds(prev => {
                                const next = { ...prev };
                                delete next[activeModalPairing.request_id];
                                return next;
                              });
                              setPairError(err instanceof Error ? err.message : String(err));
                            }
                          }}
                        >
                          <Check size={14} /> Pair &amp; Allow
                        </button>
                        <button
                          type="button"
                          className="btn"
                          onClick={async () => {
                            setPairError("");
                            try { await onRejectPairing?.(activeModalPairing.request_id); }
                            catch (err) { setPairError(err instanceof Error ? err.message : String(err)); }
                          }}
                        >
                          Decline
                        </button>
                      </div>
                    )}
                    <div style={{ display: "flex", justifyContent: "flex-end" }}>
                      <button type="button" className="btn btn-sm btn-ghost" onClick={() => onSetShowAddModal(false)}>Close</button>
                    </div>
                  </>
                );
              })()
            ) : (
              <>
                <div>
                  <h2 className="section-heading">Add a device</h2>
                  <p className="page-subtitle" style={{ fontSize: 13 }}>
                    Scan this code from Unify on your Android phone or tablet.
                  </p>
                </div>
                <QrCodeCard getQrBootstrap={getQrBootstrap} />
                <div style={{ borderTop: "1px solid var(--border-subtle)", paddingTop: 12, display: "flex", flexDirection: "column", gap: 8 }}>
                  <label style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>Or connect by address</label>
                  <div style={{ display: "flex", gap: 8 }}>
                    <input
                      className="input"
                      style={{ flex: 1 }}
                      placeholder="192.168.1.42:42420"
                      value={manualAddr}
                      onChange={e => setManualAddr(e.target.value)}
                      onKeyDown={e => { if (e.key === "Enter" && manualAddr.trim()) void handleManualPair(); }}
                    />
                    <button type="button" className="btn btn-primary" disabled={busy} onClick={() => void handleManualPair()}>
                      {busy ? "Connecting…" : "Connect"}
                    </button>
                  </div>
                  {pairStatus && !pairError && <div className="alert ok" role="status">{pairStatus}</div>}
                  {pairError && <FriendlyErrorCard error={pairError} />}
                </div>
                <div style={{ display: "flex", justifyContent: "flex-end" }}>
                  <button type="button" className="btn" onClick={() => onSetShowAddModal(false)}>Close</button>
                </div>
              </>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
