import { useEffect, useState } from "react";
import { Headphones, Mic, Shield, Video } from "lucide-react";
import type { MediaSession, RuntimeTrustedPeer } from "../../hooks/useUnifyAgent";
import { AudioStreamingPanel } from "../AudioStreamingPanel";
import { ScreenMirrorPanel } from "../ScreenMirrorPanel";
import { FriendlyErrorCard } from "../ui/Primitives";

export interface CameraStudioViewProps {
  peers: RuntimeTrustedPeer[];
  sessions: MediaSession[];
  requestCamera: (peerId: string, width: number, height: number, fps: number, bitrateKbps: number) => Promise<string>;
  requestMic: (peerId: string) => Promise<string>;
  requestPcAudio?: (peerId: string) => Promise<string>;
  packets: (sessionId: string) => Promise<ArrayBuffer>;
  stop: (sessionId: string) => Promise<void>;
  sendInput?: (peerId: string, action: string, dx: number, dy: number) => Promise<void>;
}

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
  "Unify Camera isn't installed on this PC yet. Phone camera preview works below — update or reinstall Unify Desktop to use your phone as a webcam in Zoom, Discord, Teams, and OBS.";

interface VirtualCameraStatus {
  dll_present: boolean;
  clsid_registered: boolean;
  session_active: boolean;
  details: string;
}

type TauriInvokeFn = <T = unknown>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
function getTauriInvoke(): TauriInvokeFn | null {
  const win = window as unknown as { __TAURI_INTERNALS__?: { invoke?: TauriInvokeFn } };
  return typeof win.__TAURI_INTERNALS__?.invoke === "function"
    ? win.__TAURI_INTERNALS__.invoke.bind(win.__TAURI_INTERNALS__)
    : null;
}

