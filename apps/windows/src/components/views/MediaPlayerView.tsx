import { useEffect, useRef, useState } from "react";
import { Music, Pause, Play, SkipBack, SkipForward, Volume1, Volume2, VolumeX } from "lucide-react";
import type { MediaSession, RuntimeTrustedPeer } from "../../hooks/useUnifyAgent";
import { AudioStreamingPanel } from "../AudioStreamingPanel";
import { DeviceIcon } from "../ui/DeviceIcon";
import { FriendlyErrorCard } from "../ui/Primitives";

interface MediaPlayerViewProps {
  peers: RuntimeTrustedPeer[];
  sessions: MediaSession[];
  focusSection?: "player" | "mic" | "audio";
  onLocalCommand: (cmd: "play_pause" | "next" | "prev" | "vol_up" | "vol_down" | "mute") => Promise<boolean | null>;
  onRemoteCommand: (peerId: string, cmd: string) => Promise<string>;
  requestMic: (peerId: string) => Promise<string>;
  approveAudio: (sessionId: string) => Promise<void>;
  takePackets: (sessionId: string) => Promise<ArrayBuffer>;
  stopSession: (sessionId: string) => Promise<void>;
}

export function MediaPlayerView({
  peers,
  sessions,
  focusSection,
  onLocalCommand,
  onRemoteCommand,
  requestMic,
  approveAudio,
  takePackets,
  stopSession,
}: MediaPlayerViewProps) {
  const [target, setTarget] = useState("");
  const [status, setStatus] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const audioRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (focusSection === "mic" || focusSection === "audio") {
      audioRef.current?.scrollIntoView({ behavior: "smooth", block: "start" });
    }
  }, [focusSection]);

  const selectedPeer = peers.find(p => p.peer_id === target);

  async function dispatch(cmd: "play_pause" | "next" | "prev" | "vol_up" | "vol_down" | "mute") {
    setBusy(true);
    setStatus("");
    setError("");
    try {
      if (target) {
        if (!selectedPeer?.online) {
          throw new Error(`${selectedPeer?.name ?? "Device"} is offline.`);
        }
        await onRemoteCommand(target, cmd);
        setStatus(`Sent ${cmd.replace("_", " ")} to ${selectedPeer.name}.`);
      } else {
        const ok = await onLocalCommand(cmd);
        if (ok === false) {
          setError("Windows did not apply that media key. Make sure a media app is active.");
        } else {
          setStatus(`Applied ${cmd.replace("_", " ")} on this PC.`);
        }
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      <div
        className="card"
        style={{
          display: "grid",
          gridTemplateColumns: "auto minmax(0, 1fr)",
          gap: 22,
          alignItems: "center",
        }}
      >
        <div
          style={{
            width: 112,
            height: 112,
            borderRadius: 14,
            background: "var(--accent-soft)",
            border: "1px solid var(--accent-border)",
            color: "var(--accent)",
            display: "grid",
            placeItems: "center",
            flexShrink: 0,
          }}
        >
          <Music size={40} strokeWidth={1.6} />
        </div>

        <div style={{ display: "flex", flexDirection: "column", gap: 14, minWidth: 0 }}>
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
            <div style={{ minWidth: 0 }}>
              <div style={{ fontSize: 18, fontWeight: 700, letterSpacing: "-0.02em" }}>
                {selectedPeer ? `${selectedPeer.name} media` : "This PC media"}
              </div>
              <div style={{ fontSize: 13, color: "var(--text-secondary)", display: "flex", alignItems: "center", gap: 6 }}>
                <DeviceIcon type={selectedPeer?.device_type ?? "desktop"} size={14} />
                {selectedPeer
                  ? selectedPeer.online
                    ? "Remote control via active media session"
                    : "Device is offline"
                  : "Controls active Windows playback"}
              </div>
            </div>

            <select
              className="select"
              aria-label="Target media device"
              value={target}
              onChange={e => { setTarget(e.target.value); setStatus(""); setError(""); }}
            >
              <option value="">This PC</option>
              {peers.map(p => (
                <option key={p.peer_id} value={p.peer_id}>
                  {p.name} · {p.online ? "Online" : "Offline"}
                </option>
              ))}
            </select>
          </div>

          <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
            <button type="button" className="btn" disabled={busy} aria-label="Previous track" onClick={() => void dispatch("prev")}>
              <SkipBack size={16} />
            </button>
            <button
              type="button"
              className="btn btn-primary"
              disabled={busy}
              aria-label="Play or pause"
              style={{ height: 42, padding: "0 20px", borderRadius: 999 }}
              onClick={() => void dispatch("play_pause")}
            >
              <Play size={16} />
              <Pause size={16} style={{ marginLeft: -4 }} />
              <span>Play / Pause</span>
            </button>
            <button type="button" className="btn" disabled={busy} aria-label="Next track" onClick={() => void dispatch("next")}>
              <SkipForward size={16} />
            </button>

            <div style={{ width: 1, height: 24, background: "var(--border)", margin: "0 4px" }} />

            <button type="button" className="btn" disabled={busy} aria-label="Volume down" onClick={() => void dispatch("vol_down")}>
              <Volume1 size={16} />
            </button>
            <button type="button" className="btn" disabled={busy} aria-label="Mute" onClick={() => void dispatch("mute")}>
              <VolumeX size={16} />
            </button>
            <button type="button" className="btn" disabled={busy} aria-label="Volume up" onClick={() => void dispatch("vol_up")}>
              <Volume2 size={16} />
            </button>
          </div>

          {error && <FriendlyErrorCard error={error} peerName={selectedPeer?.name} featureHint="Media controls" />}
          {status && <div className="alert ok" role="status">{status}</div>}
        </div>
      </div>

      <div ref={audioRef} style={{ borderRadius: "var(--radius-md)", outline: focusSection === "mic" || focusSection === "audio" ? "1px solid var(--accent-border)" : "none" }}>
        <AudioStreamingPanel
          peers={peers}
          sessions={sessions}
          request={requestMic}
          approve={approveAudio}
          packets={takePackets}
          stop={stopSession}
        />
      </div>
    </div>
  );
}
