import { useEffect, useRef, useState } from "react";
import { Camera, Check, Copy, Maximize2, MonitorPlay, Shield, Square, SwitchCamera, Video } from "lucide-react";
import type { MediaSession, RuntimeTrustedPeer } from "../hooks/useUnifyAgent";
import { parseMediaPacketBatch } from "../lib/binaryIpc";
import { FriendlyErrorCard } from "./ui/Primitives";

type TauriInvokeFn = <T = unknown>(cmd: string, args?: Record<string, unknown> | Uint8Array | ArrayBuffer) => Promise<T>;
function getTauriInvoke(): TauriInvokeFn | null {
  const win = window as unknown as { __TAURI_INTERNALS__?: { invoke?: TauriInvokeFn } };
  return typeof win.__TAURI_INTERNALS__?.invoke === "function"
    ? win.__TAURI_INTERNALS__.invoke.bind(win.__TAURI_INTERNALS__)
    : null;
}

interface Props {
  peers: RuntimeTrustedPeer[];
  sessions: MediaSession[];
  request: (peerId: string, width: number, height: number, fps: number, bitrateKbps: number) => Promise<string>;
  packets: (sessionId: string) => Promise<ArrayBuffer>;
  stop: (sessionId: string) => Promise<void>;
  sendInput?: (peerId: string, action: string, dx: number, dy: number) => Promise<void>;
  mode?: "mirror" | "camera";
}

