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
  sendInput?: (peerId: string, action: string, dx: number, dy: number) => Promise<void>;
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

export function ScreenMirrorPanel({ peers, sessions, request, packets, stop, sendInput, mode = "mirror" }: Props) {
  const isCamera = mode === "camera";
  const androidPeers = peers.filter(peer => ["phone", "tablet", "android"].includes(peer.device_type));
  const [target, setTarget] = useState(() => androidPeers.find(p => p.online)?.peer_id ?? androidPeers[0]?.peer_id ?? "");
  const [preset, setPreset] = useState<"low_latency" | "balanced" | "high_quality">("low_latency");
  const [resolution, setResolution] = useState(720);
  const [fps, setFps] = useState(30);
  const [bitrate, setBitrate] = useState(2500);
  const [interactive, setInteractive] = useState(false);
  const [controlNotice, setControlNotice] = useState("");
  const [mirrorText, setMirrorText] = useState("");
  const dragStartRef = useRef<{ nx: number; ny: number } | null>(null);
  const [sessionId, setSessionId] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [rendered, setRendered] = useState(0);
  const [throughput, setThroughput] = useState(0);
  const [queueDepth, setQueueDepth] = useState(0);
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
    let timer = 0;
    let lastSequence: number | undefined;
    let needsKey = true;
    let decoder: VideoDecoder | undefined;
    let lastCodec = "";
    let frameCount = 0;
    let lastReport = 0;
    let measuredBytes = 0;
    let lastRateAt = performance.now();
    const ctx = canvas.current?.getContext("2d", { desynchronized: true });
    async function pump() {
      if (cancelled) return;
      let hadFrames = false;
      try {
        const rawBytes = await operations.current.packets(sessionId);
        if (cancelled) return;
        const batch = parseMediaPacketBatch(rawBytes, { label: "video" });
        hadFrames = batch.length > 0;
        for (const packet of batch) measuredBytes += packet.payload.byteLength;
        const now = performance.now();
        if (now - lastRateAt >= 1000) {
          setThroughput(measuredBytes * 8 / ((now - lastRateAt) * 1000));
          setQueueDepth(decoder?.decodeQueueSize ?? 0);
          measuredBytes = 0; lastRateAt = now;
        }
        for (const packet of batch) {
          const { sequence, timestampUs: timestamp, keyFrame: key, payload: encoded } = packet;
          // Only reset decoder on severe backlog (>12 frames) to avoid constant keyframe-wait stutters.
          if (lastSequence !== undefined && sequence !== lastSequence + 1 || (decoder?.decodeQueueSize ?? 0) > 12) {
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
                    if (performance.now() - lastReport > 400) { setRendered(frameCount); lastReport = performance.now(); }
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
        timer = window.setTimeout(() => void pump(), hadFrames ? 4 : 10);
      } catch (failure) {
        if (!cancelled) { setError(failure instanceof Error ? failure.message : String(failure)); void operations.current.stop(sessionId); }
      }
    }
    void pump();
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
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
        {interactive && !isCamera && sendInput && live && (
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
          <button type="button" className="btn btn-sm" onClick={() => void sendInput(target, "back", 0, 0).catch(err => setControlNotice(String(err)))}>Back</button>
          <button type="button" className="btn btn-sm" onClick={() => void sendInput(target, "home", 0, 0).catch(err => setControlNotice(String(err)))}>Home</button>
          <button type="button" className="btn btn-sm" onClick={() => void sendInput(target, "recents", 0, 0).catch(err => setControlNotice(String(err)))}>Recents</button>
          <input
            className="input"
            style={{ flex: 1, minWidth: 160 }}
            placeholder="Type into focused Android field…"
            value={mirrorText}
            onChange={e => setMirrorText(e.target.value)}
            onKeyDown={e => {
              if (e.key === "Enter" && mirrorText) {
                void sendInput(target, `text:${mirrorText}`, 0, 0).catch(err => setControlNotice(String(err)));
                setMirrorText("");
              }
            }}
          />
          <button
            type="button"
            className="btn btn-sm btn-primary"
            disabled={!mirrorText}
            onClick={() => {
              void sendInput(target, `text:${mirrorText}`, 0, 0).catch(err => setControlNotice(String(err)));
              setMirrorText("");
            }}
          >
            Type
          </button>
        </div>
      )}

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
        <select
          className="select"
          aria-label="Quality preset"
          value={preset}
          disabled={live || busy}
          onChange={e => {
            const next = e.target.value as "low_latency" | "balanced" | "high_quality";
            setPreset(next);
            if (next === "low_latency") { setResolution(480); setFps(30); setBitrate(1500); }
            else if (next === "balanced") { setResolution(720); setFps(30); setBitrate(2500); }
            else { setResolution(1080); setFps(30); setBitrate(6000); }
          }}
        >
          <option value="low_latency">Low Latency</option>
          <option value="balanced">Balanced</option>
          <option value="high_quality">High Quality</option>
        </select>
        <select className="select" aria-label="Resolution" value={resolution} disabled={live || busy} onChange={e => setResolution(Number(e.target.value))}>
          <option value={480}>480p</option>
          <option value={720}>720p</option>
          <option value={1080}>1080p</option>
        </select>
        <select className="select" aria-label="Frame rate" value={fps} disabled={live || busy} onChange={e => setFps(Number(e.target.value))}>
          <option value={15}>15 FPS</option>
          <option value={20}>20 FPS</option>
          <option value={30}>30 FPS</option>
          <option value={60}>60 FPS</option>
        </select>
        <select className="select" aria-label="Bitrate" value={bitrate} disabled={live || busy} onChange={e => setBitrate(Number(e.target.value))}>
          <option value={1500}>1.5 Mbps</option>
          <option value={2500}>2.5 Mbps</option>
          <option value={4000}>4 Mbps</option>
          <option value={6000}>6 Mbps</option>
          <option value={8000}>8 Mbps</option>
        </select>
        {!isCamera && sendInput && (
          <div className="segmented" role="group" aria-label="Mirroring interaction mode">
            <button type="button" className={!interactive ? "active" : ""} onClick={() => { setInteractive(false); setControlNotice(""); }}>
              View only
            </button>
            <button
              type="button"
              className={interactive ? "active" : ""}
              onClick={() => {
                setInteractive(true);
                setControlNotice("Interactive mode requested. Note: Android restricts system-wide touch injection without an approved OS Accessibility/HID role; unsupported actions report clearly.");
              }}
            >
              Interactive control
            </button>
          </div>
        )}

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

      {controlNotice && <div className="alert warn" role="status">{controlNotice}</div>}
      {error && <div className="alert danger" role="alert">{error}</div>}

      <div style={{ position: "relative", background: "#090b10", borderRadius: "var(--radius-md)", border: "1px solid var(--border)", overflow: "hidden", minHeight: 260, display: "grid", placeItems: "center" }}>
        <canvas
          ref={canvas}
          width={640}
          height={360}
          style={{ display: rendered ? "block" : "none", width: "100%", maxHeight: "62vh", objectFit: "contain", cursor: interactive && !isCamera ? "pointer" : "default", touchAction: "none" }}
          onPointerDown={e => {
            if (!interactive || isCamera || !sendInput || !canvas.current || !selected?.online) return;
            const c = canvas.current;
            const rect = c.getBoundingClientRect();
            const videoAspect = c.width / Math.max(1, c.height);
            const boxAspect = rect.width / Math.max(1, rect.height);
            let drawW = rect.width, drawH = rect.height, offsetX = 0, offsetY = 0;
            if (boxAspect > videoAspect) {
              drawW = rect.height * videoAspect;
              offsetX = (rect.width - drawW) / 2;
            } else {
              drawH = rect.width / videoAspect;
              offsetY = (rect.height - drawH) / 2;
            }
            const lx = e.clientX - rect.left - offsetX;
            const ly = e.clientY - rect.top - offsetY;
            if (lx < 0 || ly < 0 || lx > drawW || ly > drawH) return; // clicked black letterbox bar
            const nx = Math.round((lx / drawW) * 1000);
            const ny = Math.round((ly / drawH) * 1000);
            dragStartRef.current = { nx, ny };
            c.setPointerCapture(e.pointerId);
          }}
          onPointerUp={e => {
            if (!interactive || isCamera || !sendInput || !canvas.current || !selected?.online || !dragStartRef.current) return;
            const c = canvas.current;
            const rect = c.getBoundingClientRect();
            const videoAspect = c.width / Math.max(1, c.height);
            const boxAspect = rect.width / Math.max(1, rect.height);
            let drawW = rect.width, drawH = rect.height, offsetX = 0, offsetY = 0;
            if (boxAspect > videoAspect) {
              drawW = rect.height * videoAspect;
              offsetX = (rect.width - drawW) / 2;
            } else {
              drawH = rect.width / videoAspect;
              offsetY = (rect.height - drawH) / 2;
            }
            const lx = Math.max(0, Math.min(drawW, e.clientX - rect.left - offsetX));
            const ly = Math.max(0, Math.min(drawH, e.clientY - rect.top - offsetY));
            const nx = Math.round((lx / drawW) * 1000);
            const ny = Math.round((ly / drawH) * 1000);
            const start = dragStartRef.current;
            dragStartRef.current = null;
            const dist = Math.hypot(nx - start.nx, ny - start.ny);
            if (dist < 18) {
              void sendInput(target, "tap", nx, ny).catch(err => setControlNotice(err instanceof Error ? err.message : String(err)));
            } else {
              void sendInput(target, `swipe:${start.nx},${start.ny},${nx},${ny}`, 0, 0).catch(err => setControlNotice(err instanceof Error ? err.message : String(err)));
            }
          }}
          onWheel={e => {
            if (!interactive || isCamera || !sendInput || !selected?.online) return;
            e.preventDefault();
            const dy = e.deltaY > 0 ? -180 : 180;
            void sendInput(target, "scroll", 0, dy).catch(err => setControlNotice(err instanceof Error ? err.message : String(err)));
          }}
        />
        {!rendered && (
          <div style={{ textAlign: "center", padding: 32, color: "var(--text-muted)" }}>
            <MonitorPlay size={36} strokeWidth={1.4} style={{ marginBottom: 8 }} />
            <div style={{ fontSize: 13.5 }}>
              {live ? "Waiting for video frames from your device…" : "Select a device and click Mirror screen to begin."}
            </div>
          </div>
        )}
      </div>

      {interactive && !isCamera && sendInput && live && (
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
          <button type="button" className="btn btn-sm" onClick={() => void sendInput(target, "back", 0, 0).catch(err => setControlNotice(String(err)))}>Back</button>
          <button type="button" className="btn btn-sm" onClick={() => void sendInput(target, "home", 0, 0).catch(err => setControlNotice(String(err)))}>Home</button>
          <button type="button" className="btn btn-sm" onClick={() => void sendInput(target, "recents", 0, 0).catch(err => setControlNotice(String(err)))}>Recents</button>
          <input
            className="input"
            style={{ flex: 1, minWidth: 160 }}
            placeholder="Type into focused Android field…"
            value={mirrorText}
            onChange={e => setMirrorText(e.target.value)}
            onKeyDown={e => {
              if (e.key === "Enter" && mirrorText) {
                void sendInput(target, `text:${mirrorText}`, 0, 0).catch(err => setControlNotice(String(err)));
                setMirrorText("");
              }
            }}
          />
          <button
            type="button"
            className="btn btn-sm btn-primary"
            disabled={!mirrorText}
            onClick={() => {
              void sendInput(target, `text:${mirrorText}`, 0, 0).catch(err => setControlNotice(String(err)));
              setMirrorText("");
            }}
          >
            Type
          </button>
        </div>
      )}

      {sessionId && (
        <div style={{ display: "flex", gap: 16, flexWrap: "wrap", fontSize: 12.5, color: "var(--text-secondary)" }}>
          <span>Frames: {rendered}</span>
          <span>Queue: {queueDepth}</span>
          <span>Dropped: {session?.dropped_frames ?? 0}</span>
          {session?.state === "active" && <span>Bitrate: {throughput.toFixed(2)} Mbps</span>}
          {selected?.rtt_ms != null && <span>Latency: {selected.rtt_ms} ms</span>}
        </div>
      )}
    </div>
  );
}
