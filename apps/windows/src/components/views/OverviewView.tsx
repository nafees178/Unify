import {
  Battery,
  BatteryCharging,
  Camera,
  CheckCircle2,
  FileUp,
  FolderSync,
  Image as ImageIcon,
  Maximize,
  MonitorUp,
  Plus,
  Send,
  Square,
} from "lucide-react";
import type { MediaSession, RuntimeSnapshot, RuntimeTrustedPeer } from "../../hooks/useUnifyAgent";
import { humanizeSessionKind } from "../../lib/errorCopy";
import type { RouteId } from "../../routes/routes";
import { DeviceIcon, formatRelativeTime } from "../ui/DeviceIcon";
import { StatusDot } from "../ui/Primitives";

interface OverviewViewProps {
  runtime: RuntimeSnapshot | null;
  localBattery: { percent: number; charging: boolean } | null;
  onNavigate: (route: RouteId, focusHint?: string) => void;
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

      <div className="device-grid">
        <button type="button" className="device-card" onClick={() => onNavigate("settings")}>
          <div className="device-card-icon">
            <DeviceIcon type="desktop" size={22} />
            <StatusDot tone="online" />
          </div>
          <div className="device-card-name">{runtime?.device_name ?? "This PC"}</div>
          <div className="device-card-status">
            <span>This device</span>
          </div>
          <div className="device-card-meta">
            {localBattery ? (
              <>
                {localBattery.charging ? <BatteryCharging size={14} /> : <Battery size={14} />}
                {localBattery.percent}%{localBattery.charging ? " · Charging" : ""}
              </>
            ) : (
              <span>Ready on local network</span>
            )}
          </div>
        </button>

        {trusted.map(peer => {
          const hasFreshBattery =
            peerHealthFresh(peer) &&
            peer.health?.battery_percent !== null &&
            peer.health?.battery_percent !== undefined;
          return (
            <button
              key={peer.peer_id}
              type="button"
              className="device-card"
              onClick={() => onSelectDevice(peer.peer_id)}
            >
              <div className="device-card-icon">
                <DeviceIcon type={peer.device_type} size={22} />
                <StatusDot tone={peer.online ? "online" : "offline"} />
              </div>
              <div className="device-card-name">{peer.name}</div>
              <div className={`device-card-status ${peer.online ? "" : "offline"}`}>
                {peer.online ? "Connected" : "Offline"}
              </div>
              <div className="device-card-meta" style={{ fontVariantNumeric: "tabular-nums" }}>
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
          <button
            type="button"
            className="device-card"
            onClick={onAddDevice}
            style={{
              borderStyle: "dashed",
              alignItems: "center",
              justifyContent: "center",
              textAlign: "center",
              color: "var(--text-secondary)",
            }}
          >
            <Plus size={20} />
            <div style={{ fontSize: 13.5, fontWeight: 500, color: "var(--text)" }}>Pair a phone or tablet</div>
            <div style={{ fontSize: 12 }}>Use QR code or nearby radar</div>
          </button>
        )}
      </div>

      <section>
        <div className="section-row">
          <h2 className="section-heading">Quick actions</h2>
        </div>
        <div className="quick-grid">
          <button type="button" className="quick-tile" onClick={() => onNavigate("send")}>
            <Send size={20} strokeWidth={1.75} />
            Send Files
          </button>
          <button type="button" className="quick-tile" onClick={() => onNavigate("gallery")}>
            <ImageIcon size={20} strokeWidth={1.75} />
            Gallery
          </button>
          <button type="button" className="quick-tile" onClick={() => onNavigate("displays", "extend")}>
            <MonitorUp size={20} strokeWidth={1.75} />
            Displays
          </button>
          <button type="button" className="quick-tile" onClick={() => onNavigate("mirror")}>
            <Maximize size={20} strokeWidth={1.75} />
            Screen Mirror
          </button>
          <button type="button" className="quick-tile" onClick={() => onNavigate("camera")}>
            <Camera size={20} strokeWidth={1.75} />
            Camera &amp; Mic
          </button>
          <button type="button" className="quick-tile" onClick={() => onNavigate("sync")}>
            <FolderSync size={20} strokeWidth={1.75} />
            Folder Sync
          </button>
        </div>
      </section>

      <section>
        <div className="section-row">
          <h2 className="section-heading">Active sessions</h2>
        </div>
        {activeSessions.length === 0 ? (
          <div className="list-row" style={{ color: "var(--text-secondary)", fontSize: 13 }}>
            No active streaming or remote-control sessions right now.
          </div>
        ) : (
          <div className="list-stack">
            {activeSessions.map(session => {
              const peerName = trusted.find(p => p.peer_id === session.peer_id)?.name ?? "Paired device";
              const label = humanizeSessionKind(session.kind);
              const detail =
                session.width > 0
                  ? `${peerName} · ${session.width} × ${session.height} · ${session.fps} FPS`
                  : `${peerName} · ${session.state === "pending" ? "Waiting for approval" : "Active"}`;
              return (
                <div key={session.session_id} className="list-row">
                  <div className={`row-icon ${session.state === "active" ? "ok" : ""}`}>
                    <MonitorUp size={17} />
                  </div>
                  <div className="row-body">
                    <div className="row-title">{label}</div>
                    <div className="row-subtitle" style={{ fontVariantNumeric: "tabular-nums" }}>{detail}</div>
                  </div>
                  <span className={`pill ${session.state === "active" ? "ok" : "accent"}`}>
                    <StatusDot tone={session.state === "active" ? "live" : "syncing"} pulse={session.state === "active"} size={6} />
                    {session.state === "active" ? "Live" : "Pending"}
                  </span>
                  <button type="button" className="btn btn-sm" onClick={() => onStopSession(session.session_id)}>
                    <Square size={12} /> Stop
                  </button>
                </div>
              );
            })}
          </div>
        )}
      </section>

      <section>
        <div className="section-row">
          <h2 className="section-heading">Recent activity</h2>
        </div>
        {activityItems.length === 0 ? (
          <div className="list-row" style={{ color: "var(--text-secondary)", fontSize: 13 }}>
            Recent file transfers, synced backups, and device alerts will appear here.
          </div>
        ) : (
          <div className="list-stack">
            {activityItems.map(item => (
              <div key={item.id} className="list-row">
                <div className="row-icon"><FileUp size={16} /></div>
                <div className="row-body">
                  <div className="row-title">{item.title}</div>
                  <div className="row-subtitle">{item.subtitle}</div>
                </div>
                {item.ok && <CheckCircle2 size={16} style={{ color: "var(--connected)", flexShrink: 0 }} />}
              </div>
            ))}
          </div>
        )}
      </section>
    </div>
  );
}
