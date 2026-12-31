import { useEffect, useRef, useState } from "react";
import type { MediaSession, RuntimeTrustedPeer } from "../hooks/useUnifyAgent";

interface Props {
  peers: RuntimeTrustedPeer[];
  sessions: MediaSession[];
  request: (peerId: string, width: number, height: number, fps: number, bitrateKbps: number) => Promise<string>;
  packets: (sessionId: string) => Promise<ArrayBuffer>;
  stop: (sessionId: string) => Promise<void>;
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

export function ScreenMirrorPanel({ peers, sessions, request, packets, stop }: Props) {
  const [target, setTarget] = useState("");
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
  const session = sessions.find(entry => entry.session_id === sessionId && entry.direction === "viewer");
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
        const bytes = await operations.current.packets(sessionId);
        if (cancelled) return;
        measuredBytes += bytes.byteLength;
        const now = performance.now();
        if (now - lastRateAt >= 1000) {
          setThroughput(measuredBytes * 8 / ((now - lastRateAt) * 1000));
          measuredBytes = 0; lastRateAt = now;
        }
        const view = new DataView(bytes);
        let offset = 0;
        while (offset + 21 <= view.byteLength) {
          const length = view.getUint32(offset, true);
          const sequence = Number(view.getBigUint64(offset + 4, true));
          const timestamp = Number(view.getBigUint64(offset + 12, true));
          const key = view.getUint8(offset + 20) !== 0;
          offset += 21;
          if (!length || offset + length > view.byteLength) throw new Error("Invalid video packet received");
          const encoded = new Uint8Array(bytes, offset, length);
          offset += length;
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
          decoder?.decode(new EncodedVideoChunk({ type: key ? "key" : "delta", timestamp, data: encoded }));
        }
        animation = requestAnimationFrame(() => void pump());
      } catch (failure) {
        if (!cancelled) { setError(String(failure)); void operations.current.stop(sessionId); }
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
    catch (failure) { setError(String(failure)); }
    finally { setBusy(false); }
  }

  return <section className="card" aria-live="polite">
    <h2>Mirror Android screen</h2>
    <p>Request a screen-sharing session. Android presents its system capture consent and provides a local Stop control.</p>
    {!decoderAvailable && <p role="alert">This WebView2 runtime does not expose a secure WebCodecs decoder.</p>}
    <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
      <select aria-label="Source device" value={target} disabled={live || busy} onChange={event => setTarget(event.target.value)}>
        <option value="">Select Android device</option>
        {peers.filter(peer => ["phone", "tablet", "android"].includes(peer.device_type)).map(peer => <option key={peer.peer_id} value={peer.peer_id}>{peer.name} · {peer.online ? "Online" : "Offline"}</option>)}
      </select>
      <select aria-label="Resolution" value={resolution} disabled={live || busy} onChange={event => setResolution(Number(event.target.value))}><option value={720}>720p</option><option value={1080}>1080p</option></select>
      <select aria-label="Frame rate" value={fps} disabled={live || busy} onChange={event => setFps(Number(event.target.value))}><option value={15}>15 FPS</option><option value={20}>20 FPS</option><option value={30}>30 FPS</option></select>
      <select aria-label="Bitrate" value={bitrate} disabled={live || busy} onChange={event => setBitrate(Number(event.target.value))}><option value={1000}>1 Mbps</option><option value={2000}>2 Mbps</option><option value={4000}>4 Mbps</option><option value={8000}>8 Mbps</option></select>
      <button disabled={live || busy || !selected?.online || !decoderAvailable} onClick={() => void start()}>Request screen</button>
      <button disabled={!sessionId} onClick={() => { void stop(sessionId); setSessionId(""); setRendered(0); }}>Stop</button>
      <button disabled={!rendered} onClick={() => void canvas.current?.requestFullscreen()}>Fullscreen</button>
    </div>
    {error && <p role="alert">{error}</p>}
    {sessionId && <p>{session?.state === "active" ? "Streaming" : session?.state === "stopped" ? "Session ended" : "Waiting for Android approval"} · {rendered} frames displayed · {session?.dropped_frames ?? 0} transport drops {session?.state === "active" && `· ${throughput.toFixed(2)} Mbps · peer RTT ${selected?.rtt_ms ?? "unavailable"} ms`}</p>}
    <canvas ref={canvas} width={640} height={360} style={{ display: "block", width: "100%", maxHeight: "65vh", objectFit: "contain", background: "#10131a", marginTop: 12 }} />
  </section>;
}
