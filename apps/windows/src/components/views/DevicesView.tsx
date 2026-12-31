import { useState } from "react";
import {
  ArrowLeft,
  Battery,
  BatteryCharging,
  Bell,
  Clipboard,
  FileUp,
  FolderSync,
  HeartPulse,
  Image as ImageIcon,
  Mic,
  MonitorPlay,
  Plus,
  QrCode,
  Send,
  Shield,
  Trash2,
  Volume2,
} from "lucide-react";
import type { RuntimeSnapshot, RuntimeTrustedPeer } from "../../hooks/useUnifyAgent";
import type { RouteId } from "../../routes/routes";
import { QrCodeCard } from "../QrCodeCard";
import { DeviceIcon, formatBytes, formatRelativeTime } from "../ui/DeviceIcon";
import { EmptyState, ToggleSwitch } from "../ui/Primitives";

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
  onNavigate: (route: RouteId) => void;
  getQrBootstrap: () => Promise<string | null>;
  getConnectionDetails: () => Promise<ConnectionDetails | null>;
  restartListener: () => Promise<number | null>;
  diagnoseEndpoint: (host: string, port: number) => Promise<{ reachable: boolean; status: string; detail: string; elapsed_ms: number } | null>;
  onRequestPairing: (host: string, port: number) => Promise<void>;
  onSetPermission: (peerId: string, feature: string, enabled: boolean) => Promise<void>;
  onRing: (peerId: string, start: boolean) => Promise<void>;
  onPublishHealth: (peerId: string) => Promise<void>;
  onSendNote: (peerId: string, body: string) => Promise<void>;
  onRequestMirror: (peerId: string) => Promise<void>;
  onRequestMic: (peerId: string) => Promise<void>;
  onRevoke: (peerId: string) => Promise<void>;
  showAddModal: boolean;
  onSetShowAddModal: (show: boolean) => void;
}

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
  onSetPermission,
  onRing,
  onPublishHealth,
  onSendNote,
  onRequestMirror,
  onRequestMic,
  onRevoke,
  showAddModal,
  onSetShowAddModal,
}: DevicesViewProps) {
  const [manualAddr, setManualAddr] = useState("");
  const [noteDraft, setNoteDraft] = useState("");
  const [actionStatus, setActionStatus] = useState("");
  const [actionError, setActionError] = useState("");
  const [pairStatus, setPairStatus] = useState("");
  const [pairError, setPairError] = useState("");
  const [diagResult, setDiagResult] = useState("");
  const [conn, setConn] = useState<ConnectionDetails | null>(null);
  const [showTroubleshooter, setShowTroubleshooter] = useState(false);
  const [busy, setBusy] = useState(false);

  const loadConn = async () => {
    try {
      const next = await getConnectionDetails();
      if (next) setConn(next);
    } catch { /* ignore */ }
  };

  const trusted = runtime?.trusted_peers ?? [];
  const discovered = runtime?.discovered_peers ?? [];
  const selectedPeer: RuntimeTrustedPeer | undefined = trusted.find(p => p.peer_id === selectedPeerId);

  const handleManualPair = async () => {
    setPairError("");
    setPairStatus("");
    const parts = manualAddr.trim().split(":");
    const host = parts[0]?.trim();
    const port = Number(parts[1] ?? "");
    if (!host || !Number.isInteger(port) || port <= 0 || port > 65535) {
      setPairError("Enter a valid address and port, e.g. 192.168.0.105:42420 (see My connection details on Android).");
      return;
    }
    setBusy(true);
    setPairStatus(`Contacting ${host}:${port}…`);
    try {
      await onRequestPairing(host, port);
      setPairStatus("Pairing request sent! Compare the 6-digit code in Requests.");
      setManualAddr("");
      onSetShowAddModal(false);
    } catch (e) {
      setPairStatus("");
      setPairError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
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

  if (selectedPeer) {
    const health = selectedPeer.health;
    const isFresh = health ? Date.now() - health.sampled_at_ms <= health.stale_after_ms : false;
    return (
      <div className="main-container">
        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <button type="button" className="btn btn-ghost btn-sm" onClick={() => onSelectPeer(null)}>
            <ArrowLeft size={15} /> All devices
          </button>
        </div>

        <div className="card" style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 16, flexWrap: "wrap" }}>
          <div style={{ display: "flex", alignItems: "center", gap: 16 }}>
            <div className="row-icon" style={{ width: 54, height: 54, borderRadius: 14 }}>
              <DeviceIcon type={selectedPeer.device_type} size={28} />
            </div>
            <div>
              <h1 className="page-title" style={{ fontSize: 22 }}>{selectedPeer.name}</h1>
              <div style={{ display: "flex", alignItems: "center", gap: 12, marginTop: 4, fontSize: 13, color: "var(--text-secondary)" }}>
                <span style={{ display: "inline-flex", alignItems: "center", gap: 6, color: selectedPeer.online ? "var(--connected)" : "var(--text-muted)" }}>
                  <span className={`status-dot ${selectedPeer.online ? "online" : "offline"}`} />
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
            <button type="button" className="btn btn-sm" disabled={!selectedPeer.online} onClick={async () => {
              setActionStatus(""); setActionError("");
              try { await onRing(selectedPeer.peer_id, true); setActionStatus(`Ringing ${selectedPeer.name}.`); }
              catch (e) { setActionError(e instanceof Error ? e.message : String(e)); }
            }}>
              <Volume2 size={14} /> Find device
            </button>
            <button type="button" className="btn btn-sm" disabled={!selectedPeer.online} onClick={async () => {
              setActionStatus(""); setActionError("");
              try { await onPublishHealth(selectedPeer.peer_id); setActionStatus(`Shared PC health with ${selectedPeer.name}.`); }
              catch (e) { setActionError(e instanceof Error ? e.message : String(e)); }
            }}>
              <HeartPulse size={14} /> Share health
            </button>
            <button type="button" className="btn btn-danger btn-sm" onClick={async () => {
              await onRevoke(selectedPeer.peer_id);
              onSelectPeer(null);
            }}>
              <Trash2 size={14} /> Remove
            </button>
          </div>
        </div>

        {actionError && <div className="alert danger">{actionError}</div>}
        {actionStatus && <div className="alert ok">{actionStatus}</div>}

        {/* Quick actions for this device */}
        <div className="quick-grid" style={{ gridTemplateColumns: "repeat(auto-fill, minmax(130px, 1fr))" }}>
          <button type="button" className="quick-tile" onClick={() => onNavigate("files")}><FileUp size={20} />Files</button>
          <button type="button" className="quick-tile" onClick={() => onNavigate("gallery")}><ImageIcon size={20} />Gallery</button>
          <button type="button" className="quick-tile" onClick={() => onNavigate("clipboard")}><Clipboard size={20} />Clipboard</button>
          <button
            type="button"
            className="quick-tile"
            disabled={!selectedPeer.online}
            onClick={async () => {
              setActionStatus(""); setActionError("");
              try {
                await onRequestMirror(selectedPeer.peer_id);
                setActionStatus(`Screen-sharing request sent to ${selectedPeer.name}.`);
                onNavigate("displays");
              } catch (e) {
                setActionError(e instanceof Error ? e.message : String(e));
              }
            }}
          >
            <MonitorPlay size={20} />Mirror screen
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
                onNavigate("media");
              } catch (e) {
                setActionError(e instanceof Error ? e.message : String(e));
              }
            }}
          >
            <Mic size={20} />Microphone
          </button>
          <button type="button" className="quick-tile" onClick={() => onNavigate("files")}><FolderSync size={20} />Sync</button>
          <button type="button" className="quick-tile" onClick={() => onNavigate("notifications")}><Bell size={20} />Alerts</button>
        </div>

        {/* Send quick note */}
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

        {/* Permissions */}
        <div className="card">
          <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 4 }}>
            <Shield size={16} style={{ color: "var(--accent)" }} />
            <h3 className="section-heading">Permissions for {selectedPeer.name}</h3>
          </div>
          <p className="page-subtitle" style={{ fontSize: 12.5, marginBottom: 10 }}>
            Controls what <strong>{selectedPeer.name}</strong> is allowed to send or trigger on <strong>this PC</strong>. To allow this PC to control {selectedPeer.name}, grant the matching permission on {selectedPeer.name} under Device Details → Permissions.
          </p>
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
                    onChange={next => void onSetPermission(selectedPeer.peer_id, item.key, next)}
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
    <div className="main-container">
      <div className="page-header">
        <div>
          <h1 className="page-title">Devices</h1>
          <p className="page-subtitle">Manage paired devices and pair new phones or tablets nearby.</p>
        </div>
        <button type="button" className="btn btn-primary" onClick={() => onSetShowAddModal(true)}>
          <Plus size={15} strokeWidth={2.5} /> Add device
        </button>
      </div>

      <section>
        <div className="section-row">
          <h2 className="section-heading">Paired devices ({trusted.length})</h2>
        </div>
        {trusted.length === 0 ? (
          <EmptyState
            icon={<QrCode size={32} strokeWidth={1.5} />}
            title="No paired devices yet"
            description="Add your Android phone or tablet using a pairing QR code or nearby discovery."
            action={<button type="button" className="btn btn-primary" onClick={() => onSetShowAddModal(true)}>Add device</button>}
          />
        ) : (
          <div className="device-grid">
            {trusted.map(peer => (
              <button key={peer.peer_id} type="button" className="device-card" onClick={() => onSelectPeer(peer.peer_id)}>
                <div className="device-card-icon">
                  <DeviceIcon type={peer.device_type} size={24} />
                </div>
                <div className="device-card-name">{peer.name}</div>
                <div className={`device-card-status ${peer.online ? "" : "offline"}`}>
                  <span className={`status-dot ${peer.online ? "online" : "offline"}`} />
                  {peer.online ? "Connected" : "Offline"}
                </div>
                <div className="device-card-meta">
                  {peer.last_seen_ms ? `Seen ${formatRelativeTime(peer.last_seen_ms)}` : "Paired"}
                </div>
              </button>
            ))}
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
              Connection troubleshooting
            </button>
          </div>
        </div>
        {pairError && <div className="alert danger" role="alert" style={{ marginBottom: 8 }}>{pairError}</div>}
        {pairStatus && !pairError && <div className="alert ok" role="status" style={{ marginBottom: 8 }}>{pairStatus}</div>}
        {discovered.length === 0 ? (
          <div className="list-row" style={{ color: "var(--text-secondary)", fontSize: 13 }}>
            Looking for nearby devices… Make sure Unify is open on both devices and they are on the same local Wi-Fi (not a guest/isolated network).
          </div>
        ) : (
          <div className="list-stack">
            {discovered.map(d => (
              <div key={d.temp_id} className="list-row">
                <div className="row-icon"><DeviceIcon type={d.device_type} size={18} /></div>
                <div className="row-body">
                  <div className="row-title">{d.display_name}</div>
                  <div className="row-subtitle">{d.host}:{d.port} · Available nearby</div>
                </div>
                <button
                  type="button"
                  className="btn btn-primary btn-sm"
                  disabled={busy}
                  onClick={async () => {
                    setBusy(true);
                    setPairError("");
                    setPairStatus(`Contacting ${d.display_name} at ${d.host}:${d.port}…`);
                    try {
                      await onRequestPairing(d.host, d.port);
                      setPairStatus(`Pairing request sent to ${d.display_name}. Confirm the 6-digit code in Requests.`);
                    } catch (e) {
                      setPairStatus("");
                      setPairError(`Could not pair with ${d.display_name} (${d.host}:${d.port}): ${e instanceof Error ? e.message : String(e)}`);
                    } finally {
                      setBusy(false);
                    }
                  }}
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
            <h2 className="section-heading">My connection details &amp; troubleshooting</h2>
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
            <div>Active LAN interfaces (VPN/virtual excluded): {conn?.interfaces?.length ? conn.interfaces.map(i => `${i.name}: ${i.ip}`).join(", ") : "None detected"}</div>
            <div>Discovered nearby: {discovered.length} · Trusted: {trusted.length}</div>
            {conn?.last_error && <div style={{ color: "var(--danger)" }}>Last error: {conn.last_error}</div>}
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
                />
                <button type="button" className="btn btn-primary" disabled={busy} onClick={() => void handleManualPair()}>
                  Connect
                </button>
              </div>
              {pairError && <div className="alert danger">{pairError}</div>}
            </div>
            <div style={{ display: "flex", justifyContent: "flex-end" }}>
              <button type="button" className="btn" onClick={() => onSetShowAddModal(false)}>Close</button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
