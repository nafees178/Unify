import {
  Battery,
  BatteryCharging,
  Camera,
  CheckCircle2,
  FileUp,
  Headphones,
  Maximize,
  Mic,
  MonitorUp,
  Plus,
  Send,
  Square,
} from "lucide-react";
import type { MediaSession, RuntimeSnapshot, RuntimeTrustedPeer } from "../../hooks/useUnifyAgent";
import type { RouteId } from "../../routes/routes";
import { DeviceIcon, formatRelativeTime } from "../ui/DeviceIcon";

interface OverviewViewProps {
  runtime: RuntimeSnapshot | null;
  localBattery: { percent: number; charging: boolean } | null;
  onNavigate: (route: RouteId) => void;
  onSelectDevice: (peerId: string) => void;
  onAddDevice: () => void;
  onStopSession: (sessionId: string) => void;
}

function peerHealthFresh(peer: RuntimeTrustedPeer): boolean {
  if (!peer.health) return false;
  return Date.now() - peer.health.sampled_at_ms <= peer.health.stale_after_ms;
}

export function OverviewView({
  runtime,
  localBattery,
  onNavigate,
  onSelectDevice,
  onAddDevice,
  onStopSession,
}: OverviewViewProps) {
  const trusted = runtime?.trusted_peers ?? [];
  const activeSessions: MediaSession[] = (runtime?.media_sessions ?? []).filter(
    s => s.state === "active" || s.state === "pending",
  );
  const transfers = runtime?.transfers ?? [];
  const notifications = runtime?.forwarded_notifications ?? [];

  const activityItems: Array<{ id: string; title: string; subtitle: string; ok: boolean }> = [
    ...transfers.slice(0, 4).map(t => ({
      id: `tx-${t.transfer_id}`,
      title: `${t.direction === "receive" ? "Received" : "Sent"} ${t.file_name}`,
      subtitle: `${t.peer_name} · ${formatRelativeTime(t.updated_at_ms)}`,
      ok: t.state === "completed",
    })),
    ...notifications.slice(0, 3).map(n => ({
      id: `nt-${n.notification_id}`,
      title: n.title || n.app_label,
      subtitle: `${n.from_name} · ${formatRelativeTime(n.posted_at_ms)}`,
      ok: true,
    })),
  ].slice(0, 6);

  return (
    <div className="main-container">
      {/* Header matching mockup */}
      <div className="page-header">
        <div>
          <h1 className="page-title">Your ecosystem</h1>
          <p className="page-subtitle">Everything, connected.</p>
        </div>
        <button type="button" className="btn btn-primary" onClick={onAddDevice}>
          <Plus size={15} strokeWidth={2.5} />
          Add device
        </button>
      </div>

      {/* Connected Devices Grid */}
      <div className="device-grid">
        {/* This device */}
        <button type="button" className="device-card" onClick={() => onNavigate("settings")}>
          <div className="device-card-icon">
            <DeviceIcon type="desktop" size={24} />
          </div>
          <div className="device-card-name">{runtime?.device_name ?? "This PC"}</div>
          <div className="device-card-status">
            <span className="status-dot online" />
            This device
          </div>
          <div className="device-card-meta">
            {localBattery ? (
              <>
                {localBattery.charging ? <BatteryCharging size={14} /> : <Battery size={14} />}
                {localBattery.percent}%{localBattery.charging ? " · Charging" : ""}
              </>
            ) : (
              <span>Connected locally</span>
            )}
          </div>
        </button>

        {/* Paired Devices */}
        {trusted.map(peer => {
          const hasFreshBattery = peerHealthFresh(peer) && peer.health?.battery_percent !== null && peer.health?.battery_percent !== undefined;
          return (
            <button
              key={peer.peer_id}
              type="button"
              className="device-card"
              onClick={() => onSelectDevice(peer.peer_id)}
            >
              <div className="device-card-icon">
                <DeviceIcon type={peer.device_type} size={24} />
              </div>
              <div className="device-card-name">{peer.name}</div>
              <div className={`device-card-status ${peer.online ? "" : "offline"}`}>
                <span className={`status-dot ${peer.online ? "online" : "offline"}`} />
                {peer.online ? "Connected" : "Offline"}
              </div>
              <div className="device-card-meta">
                {hasFreshBattery ? (
                  <>
                    {peer.health?.charging ? <BatteryCharging size={14} /> : <Battery size={14} />}
                    {peer.health?.battery_percent}%{peer.health?.charging ? " · Charging" : ""}
                  </>
                ) : peer.online && peer.rtt_ms != null ? (
                  <span>{peer.rtt_ms} ms latency</span>
                ) : peer.last_seen_ms ? (
                  <span>Seen {formatRelativeTime(peer.last_seen_ms)}</span>
                ) : (
                  <span>Not yet reachable</span>
                )}
              </div>
            </button>
          );
        })}

        {trusted.length === 0 && (
          <button type="button" className="device-card" onClick={onAddDevice} style={{ borderStyle: "dashed", alignItems: "center", justifyContent: "center", textAlign: "center", color: "var(--text-secondary)" }}>
            <Plus size={22} />
            <div style={{ fontSize: 13.5, fontWeight: 500, color: "var(--text)" }}>Pair a phone or tablet</div>
            <div style={{ fontSize: 12 }}>Use QR code or nearby discovery</div>
          </button>
        )}
      </div>

      {/* Quick Actions 3x2 grid matching mockup */}
      <section>
        <div className="section-row">
          <h2 className="section-heading">Quick actions</h2>
        </div>
        <div className="quick-grid">
          <button type="button" className="quick-tile" onClick={() => onNavigate("files")}>
            <Send size={22} strokeWidth={1.75} />
            Send files
          </button>
          <button type="button" className="quick-tile" onClick={() => onNavigate("displays")}>
            <MonitorUp size={22} strokeWidth={1.75} />
            Extend display
          </button>
          <button type="button" className="quick-tile" onClick={() => onNavigate("displays")}>
            <Maximize size={22} strokeWidth={1.75} />
            Mirror screen
          </button>
          <button type="button" className="quick-tile" onClick={() => onNavigate("displays")}>
            <Camera size={22} strokeWidth={1.75} />
            Webcam
          </button>
          <button type="button" className="quick-tile" onClick={() => onNavigate("media")}>
            <Mic size={22} strokeWidth={1.75} />
            Microphone
          </button>
          <button type="button" className="quick-tile" onClick={() => onNavigate("media")}>
            <Headphones size={22} strokeWidth={1.75} />
            Stream audio
          </button>
        </div>
      </section>

      {/* Active Sessions */}
      <section>
        <div className="section-row">
          <h2 className="section-heading">Active sessions</h2>
        </div>
        {activeSessions.length === 0 ? (
          <div className="list-row" style={{ color: "var(--text-secondary)", fontSize: 13.5 }}>
            No active streaming or remote-control sessions right now.
          </div>
        ) : (
          <div className="list-stack">
            {activeSessions.map(session => {
              const peerName = trusted.find(p => p.peer_id === session.peer_id)?.name ?? "Paired device";
              const label =
                session.kind === "screen_mirror"
                  ? "Screen mirroring"
                  : session.kind === "windows_audio"
                    ? "PC audio stream"
                    : session.kind === "wireless_mic"
                      ? "Wireless microphone"
                      : session.kind;
              const detail =
                session.width > 0
                  ? `${peerName} · ${session.width} × ${session.height} · ${session.fps} FPS`
                  : `${peerName} · ${session.state === "pending" ? "Waiting for approval" : "Active"}`;
              return (
                <div key={session.session_id} className="list-row">
                  <div className="row-icon"><MonitorUp size={18} /></div>
                  <div className="row-body">
                    <div className="row-title">{label}</div>
                    <div className="row-subtitle">{detail}</div>
                  </div>
                  <button type="button" className="btn btn-sm" onClick={() => onStopSession(session.session_id)}>
                    <Square size={12} /> Stop
                  </button>
                </div>
              );
            })}
          </div>
        )}
      </section>

      {/* Recent Activity */}
      <section>
        <div className="section-row">
          <h2 className="section-heading">Recent activity</h2>
        </div>
        {activityItems.length === 0 ? (
          <div className="list-row" style={{ color: "var(--text-secondary)", fontSize: 13.5 }}>
            Recent file transfers, synced backups, and device alerts will appear here.
          </div>
        ) : (
          <div className="list-stack">
            {activityItems.map(item => (
              <div key={item.id} className="list-row">
                <div className="row-icon"><FileUp size={17} /></div>
                <div className="row-body">
                  <div className="row-title">{item.title}</div>
                  <div className="row-subtitle">{item.subtitle}</div>
                </div>
                {item.ok && <CheckCircle2 size={17} style={{ color: "var(--connected)", flexShrink: 0 }} />}
              </div>
            ))}
          </div>
        )}
      </section>
    </div>
  );
}
