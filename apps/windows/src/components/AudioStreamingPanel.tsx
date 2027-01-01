import { useCallback, useEffect, useRef, useState } from "react";
import { Headphones, Mic, RefreshCw, ShieldCheck, Square, Volume2, VolumeX } from "lucide-react";
import type { MediaSession, RuntimeTrustedPeer } from "../hooks/useUnifyAgent";
import { parseMediaPacketBatch } from "../lib/binaryIpc";
import { FriendlyErrorCard } from "./ui/Primitives";

type TauriInvokeFn = <T = unknown>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
function getTauriInvoke(): TauriInvokeFn | null {
  const win = window as unknown as { __TAURI_INTERNALS__?: { invoke?: TauriInvokeFn } };
  return typeof win.__TAURI_INTERNALS__?.invoke === "function"
    ? win.__TAURI_INTERNALS__.invoke.bind(win.__TAURI_INTERNALS__)
    : null;
}

interface Props {
  peers: RuntimeTrustedPeer[];
  sessions: MediaSession[];
  request: (peer: string) => Promise<string>;
  approve?: (session: string) => Promise<void>;
  packets: (session: string) => Promise<ArrayBuffer>;
  stop: (session: string) => Promise<void>;
}

const SINK_LABEL_KEY = "unify.audio.sink_label.v1";