interface VirtualCameraStatus {
  dll_present: boolean;
  clsid_registered: boolean;
  session_active: boolean;
  details: string;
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

/** Shared letterbox coordinate mapping so pointer-down and pointer-up never drift apart. */
function mapCanvasPointerToNormalized(
  canvas: HTMLCanvasElement,
  clientX: number,
  clientY: number,
  clamp: boolean,
): { nx: number; ny: number } | null {
  const rect = canvas.getBoundingClientRect();
  const videoAspect = canvas.width / Math.max(1, canvas.height);
  const boxAspect = rect.width / Math.max(1, rect.height);
  let drawW = rect.width;
  let drawH = rect.height;
  let offsetX = 0;
  let offsetY = 0;
  if (boxAspect > videoAspect) {
    drawW = rect.height * videoAspect;
    offsetX = (rect.width - drawW) / 2;
  } else {
    drawH = rect.width / videoAspect;
    offsetY = (rect.height - drawH) / 2;
  }
  let lx = clientX - rect.left - offsetX;
  let ly = clientY - rect.top - offsetY;
  if (clamp) {
    lx = Math.max(0, Math.min(drawW, lx));
    ly = Math.max(0, Math.min(drawH, ly));
  } else if (lx < 0 || ly < 0 || lx > drawW || ly > drawH) {
    return null;
  }
  return {
    nx: Math.round((lx / Math.max(1, drawW)) * 1000),
    ny: Math.round((ly / Math.max(1, drawH)) * 1000),
  };
}

type MirrorPreset = "low_latency" | "balanced" | "high_quality";
type CameraPreset = "cam_720_30" | "cam_1080_30" | "cam_1080_60";

function isMissingVcamDllError(raw: unknown): boolean {
  const msg = raw instanceof Error ? raw.message : String(raw ?? "");
  const lower = msg.toLowerCase();
  return (
    lower.includes("unify_vcam.dll") ||
    lower.includes("build-vcam.ps1") ||
    lower.includes("native/windows/virtual-camera") ||
    lower.includes("native\\windows\\virtual-camera")
  );
}

const MISSING_VCAM_COPY =
  "Unify Camera isn't installed on this PC yet. Phone camera preview works above — update or reinstall Unify Desktop to use your phone as a webcam in Zoom, Discord, Teams, and OBS.";

export function ScreenMirrorPanel({ peers, sessions, request, packets, stop, sendInput, mode = "mirror" }: Props) {
  const isCamera = mode === "camera";
  const androidPeers = peers.filter(peer => ["phone", "tablet", "android"].includes(peer.device_type));
  const [target, setTarget] = useState(() => androidPeers.find(p => p.online)?.peer_id ?? androidPeers[0]?.peer_id ?? "");
  const [preset, setPreset] = useState<MirrorPreset | CameraPreset>(isCamera ? "cam_1080_30" : "balanced");
  const [resolution, setResolution] = useState(isCamera ? 1080 : 720);
  const [fps, setFps] = useState(30);
  const [bitrate, setBitrate] = useState(isCamera ? 6000 : 2500);
  const [flipping, setFlipping] = useState(false);
  const [interactive, setInteractive] = useState(false);
  const [controlNotice, setControlNotice] = useState("");
  const [mirrorText, setMirrorText] = useState("");
  const [copiedChip, setCopiedChip] = useState<string | null>(null);
  const dragStartRef = useRef<{ nx: number; ny: number } | null>(null);
  const [sessionId, setSessionId] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [rendered, setRendered] = useState(0);
  const [throughput, setThroughput] = useState(0);
  const [queueDepth, setQueueDepth] = useState(0);
  const [vcamStatus, setVcamStatus] = useState<VirtualCameraStatus | null>(null);
  const [vcamEnabling, setVcamEnabling] = useState(false);
  const [vcamError, setVcamError] = useState("");
  const [showAdvanced, setShowAdvanced] = useState(false);
  const canvas = useRef<HTMLCanvasElement>(null);
  const vcamCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const vcamBusyRef = useRef(false);
  const vcamLastPushRef = useRef(0);
  const operations = useRef({ packets, stop });
  operations.current = { packets, stop };

  const refreshVcamStatus = async () => {
    const invoke = getTauriInvoke();
    if (!invoke) return;
    try {
      const s = await invoke<VirtualCameraStatus>("get_virtual_camera_status");
      setVcamStatus(s);
    } catch {
      // ignore unavailable status command
    }
  };

  useEffect(() => {
    if (!isCamera) return;
    const invoke = getTauriInvoke();
    if (!invoke) return;
    let active = true;
    invoke<VirtualCameraStatus>("get_virtual_camera_status")
      .then(s => { if (active) setVcamStatus(s); })
      .catch(() => {});
    return () => { active = false; };
  }, [isCamera, sessionId]);

  const enableVirtualCamera = async () => {
    const invoke = getTauriInvoke();
    if (!invoke || vcamEnabling) return;
    setVcamEnabling(true);
    setVcamError("");
    try {
      await invoke("register_virtual_camera");
      await refreshVcamStatus();
    } catch (err) {
      setVcamError(err instanceof Error ? err.message : String(err));
    } finally {
      setVcamEnabling(false);
    }
  };

  const selected = peers.find(peer => peer.peer_id === target);
  const session = sessions.find(entry => entry.session_id === sessionId && entry.direction === "viewer" && entry.kind === (isCamera ? "android_camera" : "android_mirror"));
  const ended = session?.state === "stopped" || session?.state === "failed";
  const decoderAvailable = typeof VideoDecoder !== "undefined" && window.isSecureContext;
  const live = sessionId !== "" && !ended;

  // Automatically pick the first online Android peer when target is empty or offline and a peer comes online.
  const onlineAndroidKey = androidPeers.filter(p => p.online).map(p => p.peer_id).join(",");
  const allAndroidKey = androidPeers.map(p => p.peer_id).join(",");
  useEffect(() => {
    if (live) return;
    const current = androidPeers.find(p => p.peer_id === target);
    if (current?.online) return;
    const firstOnline = androidPeers.find(p => p.online);
    if (firstOnline) {
      setTarget(firstOnline.peer_id);
    } else if (!current && androidPeers.length > 0) {
      setTarget(androidPeers[0].peer_id);
    }
  }, [onlineAndroidKey, allAndroidKey, target, live]);

  const handleFlipCamera = async () => {
    if (!target || !selected?.online || flipping) return;
    setFlipping(true);
    setControlNotice("");
    setError("");
    try {
      if (sendInput) {
        await sendInput(target, "camera_flip", 0, 0);
      } else {
        const invoke = getTauriInvoke();
        if (!invoke) {
          throw new Error("Desktop runtime unavailable");
        }
        await invoke("send_input_to_peer", {
          peerIdHex: target,
          action: "camera_flip",
          dx: 0,
          dy: 0,
        });
      }
      setControlNotice("Switched camera (Front ↔ Back).");
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setFlipping(false);
    }
  };

  const copyLabel = (value: string) => {
    void navigator.clipboard?.writeText(value).catch(() => {});
    setCopiedChip(value);
    window.setTimeout(() => setCopiedChip(prev => (prev === value ? null : prev)), 1600);
  };

  useEffect(() => {
    if (!sessionId || !decoderAvailable || ended) return;
    let cancelled = false;
    let timer = 0;
    let rafId = 0;
    let pendingFrame: VideoFrame | null = null;
    let lastSequence: number | undefined;
    let needsKey = true;
    let decoder: VideoDecoder | undefined;
    let lastCodec = "";
    let frameCount = 0;
    let lastReport = 0;
    let measuredBytes = 0;
    let lastRateAt = performance.now();
    const ctx = canvas.current?.getContext("2d", { desynchronized: true });
    const invoke = getTauriInvoke();
    let vcamActive = false;
    if (isCamera && invoke) {
      void invoke<string>("start_virtual_camera", { friendlyName: "Unify Camera" })
        .then(() => {
          if (!cancelled) {
            vcamActive = true;
            setVcamStatus(prev => prev ? { ...prev, session_active: true, clsid_registered: true } : prev);
          } else {
            void invoke("stop_virtual_camera").catch(() => {});
          }
        })
        .catch(() => {});
    }

    const pushToVirtualCamera = (frame: VideoFrame) => {
      if (!isCamera || !vcamActive || !invoke || vcamBusyRef.current) return;
      const now = performance.now();
      if (now - vcamLastPushRef.current < 32) return;
      const targetW = frame.displayWidth >= 1600 ? 1280 : (frame.displayWidth & ~1);
      const targetH = frame.displayWidth >= 1600
        ? Math.round((frame.displayHeight * 1280) / Math.max(1, frame.displayWidth)) & ~1
        : (frame.displayHeight & ~1);
      if (targetW < 2 || targetH < 2 || targetW > 1920 || targetH > 1080) return;
      if (!vcamCanvasRef.current) vcamCanvasRef.current = document.createElement("canvas");
      const off = vcamCanvasRef.current;
      if (off.width !== targetW || off.height !== targetH) {
        off.width = targetW;
        off.height = targetH;
      }
      const octx = off.getContext("2d", { willReadFrequently: true });
      if (!octx) return;
      octx.drawImage(frame, 0, 0, targetW, targetH);
      const img = octx.getImageData(0, 0, targetW, targetH);
      const payload = new Uint8Array(16 + img.data.byteLength);
      const dv = new DataView(payload.buffer);
      dv.setUint32(0, targetW, true);
      dv.setUint32(4, targetH, true);
      dv.setBigInt64(8, BigInt(Math.round(now * 10_000)), true);
      payload.set(img.data, 16);
      vcamBusyRef.current = true;
      vcamLastPushRef.current = now;
      void invoke("push_virtual_camera_frame", payload)
        .catch(() => {})
        .finally(() => { vcamBusyRef.current = false; });
    };

    const scheduleDraw = (frame: VideoFrame) => {
      if (pendingFrame) {
        pendingFrame.close();
      }
      pendingFrame = frame;
      if (rafId) return;
      rafId = window.requestAnimationFrame(() => {
        rafId = 0;
        const current = pendingFrame;
        pendingFrame = null;
        if (!current) return;
        if (!cancelled && ctx && canvas.current) {
          if (canvas.current.width !== current.displayWidth || canvas.current.height !== current.displayHeight) {
            canvas.current.width = current.displayWidth;
            canvas.current.height = current.displayHeight;
          }
          ctx.drawImage(current, 0, 0);
          pushToVirtualCamera(current);
          frameCount++;
          const now = performance.now();
          if (now - lastReport > 400) {
            setRendered(frameCount);
            lastReport = now;
          }
        }
        current.close();
      });
    };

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
          measuredBytes = 0;
          lastRateAt = now;
        }
        for (const packet of batch) {
          const { sequence, timestampUs: timestamp, keyFrame: key, payload: encoded } = packet;
          if (lastSequence !== undefined && sequence !== lastSequence + 1) {
            needsKey = true;
          }
          if ((decoder?.decodeQueueSize ?? 0) > 12) {
            decoder?.close();
            decoder = undefined;
            needsKey = true;
          }
          lastSequence = sequence;
          if (needsKey && !key) continue;
          if (key) {
            const codec = avcCodec(encoded) ?? lastCodec;
            if (!codec) continue;
            if (!decoder || decoder.state === "closed" || codec !== lastCodec) {
              if (decoder && decoder.state !== "closed") decoder.close();
              decoder = new VideoDecoder({
                output: frame => {
                  if (cancelled) {
                    frame.close();
                    return;
                  }
                  scheduleDraw(frame);
                },
                error: failure => {
                  if (!cancelled) {
                    setError(`Video decoder: ${failure.message}`);
                    needsKey = true;
                    decoder = undefined;
                  }
                },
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
        if (!cancelled) {
          setError(failure instanceof Error ? failure.message : String(failure));
          void operations.current.stop(sessionId);
        }
      }
    }
    void pump();
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
      if (rafId) window.cancelAnimationFrame(rafId);
      if (pendingFrame) {
        pendingFrame.close();
        pendingFrame = null;
      }
      if (decoder && decoder.state !== "closed") decoder.close();
      if (isCamera && invoke) {
        void invoke("stop_virtual_camera").catch(() => {});
        vcamActive = false;
      }
      void operations.current.stop(sessionId);
      ctx?.clearRect(0, 0, canvas.current?.width ?? 0, canvas.current?.height ?? 0);
    };
  }, [sessionId, decoderAvailable, ended]);

  async function start() {
    if (!selected?.online || busy || !decoderAvailable) return;
    setBusy(true);
    setError("");
    setRendered(0);
    try {
      setSessionId(await request(target, resolution === 1080 ? 1920 : 1280, resolution, fps, bitrate));
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : String(failure));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div
      className="card"
      style={{
        display: "flex",
        flexDirection: "column",
        gap: 14,
        background: "var(--surface, #141417)",
        borderColor: "var(--border, #26262b)",
      }}
      aria-live="polite"
    >
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
        <div>
          <h3 className="section-heading">{isCamera ? "Phone camera" : "Screen mirroring"}</h3>
          <p className="page-subtitle" style={{ fontSize: 13 }}>
            {isCamera
              ? "Stream live H.264 video from your phone or tablet camera over encrypted Wi-Fi."
              : "Your phone or tablet will prompt for capture permission and show an active Stop control."}
          </p>
        </div>
        {sessionId && (
          <span className={`pill ${session?.state === "active" ? "ok" : session?.state === "failed" ? "danger" : "info"}`}>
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
          <option value="">Select phone or tablet</option>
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
            if (isCamera) {
              const next = e.target.value as CameraPreset;
              setPreset(next);
              if (next === "cam_720_30") { setResolution(720); setFps(30); setBitrate(4000); }
              else if (next === "cam_1080_30") { setResolution(1080); setFps(30); setBitrate(6000); }
              else { setResolution(1080); setFps(60); setBitrate(8000); }
            } else {
              const next = e.target.value as MirrorPreset;
              setPreset(next);
              if (next === "low_latency") { setResolution(480); setFps(30); setBitrate(1500); }
              else if (next === "balanced") { setResolution(720); setFps(30); setBitrate(2500); }
              else { setResolution(1080); setFps(30); setBitrate(6000); }
            }
          }}
        >
          {isCamera ? (
            <>
              <option value="cam_720_30">720p · 30</option>
              <option value="cam_1080_30">1080p · 30 (Recommended)</option>
              <option value="cam_1080_60">1080p · 60</option>
            </>
          ) : (
            <>
              <option value="low_latency">Low Latency</option>
              <option value="balanced">Balanced</option>
              <option value="high_quality">High Quality</option>
            </>
          )}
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
                setControlNotice("Interactive mode enabled. Android requires an approved Accessibility/HID role for system-wide touch injection.");
              }}
            >
              Interactive control
            </button>
          </div>
        )}

        <button
          type="button"
          className="btn btn-sm btn-ghost"
          onClick={() => setShowAdvanced(v => !v)}
        >
          {showAdvanced ? "Hide advanced" : "Advanced"}
        </button>

        {!live ? (
          <button
            type="button"
            className="btn btn-primary"
            style={{ background: "var(--accent, #3B82F6)", borderColor: "var(--accent, #3B82F6)", color: "#fff" }}
            disabled={busy || !selected?.online || !decoderAvailable}
            onClick={() => void start()}
          >
            {isCamera ? <Camera size={14} /> : <MonitorPlay size={14} />}
            {isCamera ? "Start camera" : "Mirror screen"}
          </button>
        ) : (
          <button type="button" className="btn btn-danger" onClick={() => { void stop(sessionId); setSessionId(""); setRendered(0); }}>
            <Square size={13} /> Stop
          </button>
        )}
        {isCamera && (
          <button
            type="button"
            className="btn"
            title={live ? "Switch between Front and Back camera" : "Start the camera to switch between Front and Back"}
            disabled={!live || !selected?.online || flipping}
            onClick={() => void handleFlipCamera()}
          >
            <SwitchCamera size={14} />
            {flipping ? "Flipping…" : "Flip (Front ↔ Back)"}
          </button>
        )}
        <button type="button" className="btn" disabled={!rendered} onClick={() => void canvas.current?.requestFullscreen()}>
          <Maximize2 size={14} /> Fullscreen
        </button>
      </div>

      {showAdvanced && (
        <div
          style={{
            display: "flex",
            gap: 8,
            flexWrap: "wrap",
            alignItems: "center",
            padding: "10px 12px",
            borderRadius: 10,
            background: "rgba(9, 9, 11, 0.55)",
            border: "1px solid var(--border, #26262b)",
          }}
        >
          <span style={{ fontSize: 12, color: "var(--text-muted)", marginRight: 4 }}>Advanced:</span>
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
        </div>
      )}

      {controlNotice && <div className={`alert ${isCamera ? "ok" : "warn"}`} role="status">{controlNotice}</div>}
      {error && (
        <FriendlyErrorCard
          error={error}
          peerName={selected?.name}
          featureHint={isCamera ? "Phone camera" : "Screen mirroring"}
          onRetry={selected?.online && !busy && decoderAvailable ? () => void start() : undefined}
        />
      )}

      <div
        style={{
          position: "relative",
          background: "#09090B",
          borderRadius: "var(--radius-md)",
          border: "1px solid var(--border, #26262b)",
          overflow: "hidden",
          minHeight: isCamera ? 320 : 300,
          display: "grid",
          placeItems: "center",
        }}
      >
        <canvas
          ref={canvas}
          width={640}
          height={360}
          style={{
            display: rendered ? "block" : "none",
            width: "100%",
            maxHeight: "62vh",
            objectFit: "contain",
            cursor: interactive && !isCamera ? "pointer" : "default",
            touchAction: "none",
          }}
          onPointerDown={e => {
            if (!interactive || isCamera || !sendInput || !canvas.current || !selected?.online) return;
            const coords = mapCanvasPointerToNormalized(canvas.current, e.clientX, e.clientY, false);
            if (!coords) return;
            dragStartRef.current = coords;
            canvas.current.setPointerCapture(e.pointerId);
          }}
          onPointerUp={e => {
            if (!interactive || isCamera || !sendInput || !canvas.current || !selected?.online || !dragStartRef.current) return;
            const end = mapCanvasPointerToNormalized(canvas.current, e.clientX, e.clientY, true);
            const startCoords = dragStartRef.current;
            dragStartRef.current = null;
            if (!end) return;
            const dist = Math.hypot(end.nx - startCoords.nx, end.ny - startCoords.ny);
            if (dist < 18) {
              void sendInput(target, "tap", end.nx, end.ny).catch(err => setControlNotice(err instanceof Error ? err.message : String(err)));
            } else {
              void sendInput(target, `swipe:${startCoords.nx},${startCoords.ny},${end.nx},${end.ny}`, 0, 0).catch(err => setControlNotice(err instanceof Error ? err.message : String(err)));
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
          <div style={{ textAlign: "center", padding: 36, color: "var(--text-muted)" }}>
            {isCamera
              ? <Camera size={36} strokeWidth={1.4} style={{ marginBottom: 10, color: "var(--accent, #3B82F6)", opacity: 0.8 }} />
              : <MonitorPlay size={36} strokeWidth={1.4} style={{ marginBottom: 10, color: "var(--accent, #3B82F6)", opacity: 0.8 }} />}
            <div style={{ fontSize: 13.5, color: "var(--text-secondary)" }}>
              {live
                ? (isCamera ? "Waiting for camera frames from your phone…" : "Waiting for video frames from your device…")
                : (isCamera ? "Select a phone and click Start camera" : "Select a device and click Mirror screen to begin.")}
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
        <div className="telemetry-strip">
          <span className="telemetry-pill">Frames <strong>{rendered}</strong></span>
          <span className="telemetry-pill">Queue <strong>{queueDepth}</strong></span>
          <span className="telemetry-pill">Dropped <strong>{session?.dropped_frames ?? 0}</strong></span>
          {session?.state === "active" && (
            <span className="telemetry-pill">Bitrate <strong>{throughput.toFixed(2)} Mbps</strong></span>
          )}
          {selected?.rtt_ms != null && (
            <span className="telemetry-pill">Latency <strong>{selected.rtt_ms} ms</strong></span>
          )}
        </div>
      )}

      {/* DroidCam-style Studio Helper Card */}
      {isCamera && (
        <div
          className="studio-helper-card"
          style={{
            background: "var(--surface-elevated, #202024)",
            borderColor: "var(--border, #2c2c32)",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8, flexWrap: "wrap" }}>
            <div style={{ display: "flex", alignItems: "center", gap: 8, fontWeight: 600, fontSize: 13.5 }}>
              <Video size={15} style={{ color: "var(--accent, #3B82F6)" }} />
              Use in Zoom, Discord &amp; Teams
            </div>
            {vcamStatus && (
              <span
                className={`pill ${vcamStatus.clsid_registered ? (vcamStatus.session_active ? "ok" : "info") : vcamStatus.dll_present ? "warn" : "neutral"}`}
                style={{ fontSize: 11.5 }}
              >
                <span className={`status-dot ${vcamStatus.clsid_registered ? "online" : vcamStatus.dll_present ? "paused" : "offline"}`} />
                {vcamStatus.clsid_registered
                  ? (vcamStatus.session_active ? "Unify Camera live" : "Unify Camera ready")
                  : vcamStatus.dll_present
                    ? "Setup needed"
                    : "Not installed"}
              </span>
            )}
          </div>

          {vcamStatus && !vcamStatus.clsid_registered && (
            <div
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                gap: 12,
                flexWrap: "wrap",
                padding: "10px 12px",
                borderRadius: "var(--radius-sm)",
                background: "rgba(59, 130, 246, 0.08)",
                border: "1px solid rgba(59, 130, 246, 0.28)",
              }}
            >
              <span style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                {vcamStatus.dll_present
                  ? "Enable Unify Camera so Zoom, Discord, Teams, and OBS see your phone webcam."
                  : MISSING_VCAM_COPY}
              </span>
              {vcamStatus.dll_present && (
                <button
                  type="button"
                  className="btn btn-primary btn-sm"
                  style={{ background: "var(--accent, #3B82F6)", borderColor: "var(--accent, #3B82F6)", color: "#fff" }}
                  disabled={vcamEnabling}
                  onClick={() => void enableVirtualCamera()}
                >
                  <Shield size={13} />
                  {vcamEnabling ? "Enabling…" : "Enable Unify Camera"}
                </button>
              )}
            </div>
          )}

          {vcamError && (
            isMissingVcamDllError(vcamError) ? (
              <div className="alert warn" role="alert">
                {MISSING_VCAM_COPY}
              </div>
            ) : (
              <FriendlyErrorCard
                error={vcamError}
                featureHint="Unify Virtual Camera"
                onRetry={!vcamEnabling && vcamStatus?.dll_present ? () => void enableVirtualCamera() : undefined}
              />
            )
          )}

          <div className="studio-helper-steps">
            <div className="studio-step" style={{ background: "var(--surface, #141417)" }}>
              <span className="studio-step-num" style={{ background: "rgba(59, 130, 246, 0.14)", color: "var(--accent, #3B82F6)" }}>1</span>
              <div>
                Start your phone camera above, then open your meeting app&apos;s <strong>Video settings</strong>.
              </div>
            </div>
            <div className="studio-step" style={{ background: "var(--surface, #141417)" }}>
              <span className="studio-step-num" style={{ background: "rgba(59, 130, 246, 0.14)", color: "var(--accent, #3B82F6)" }}>2</span>
              <div>
                Choose{" "}
                <button type="button" className="copy-chip" onClick={() => copyLabel("Unify Camera")}>
                  {copiedChip === "Unify Camera" ? <Check size={11} /> : <Copy size={11} />}
                  Unify Camera
                </button>{" "}
                as your webcam source.
              </div>
            </div>
            <div className="studio-step" style={{ background: "var(--surface, #141417)" }}>
              <span className="studio-step-num" style={{ background: "rgba(59, 130, 246, 0.14)", color: "var(--accent, #3B82F6)" }}>3</span>
              <div>
                For phone audio too, pick{" "}
                <button type="button" className="copy-chip" onClick={() => copyLabel("CABLE Output")}>
                  {copiedChip === "CABLE Output" ? <Check size={11} /> : <Copy size={11} />}
                  CABLE Output
                </button>{" "}
                in Microphone settings.
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
