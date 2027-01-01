import { MonitorPlay } from "lucide-react";
import type { MediaSession, RuntimeTrustedPeer } from "../../hooks/useUnifyAgent";
import { ScreenMirrorPanel } from "../ScreenMirrorPanel";

export interface ScreenMirrorViewProps {
  peers: RuntimeTrustedPeer[];
  sessions: MediaSession[];
  request: (peerId: string, width: number, height: number, fps: number, bitrateKbps: number) => Promise<string>;
  packets: (sessionId: string) => Promise<ArrayBuffer>;
  stop: (sessionId: string) => Promise<void>;
  sendInput?: (peerId: string, action: string, dx: number, dy: number) => Promise<void>;
}

export function ScreenMirrorView({
  peers,
  sessions,
  request,
  packets,
  stop,
  sendInput,
}: ScreenMirrorViewProps) {
  const androidPeers = peers.filter(p => ["phone", "tablet", "android"].includes(p.device_type));
  const onlineCount = androidPeers.filter(p => p.online).length;
  const activeMirror = sessions.find(s => s.kind === "android_mirror" && s.state === "active");

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <div className="telemetry-strip">
        <span className="telemetry-pill">
          <MonitorPlay size={13} style={{ color: "var(--accent, #3B82F6)" }} />
          Android devices <strong>{onlineCount} online</strong>
        </span>
        <span className="telemetry-pill">
          <span
            className="status-dot"
            style={{ background: activeMirror ? "var(--connected, #22c55e)" : "var(--text-muted)" }}
          />
          Status <strong>{activeMirror ? "Mirroring live" : "Idle"}</strong>
        </span>
      </div>

      <ScreenMirrorPanel
        peers={peers}
        sessions={sessions}
        request={request}
        packets={packets}
        stop={stop}
        sendInput={sendInput}
        mode="mirror"
      />
    </div>
  );
}