export function CameraStudioView({
  peers,
  sessions,
  requestCamera,
  requestMic,
  requestPcAudio,
  packets,
  stop,
  sendInput,
}: CameraStudioViewProps) {
  const [vcamStatus, setVcamStatus] = useState<VirtualCameraStatus | null>(null);
  const [enabling, setEnabling] = useState(false);
  const [enableError, setEnableError] = useState("");
  const [pcAudioBusy, setPcAudioBusy] = useState(false);
  const [pcAudioNotice, setPcAudioNotice] = useState("");

  const androidPeers = peers.filter(p => ["phone", "tablet", "android"].includes(p.device_type));
  const onlineAndroid = androidPeers.find(p => p.online);
  const camLive = sessions.some(s => s.kind === "android_camera" && s.state === "active");
  const micLive = sessions.some(s => s.kind === "wireless_mic" && s.state === "active");

  const loadStatus = async () => {
    const invoke = getTauriInvoke();
    if (!invoke) return;
    try {
      const s = await invoke<VirtualCameraStatus>("get_virtual_camera_status");
      setVcamStatus(s);
    } catch {
      // keep null gracefully outside Tauri runtime
    }
  };

  useEffect(() => {
    void loadStatus();
  }, [camLive]);

  const handleEnableCamera = async () => {
    const invoke = getTauriInvoke();
    if (!invoke || enabling) return;
    setEnabling(true);
    setEnableError("");
    try {
      await invoke("register_virtual_camera");
      await loadStatus();
    } catch (err) {
      setEnableError(err instanceof Error ? err.message : String(err));
    } finally {
      setEnabling(false);
    }
  };

  const handleStartPcAudio = async () => {
    if (!requestPcAudio || !onlineAndroid || pcAudioBusy) return;
    setPcAudioBusy(true);
    setPcAudioNotice("");
    setEnableError("");
    try {
      await requestPcAudio(onlineAndroid.peer_id);
      setPcAudioNotice(`Requested PC audio stream to ${onlineAndroid.name}.`);
    } catch (err) {
      setEnableError(err instanceof Error ? err.message : String(err));
    } finally {
      setPcAudioBusy(false);
    }
  };

  const needsSetup = vcamStatus !== null && !vcamStatus.clsid_registered && vcamStatus.dll_present;
  const missingDll = vcamStatus !== null && !vcamStatus.clsid_registered && !vcamStatus.dll_present;

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      {/* Virtual Camera Setup Banner OR Missing DLL Notice OR Sleek Ready Status Strip */}
      {missingDll ? (
        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: 12,
            padding: "14px 18px",
            borderRadius: 12,
            background: "var(--surface, #141417)",
            border: "1px solid var(--border, #26262b)",
          }}
        >
          <div
            style={{
              width: 38,
              height: 38,
              borderRadius: 10,
              background: "rgba(245, 158, 11, 0.14)",
              color: "#f59e0b",
              display: "grid",
              placeItems: "center",
              flexShrink: 0,
            }}
          >
            <Video size={19} />
          </div>
          <div>
            <div style={{ fontSize: 14, fontWeight: 600, color: "var(--text)" }}>
              Virtual webcam not installed
            </div>
            <div style={{ fontSize: 12.5, color: "var(--text-secondary)", marginTop: 1 }}>
              {MISSING_VCAM_COPY}
            </div>
          </div>
        </div>
      ) : needsSetup ? (
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 16,
            flexWrap: "wrap",
            padding: "14px 18px",
            borderRadius: 12,
            background: "linear-gradient(90deg, rgba(59, 130, 246, 0.14), rgba(37, 99, 235, 0.06))",
            border: "1px solid rgba(59, 130, 246, 0.38)",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 12, minWidth: 220, flex: 1 }}>
            <div
              style={{
                width: 38,
                height: 38,
                borderRadius: 10,
                background: "rgba(59, 130, 246, 0.2)",
                color: "var(--accent, #3B82F6)",
                display: "grid",
                placeItems: "center",
                flexShrink: 0,
              }}
            >
              <Shield size={19} />
            </div>
            <div>
              <div style={{ fontSize: 14, fontWeight: 600, color: "var(--text)" }}>
                Set up Unify Camera
              </div>
              <div style={{ fontSize: 12.5, color: "var(--text-secondary)", marginTop: 1 }}>
                Enable Unify Camera so Zoom, Discord, Teams, and OBS see your phone webcam.
              </div>
            </div>
          </div>

          <button
            type="button"
            className="btn btn-primary"
            style={{
              background: "var(--accent, #3B82F6)",
              borderColor: "var(--accent, #3B82F6)",
              color: "#fff",
              fontWeight: 600,
            }}
            disabled={enabling}
            onClick={() => void handleEnableCamera()}
          >
            <Shield size={14} />
            {enabling ? "Enabling…" : "Enable Unify Camera"}
          </button>
        </div>
      ) : (
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 12,
            flexWrap: "wrap",
            padding: "10px 14px",
            borderRadius: 10,
            background: "var(--surface, #141417)",
            border: "1px solid var(--border, #26262b)",
          }}
        >
          <div className="telemetry-strip">
            <span className="telemetry-pill">
              <span
                className="status-dot"
                style={{
                  background: vcamStatus?.clsid_registered
                    ? (vcamStatus.session_active || camLive ? "var(--connected, #22c55e)" : "var(--accent, #3B82F6)")
                    : "var(--text-muted)",
                }}
              />
              <Video size={13} style={{ color: "var(--text-secondary)" }} />
              Unify Camera:{" "}
              <strong>
                {vcamStatus?.clsid_registered
                  ? (vcamStatus.session_active || camLive ? "Live" : "Ready")
                  : "Unavailable"}
              </strong>
            </span>

            <span className="telemetry-pill">
              <span
                className="status-dot"
                style={{ background: micLive ? "var(--connected, #22c55e)" : "var(--text-muted)" }}
              />
              <Mic size={13} style={{ color: "var(--text-secondary)" }} />
              Microphone: <strong>{micLive ? "Live" : "Standby"}</strong>
            </span>
          </div>

          {requestPcAudio && onlineAndroid && (
            <button
              type="button"
              className="btn btn-sm"
              disabled={pcAudioBusy}
              onClick={() => void handleStartPcAudio()}
            >
              <Headphones size={13} />
              {pcAudioBusy ? "Sending…" : `Stream PC audio to ${onlineAndroid.name}`}
            </button>
          )}
        </div>
      )}

      {enableError && (
        isMissingVcamDllError(enableError) ? (
          <div className="alert warn" role="alert">
            {MISSING_VCAM_COPY}
          </div>
        ) : (
          <FriendlyErrorCard
            error={enableError}
            featureHint="Unify Camera setup"
            onRetry={needsSetup && !enabling ? () => void handleEnableCamera() : undefined}
          />
        )
      )}
      {pcAudioNotice && !enableError && <div className="alert ok" role="status">{pcAudioNotice}</div>}

      {/* Phone Camera Studio */}
      <ScreenMirrorPanel
        peers={peers}
        sessions={sessions}
        request={requestCamera}
        packets={packets}
        stop={stop}
        sendInput={sendInput}
        mode="camera"
      />

      {/* Wireless Microphone & PC Audio */}
      <AudioStreamingPanel
        peers={peers}
        sessions={sessions}
        request={requestMic}
        packets={packets}
        stop={stop}
      />
    </div>
  );
}