export function AudioStreamingPanel({ peers, sessions, request, approve, packets, stop }: Props) {
  const androidPeers = peers.filter(peer => ["phone", "tablet", "android"].includes(peer.device_type.toLowerCase()));
  const [target, setTarget] = useState(() => androidPeers.find(p => p.online)?.peer_id ?? androidPeers[0]?.peer_id ?? "");
  const hasOnlineAndroid = androidPeers.some(p => p.online);

  useEffect(() => {
    const valid = target && androidPeers.some(p => p.peer_id === target);
    const currentOnline = valid && androidPeers.some(p => p.peer_id === target && p.online);
    const preferred = androidPeers.find(p => p.online)?.peer_id ?? androidPeers[0]?.peer_id ?? "";
    if ((!valid || !currentOnline) && preferred && preferred !== target && (!valid || hasOnlineAndroid)) {
      setTarget(preferred);
    } else if (!valid && !preferred && target) {
      setTarget("");
    }
  }, [androidPeers, hasOnlineAndroid, target]);
  const [busy, setBusy] = useState(false);
  const [sessionId, setSessionId] = useState("");
  const [status, setStatus] = useState("");
  const [error, setError] = useState("");
  const [gain, setGain] = useState(0.8);
  const [muted, setMuted] = useState(false);
  const [latency, setLatency] = useState(100);
  const [sinkId, setSinkId] = useState("");
  const [outputDevices, setOutputDevices] = useState<Array<{ deviceId: string; label: string }>>([]);
  const [labelsMissing, setLabelsMissing] = useState(false);
  const [vbCableFound, setVbCableFound] = useState(false);
  const [detectingLabels, setDetectingLabels] = useState(false);
  const [monitorSpeakers, setMonitorSpeakers] = useState(false);
  const [defaultAudio, setDefaultAudio] = useState<{
    console_playback: string | null;
    comms_playback: string | null;
    suggested_real_speaker: string | null;
    any_hijacked: boolean;
    note: string;
  } | null>(null);
  const [restoringSpeakers, setRestoringSpeakers] = useState(false);

  const checkDefaultAudio = useCallback(async () => {
    const invoke = getTauriInvoke();
    if (!invoke) return;
    try {
      const s = await invoke<{
        console_playback: string | null;
        comms_playback: string | null;
        suggested_real_speaker: string | null;
        any_hijacked: boolean;
        note: string;
      }>("get_default_audio_status");
      setDefaultAudio(s);
    } catch { /* ignore */ }
  }, []);

  useEffect(() => {
    void checkDefaultAudio();
  }, [checkDefaultAudio]);

  const handleRestoreSpeakers = async () => {
    const invoke = getTauriInvoke();
    if (!invoke) return;
    setRestoringSpeakers(true);
    setError("");
    try {
      const updated = await invoke<{
        console_playback: string | null;
        comms_playback: string | null;
        suggested_real_speaker: string | null;
        any_hijacked: boolean;
        note: string;
      }>("restore_real_speakers");
      setDefaultAudio(updated);
      setStatus(
        updated.suggested_real_speaker
          ? `Restored "${updated.suggested_real_speaker}" as your default speaker.`
          : "Default speaker restored.",
      );
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setRestoringSpeakers(false);
    }
  };

  const loadSinks = useCallback(async () => {
    if (!navigator.mediaDevices?.enumerateDevices) return;
    try {
      const list = await navigator.mediaDevices.enumerateDevices();
      const rawOuts = list.filter(d => d.kind === "audiooutput");
      const hasBlankLabels = rawOuts.length > 0 && rawOuts.every(d => !d.label);
      setLabelsMissing(hasBlankLabels);
      const outs = rawOuts.map((d, idx) => ({
        deviceId: d.deviceId,
        label: d.label || `Audio output ${idx + 1} (label hidden)`,
      }));
      setOutputDevices(outs);
      const cable = outs.find(d => /cable input|vb-audio/i.test(d.label));
      setVbCableFound(Boolean(cable));
      let savedLabel = "";
      try { savedLabel = localStorage.getItem(SINK_LABEL_KEY) ?? ""; } catch { /* ignore */ }
      setSinkId(current => {
        if (current && outs.some(o => o.deviceId === current)) return current;
        if (savedLabel) {
          const matched = outs.find(o => o.label === savedLabel);
          if (matched) return matched.deviceId;
        }
        return cable ? cable.deviceId : "";
      });
    } catch { /* ignore */ }
  }, []);

  useEffect(() => {
    void loadSinks();
    const md = navigator.mediaDevices;
    if (!md?.addEventListener) return;
    md.addEventListener("devicechange", loadSinks);
    return () => md.removeEventListener("devicechange", loadSinks);
  }, [loadSinks]);

  const unlockDeviceLabels = async () => {
    if (!navigator.mediaDevices?.getUserMedia) {
      await loadSinks();
      return;
    }
    setDetectingLabels(true);
    setError("");
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      for (const track of stream.getTracks()) track.stop();
      await loadSinks();
      setStatus("Audio device labels refreshed.");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setDetectingLabels(false);
    }
  };

  const context = useRef<AudioContext | undefined>(undefined);
  const output = useRef<GainNode | undefined>(undefined);
  const operations = useRef({ packets, stop });
  operations.current = { packets, stop };
  const settings = useRef({ gain, muted, latency });
  settings.current = { gain, muted, latency };
  const source = sessions.find(s => s.direction === "source" && s.kind === "windows_audio");
  const microphone = sessions.find(s => s.session_id === sessionId && s.kind === "wireless_mic");
  const ended = microphone?.state === "stopped" || microphone?.state === "failed";
  const selected = peers.find(peer => peer.peer_id === target);
  const sourcePeer = peers.find(peer => peer.peer_id === source?.peer_id);
  const [played, setPlayed] = useState(0);

  useEffect(() => {
    if (output.current && context.current) output.current.gain.setTargetAtTime(muted ? 0 : gain, context.current.currentTime, 0.02);
  }, [gain, muted]);

  useEffect(() => {
    if (!sessionId || ended || !context.current || !output.current) return;
    const audio = context.current;
    const node = output.current;
    let stopped = false;
    let nextTime = audio.currentTime + settings.current.latency / 1000;
    let timer = 0;
    const scheduled = new Set<AudioBufferSourceNode>();
    let samplesPlayed = 0;
    let lastReport = 0;
    async function pump() {
      if (stopped) return;
      try {
        const rawBytes = await operations.current.packets(sessionId);
        if (stopped) return;
        const batch = parseMediaPacketBatch(rawBytes, { exactPayloadLength: 1920, label: "mono PCM audio" });
        for (const packet of batch) {
          if (nextTime < audio.currentTime) nextTime = audio.currentTime + settings.current.latency / 1000;
          if (nextTime - audio.currentTime > 0.35) continue;
          const buffer = audio.createBuffer(1, 960, 48000);
          const channel = buffer.getChannelData(0);
          const pcmView = new DataView(packet.payload.buffer, packet.payload.byteOffset, packet.payload.byteLength);
          for (let i = 0; i < channel.length; i++) channel[i] = pcmView.getInt16(i * 2, true) / 32768;
          const player = audio.createBufferSource();
          player.buffer = buffer;
          player.connect(node);
          scheduled.add(player);
          player.onended = () => { scheduled.delete(player); player.disconnect(); };
          player.start(nextTime);
          nextTime += buffer.duration;
          samplesPlayed += channel.length;
        }
        if (performance.now() - lastReport > 500) {
          setPlayed(samplesPlayed);
          lastReport = performance.now();
        }
        timer = window.setTimeout(() => void pump(), 20);
      } catch (err) {
        if (!stopped) {
          setError(err instanceof Error ? err.message : String(err));
          void operations.current.stop(sessionId);
        }
      }
    }
    void pump();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
      for (const player of scheduled) { try { player.stop(); } catch { /* already ended */ } player.disconnect(); }
      void operations.current.stop(sessionId);
      void audio.close();
      if (context.current === audio) { context.current = undefined; output.current = undefined; }
    };
  }, [sessionId, ended]);

  async function listenMic() {
    if (!selected?.online) return;
    setBusy(true);
    setStatus("");
    setError("");
    setPlayed(0);
    try {
      if (!sinkId && !monitorSpeakers) {
        throw new Error(
          vbCableFound
            ? "Select CABLE Input so your phone mic feeds Discord/Zoom instead of playing out of your speakers."
            : "Install VB-CABLE (or toggle 'Monitor on PC speakers') before starting wireless mic.",
        );
      }
      const audio = new AudioContext({ latencyHint: "interactive", sampleRate: 48000 });
      if (sinkId && "setSinkId" in audio) {
        try {
          await (audio as AudioContext & { setSinkId: (id: string) => Promise<void> }).setSinkId(sinkId);
        } catch { /* fallback to default output */ }
      }
      await audio.resume();
      const node = audio.createGain();
      node.gain.value = muted ? 0 : gain;
      node.connect(audio.destination);
      context.current = audio;
      output.current = node;
      setSessionId(await request(target));
    } catch (failure) {
      if (context.current) void context.current.close();
      context.current = undefined;
      output.current = undefined;
      setError(failure instanceof Error ? failure.message : String(failure));
    } finally {
      setBusy(false);
    }
  }

  const handleApproveSource = async (id: string) => {
    setBusy(true);
    setError("");
    try {
      if (approve) {
        await approve(id);
      } else {
        const invoke = getTauriInvoke();
        if (!invoke) throw new Error("Tauri runtime unavailable");
        await invoke("approve_windows_audio", { sessionId: id });
      }
      setStatus("Windows audio sharing started.");
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const sourceActive = source?.state === "pending" || source?.state === "active";
  const receiving = !!sessionId && !ended;
  const activeErr = microphone?.error ?? source?.error ?? error;

  return (
    <div style={{ display: "grid", gap: 14 }} aria-live="polite">
      {sourceActive && source && (
        <div
          className="list-row"
          style={{
            borderColor: "var(--accent-border, rgba(59, 130, 246, 0.38))",
            background: "var(--accent-soft, rgba(59, 130, 246, 0.1))",
          }}
        >
          <div className="row-icon" style={{ background: "rgba(59, 130, 246, 0.18)", color: "var(--accent, #3B82F6)" }}>
            <Headphones size={18} />
          </div>
          <div className="row-body">
            <div className="row-title">{source.state === "pending" ? "PC audio request" : "Sharing Windows audio"}</div>
            <div className="row-subtitle">{sourcePeer?.name ?? "Paired device"} · Default output</div>
          </div>
          {source.state === "pending" && (
            <button
              type="button"
              className="btn btn-primary btn-sm"
              style={{ background: "var(--accent, #3B82F6)", borderColor: "var(--accent, #3B82F6)", color: "#fff" }}
              disabled={busy}
              onClick={() => void handleApproveSource(source.session_id)}
            >
              Allow
            </button>
          )}
          <button type="button" className="btn btn-danger btn-sm" onClick={() => void stop(source.session_id)}>
            {source.state === "pending" ? "Decline" : "Stop"}
          </button>
        </div>
      )}

      {defaultAudio?.any_hijacked && (
        <div
          className="list-row"
          style={{
            borderColor: "rgba(245, 158, 11, 0.45)",
            background: "rgba(245, 158, 11, 0.1)",
          }}
        >
          <div className="row-icon" style={{ background: "rgba(245, 158, 11, 0.18)", color: "var(--warn, #F59E0B)" }}>
            <ShieldCheck size={18} />
          </div>
          <div className="row-body">
            <div className="row-title">Virtual cable took over your default speaker</div>
            <div className="row-subtitle">{defaultAudio.note}</div>
          </div>
          <button
            type="button"
            className="btn btn-primary btn-sm"
            disabled={restoringSpeakers}
            onClick={() => void handleRestoreSpeakers()}
          >
            {restoringSpeakers ? "Restoring…" : "Restore real speakers"}
          </button>
        </div>
      )}

      <div
        className="card"
        style={{
          display: "flex",
          flexDirection: "column",
          gap: 14,
          background: "var(--surface, #141417)",
          borderColor: "var(--border, #26262b)",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
          <div>
            <h3 className="section-heading">Wireless microphone</h3>
            <p className="page-subtitle" style={{ fontSize: 13 }}>
              Receive live 48 kHz microphone audio from your Android device inside Unify.
            </p>
          </div>
          {receiving && (
            <span className="pill ok" style={{ fontVariantNumeric: "tabular-nums" }}>
              <span className="status-dot online" />
              {microphone?.state === "active" ? `${(played / 48000).toFixed(1)}s received` : "Waiting for approval"}
            </span>
          )}
        </div>

        <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
          <select className="select" aria-label="Microphone device" value={target} disabled={receiving || busy} onChange={e => setTarget(e.target.value)}>
            <option value="">Select device…</option>
            {androidPeers.map(peer => (
              <option key={peer.peer_id} value={peer.peer_id}>{peer.name} · {peer.online ? "Online" : "Offline"}</option>
            ))}
          </select>
          {!receiving ? (
            <button
              type="button"
              className="btn btn-primary"
              style={{ background: "var(--accent, #3B82F6)", borderColor: "var(--accent, #3B82F6)", color: "#fff" }}
              disabled={!selected?.online || busy}
              onClick={() => void listenMic()}
            >
              <Mic size={14} /> Request microphone
            </button>
          ) : (
            <button type="button" className="btn btn-danger" onClick={() => { void stop(sessionId); setSessionId(""); }}>
              <Square size={13} /> Stop listening
            </button>
          )}
          {!receiving && !hasOnlineAndroid && (
            <span style={{ fontSize: 12.5, color: "var(--text-muted)" }}>
              {androidPeers.length === 0
                ? "Pair an Android phone in Devices to use its microphone"
                : "Open Unify on your phone to connect"}
            </span>
          )}
        </div>

        <div
          style={{
            display: "flex",
            gap: 10,
            flexWrap: "wrap",
            alignItems: "center",
            padding: "10px 12px",
            borderRadius: "var(--radius-sm)",
            background: "var(--surface-elevated, #202024)",
            border: "1px solid var(--border-subtle, #26262b)",
          }}
        >
          <button type="button" className="btn-icon" aria-label={muted ? "Unmute" : "Mute"} onClick={() => setMuted(m => !m)}>
            {muted ? <VolumeX size={16} /> : <Volume2 size={16} />}
          </button>
          <input
            type="range"
            aria-label="Microphone playback volume"
            min={0}
            max={1}
            step={0.01}
            value={gain}
            onChange={e => setGain(Number(e.target.value))}
            style={{ width: 132 }}
          />
          <span style={{ fontSize: 12, color: "var(--text-muted)", minWidth: 34, fontVariantNumeric: "tabular-nums" }}>
            {muted ? "0%" : `${Math.round(gain * 100)}%`}
          </span>
          <select className="select" aria-label="Audio buffer" value={latency} onChange={e => setLatency(Number(e.target.value))}>
            <option value={60}>Low latency (60 ms)</option>
            <option value={100}>Balanced (100 ms)</option>
            <option value={160}>Stable (160 ms)</option>
          </select>
          {outputDevices.length > 0 && (
            <select
              className="select"
              aria-label="Output routing device"
              value={sinkId}
              disabled={receiving}
              onChange={e => {
                const nextId = e.target.value;
                setSinkId(nextId);
                const chosen = outputDevices.find(d => d.deviceId === nextId);
                try {
                  if (chosen) localStorage.setItem(SINK_LABEL_KEY, chosen.label);
                  else localStorage.removeItem(SINK_LABEL_KEY);
                } catch { /* ignore */ }
              }}
            >
              <option value="">Default PC speakers (monitor only)</option>
              {outputDevices.map(d => (
                <option key={d.deviceId} value={d.deviceId}>{d.label}</option>
              ))}
            </select>
          )}
          <button
            type="button"
            className="btn btn-sm btn-ghost"
            disabled={detectingLabels}
            onClick={() => void unlockDeviceLabels()}
          >
            <RefreshCw size={13} /> {detectingLabels ? "Detecting…" : labelsMissing ? "Reveal audio labels" : "Refresh"}
          </button>
        </div>

        {labelsMissing && (
          <div className="alert info" role="status">
            Windows WebView hid audio device names. Click <strong>Reveal audio labels</strong> to allow enumeration and automatically select <strong>CABLE Input</strong> if VB-CABLE is installed.
          </div>
        )}

        {!vbCableFound && !labelsMissing && (
          <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
            To use your phone as a <strong>system microphone</strong> in Discord, Zoom, or Teams, install{" "}
            <a href="https://vb-audio.com/Cable/" target="_blank" rel="noreferrer" style={{ color: "var(--accent, #3B82F6)" }}>
              VB-CABLE Virtual Audio Cable
            </a>
            , select <strong>CABLE Input</strong> above, and pick <strong>CABLE Output</strong> inside your meeting app.
            <div style={{ marginTop: 4, fontSize: 12, color: "var(--text-muted)" }}>
              Windows requires a paired loopback speaker endpoint (<code>CABLE Input</code>) for signed virtual microphones. Unify protects your real default speakers automatically so system and call audio stay on your headphones/speakers.
            </div>
          </div>
        )}

        {!sinkId && (
          <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 12.5, color: "var(--text-secondary)", cursor: "pointer" }}>
            <input
              type="checkbox"
              checked={monitorSpeakers}
              onChange={e => setMonitorSpeakers(e.target.checked)}
            />
            Monitor phone mic on my real PC speakers (may cause echo without headphones)
          </label>
        )}

        {vbCableFound && (
          <div style={{ fontSize: 12, color: "var(--text-muted)" }}>
            <strong>Why &ldquo;CABLE Input&rdquo; appears in Sound settings:</strong> Windows requires a loopback render endpoint to feed a signed virtual microphone (<code>CABLE Output</code>). Unify never sets it as your default speaker — pick <strong>CABLE Input</strong> only in the selector above, and pick <strong>CABLE Output</strong> as your mic in Discord/Zoom/Teams.
          </div>
        )}

        {activeErr && (
          <FriendlyErrorCard
            error={activeErr}
            peerName={selected?.name ?? sourcePeer?.name}
            featureHint="Wireless microphone"
          />
        )}
        {status && !activeErr && <div className="alert ok" role="status">{status}</div>}
      </div>
    </div>
  );
}
