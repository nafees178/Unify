import { useEffect, useRef, useState } from "react";
import { Maximize2, MonitorPlay, Square } from "lucide-react";
import type { MediaSession, RuntimeTrustedPeer } from "../hooks/useUnifyAgent";
import { parseMediaPacketBatch } from "../lib/binaryIpc";

interface Props {
  peers: RuntimeTrustedPeer[];
  sessions: MediaSession[];
  request: (peerId: string, width: number, height: number, fps: number, bitrateKbps: number) => Promise<string>;
  packets: (sessionId: string) => Promise<ArrayBuffer>;
  stop: (sessionId: string) => Promise<void>;
  mode?: "mirror" | "camera";
}

function avcCodec(data: Uint8Array): string | undefined {
  for (let i = 0; i + 7 < data.length; i++) {
    if (data[i] !== 0 || data[i + 1] !== 0) continue;
    const start = data[i + 2] === 1 ? i + 3 : data[i + 2] === 0 && data[i + 3] === 1 ? i + 4 : -1;
    if (start >= 0 && (data[start] & 31) === 7) {
      return `avc1.${Array.from(data.subarray(start + 1, start + 4), byte => byte.toString(16).padStart(2, "0")).join("")}`;
    }
  }
  return undefined;
}

export function ScreenMirrorPanel({ peers, sessions, request, packets, stop, mode = "mirror" }: Props) {
  const isCamera = mode === "camera";
  const androidPeers = peers.filter(peer => ["phone", "tablet", "android"].includes(peer.device_type));
  const [target, setTarget] = useState(() => androidPeers.find(p => p.online)?.peer_id ?? androidPeers[0]?.peer_id ?? "");
  const [resolution, setResolution] = useState(720);
  const [fps, setFps] = useState(20);
  const [bitrate, setBitrate] = useState(2000);
  const [sessionId, setSessionId] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [rendered, setRendered] = useState(0);
  const [throughput, setThroughput] = useState(0);
  const canvas = useRef<HTMLCanvasElement>(null);
  const operations = useRef({ packets, stop });
  operations.current = { packets, stop };
  const selected = peers.find(peer => peer.peer_id === target);
  const session = sessions.find(entry => entry.session_id === sessionId && entry.direction === "viewer" && entry.kind === (isCamera ? "android_camera" : "android_mirror"));
  const ended = session?.state === "stopped" || session?.state === "failed";
  const decoderAvailable = typeof VideoDecoder !== "undefined" && window.isSecureContext;

  useEffect(() => {
    if (!sessionId || !decoderAvailable || ended) return;
    let cancelled = false;
    let animation = 0;
    let lastSequence: number | undefined;
    let needsKey = true;
    let decoder: VideoDecoder | undefined;
    let lastCodec = "";
    let frameCount = 0;
    let lastReport = 0;
    let measuredBytes = 0;
    let lastRateAt = performance.now();
    const ctx = canvas.current?.getContext("2d");
    async function pump() {
      if (cancelled) return;
      try {
        const rawBytes = await operations.current.packets(sessionId);
        if (cancelled) return;
        const batch = parseMediaPacketBatch(rawBytes, { label: "video" });
        for (const packet of batch) measuredBytes += packet.payload.byteLength;
        const now = performance.now();
        if (now - lastRateAt >= 1000) {
          setThroughput(measuredBytes * 8 / ((now - lastRateAt) * 1000));
          measuredBytes = 0; lastRateAt = now;
        }
        for (const packet of batch) {
          const { sequence, timestampUs: timestamp, keyFrame: key, payload: encoded } = packet;
          if (lastSequence !== undefined && sequence !== lastSequence + 1 || (decoder?.decodeQueueSize ?? 0) > 6) {
            decoder?.close(); decoder = undefined; needsKey = true;
          }
          lastSequence = sequence;
          if (needsKey && !key) continue;
          if (key) {
            const codec = avcCodec(encoded) ?? lastCodec;
            if (!codec) continue;
            if (!decoder || codec !== lastCodec) {
              decoder?.close();
              decoder = new VideoDecoder({
                output: frame => {
                  if (!cancelled && ctx && canvas.current) {
                    if (canvas.current.width !== frame.displayWidth || canvas.current.height !== frame.displayHeight) {
                      canvas.current.width = frame.displayWidth; canvas.current.height = frame.displayHeight;
                    }
                    ctx.drawImage(frame, 0, 0);
                    frameCount++;
                    if (performance.now() - lastReport > 500) { setRendered(frameCount); lastReport = performance.now(); }
                  }
                  frame.close();
                },
                error: failure => { if (!cancelled) { setError(`Video decoder: ${failure.message}`); needsKey = true; decoder = undefined; } },
              });
              decoder.configure({ codec, optimizeForLatency: true });
              lastCodec = codec;
            }
            needsKey = false;
          }
          const copy = new Uint8Array(encoded.byteLength);
          copy.set(encoded);
          decoder?.decode(new EncodedVideoChunk({ type: key ? "key" : "delta", timestamp, data: copy }));
        }
        animation = requestAnimationFrame(() => void pump());
      } catch (failure) {
        if (!cancelled) { setError(failure instanceof Error ? failure.message : String(failure)); void operations.current.stop(sessionId); }
      }
    }
    void pump();
    return () => {
      cancelled = true;
      cancelAnimationFrame(animation);
      if (decoder && decoder.state !== "closed") decoder.close();
      void operations.current.stop(sessionId);
      ctx?.clearRect(0, 0, canvas.current?.width ?? 0, canvas.current?.height ?? 0);
    };
  }, [sessionId, decoderAvailable, ended]);

  const live = sessionId !== "" && !ended;
  async function start() {
    if (!selected?.online || busy || !decoderAvailable) return;
    setBusy(true); setError(""); setRendered(0);
    try { setSessionId(await request(target, resolution === 1080 ? 1920 : 1280, resolution, fps, bitrate)); }
    catch (failure) { setError(failure instanceof Error ? failure.message : String(failure)); }
    finally { setBusy(false); }
  }

  return (
    <div className="card" style={{ display: "flex", flexDirection: "column", gap: 14 }} aria-live="polite">
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
        <div>
          <h3 className="section-heading">{isCamera ? "Continuity camera" : "Screen mirroring"}</h3>
          <p className="page-subtitle" style={{ fontSize: 13 }}>
            {isCamera
              ? "Stream live H.264 video from your phone or tablet camera over encrypted LAN."
              : "Your phone or tablet will prompt for capture permission and show an active Stop control."}
          </p>
        </div>
        {sessionId && (
          <span className={`pill ${session?.state === "active" ? "ok" : session?.state === "failed" ? "danger" : "accent"}`}>
            <span className={`status-dot ${session?.state === "active" ? "online" : session?.state === "failed" ? "danger" : "paused"}`} />
            {session?.state === "active" ? "Live" : session?.state === "stopped" ? "Ended" : "Waiting for approval"}
          </span>
        )}
      </div>

      {!decoderAvailable && (
        <div className="alert warn" role="alert">
          This runtime does not expose a secure WebCodecs video decoder.
        </div>
      )}

      <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
        <select className="select" aria-label="Source device" value={target} disabled={live || busy} onChange={e => setTarget(e.target.value)}>
          <option value="">Select Android device</option>
          {androidPeers.map(peer => (
            <option key={peer.peer_id} value={peer.peer_id}>{peer.name} · {peer.online ? "Online" : "Offline"}</option>
          ))}
        </select>
        <select className="select" aria-label="Resolution" value={resolution} disabled={live || busy} onChange={e => setResolution(Number(e.target.value))}>
          <option value={720}>720p</option>
          <option value={1080}>1080p</option>
        </select>
        <select className="select" aria-label="Frame rate" value={fps} disabled={live || busy} onChange={e => setFps(Number(e.target.value))}>
          <option value={15}>15 FPS</option>
          <option value={20}>20 FPS</option>
          <option value={30}>30 FPS</option>
        </select>
        <select className="select" aria-label="Bitrate" value={bitrate} disabled={live || busy} onChange={e => setBitrate(Number(e.target.value))}>
          <option value={1000}>1 Mbps</option>
          <option value={2000}>2 Mbps</option>
          <option value={4000}>4 Mbps</option>
          <option value={8000}>8 Mbps</option>
        </select>

        {!live ? (
          <button type="button" className="btn btn-primary" disabled={busy || !selected?.online || !decoderAvailable} onClick={() => void start()}>
            <MonitorPlay size={14} /> {isCamera ? "Start webcam" : "Mirror screen"}
          </button>
        ) : (
          <button type="button" className="btn btn-danger" onClick={() => { void stop(sessionId); setSessionId(""); setRendered(0); }}>
            <Square size={13} /> Stop
          </button>
        )}
        <button type="button" className="btn" disabled={!rendered} onClick={() => void canvas.current?.requestFullscreen()}>
          <Maximize2 size={14} /> Fullscreen
        </button>
      </div>

      {error && <div className="alert danger" role="alert">{error}</div>}

      <div style={{ position: "relative", background: "#090b10", borderRadius: "var(--radius-md)", border: "1px solid var(--border)", overflow: "hidden", minHeight: 260, display: "grid", placeItems: "center" }}>
        <canvas ref={canvas} width={640} height={360} style={{ display: rendered ? "block" : "none", width: "100%", maxHeight: "62vh", objectFit: "contain" }} />
        {!rendered && (
          <div style={{ textAlign: "center", padding: 32, color: "var(--text-muted)" }}>
            <MonitorPlay size={36} strokeWidth={1.4} style={{ marginBottom: 8 }} />
            <div style={{ fontSize: 13.5 }}>
              {live ? "Waiting for video frames from your device…" : "Select a device and click Mirror screen to begin."}
            </div>
          </div>
        )}
      </div>

      {sessionId && (
        <div style={{ display: "flex", gap: 16, flexWrap: "wrap", fontSize: 12.5, color: "var(--text-secondary)" }}>
          <span>Frames: {rendered}</span>
          <span>Dropped: {session?.dropped_frames ?? 0}</span>
          {session?.state === "active" && <span>Bitrate: {throughput.toFixed(2)} Mbps</span>}
          {selected?.rtt_ms != null && <span>Latency: {selected.rtt_ms} ms</span>}
        </div>
      )}
    </div>
  );
}
