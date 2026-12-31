import { useEffect, useRef, useState } from "react";
import { Headphones, Mic, Square, Volume2, VolumeX } from "lucide-react";
import type { MediaSession, RuntimeTrustedPeer } from "../hooks/useUnifyAgent";
import { parseMediaPacketBatch } from "../lib/binaryIpc";

interface Props {
  peers: RuntimeTrustedPeer[];
  sessions: MediaSession[];
  request: (peer: string) => Promise<string>;
  approve: (session: string) => Promise<void>;
  packets: (session: string) => Promise<ArrayBuffer>;
  stop: (session: string) => Promise<void>;
}

export function AudioStreamingPanel({ peers, sessions, request, approve, packets, stop }: Props) {
  const androidPeers = peers.filter(peer => ["phone", "tablet", "android"].includes(peer.device_type));
  const [target, setTarget] = useState(() => androidPeers.find(p => p.online)?.peer_id ?? androidPeers[0]?.peer_id ?? "");
  const [busy, setBusy] = useState(false);
  const [sessionId, setSessionId] = useState("");
  const [status, setStatus] = useState("");
  const [gain, setGain] = useState(0.8);
  const [muted, setMuted] = useState(false);
  const [latency, setLatency] = useState(100);
  const [sinkId, setSinkId] = useState("");
  const [outputDevices, setOutputDevices] = useState<Array<{ deviceId: string; label: string }>>([]);
  const [vbCableFound, setVbCableFound] = useState(false);

  useEffect(() => {
    let active = true;
    const loadSinks = async () => {
      if (!navigator.mediaDevices?.enumerateDevices) return;
      try {
        const list = await navigator.mediaDevices.enumerateDevices();
        const outs = list
          .filter(d => d.kind === "audiooutput")
          .map(d => ({ deviceId: d.deviceId, label: d.label || `Output ${d.deviceId.slice(0, 6)}` }));
        if (!active) return;
        setOutputDevices(outs);
        const cable = outs.find(d => /cable input|vb-audio/i.test(d.label));
        setVbCableFound(Boolean(cable));
        if (cable && !sinkId) setSinkId(cable.deviceId);
      } catch { /* ignore */ }
    };
    void loadSinks();
    return () => { active = false; };
  }, []);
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
          player.buffer = buffer; player.connect(node);
          scheduled.add(player);
          player.onended = () => { scheduled.delete(player); player.disconnect(); };
          player.start(nextTime); nextTime += buffer.duration;
          samplesPlayed += channel.length;
        }
        if (performance.now() - lastReport > 500) { setPlayed(samplesPlayed); lastReport = performance.now(); }
        timer = window.setTimeout(() => void pump(), 20);
      } catch (error) {
        if (!stopped) { setStatus(error instanceof Error ? error.message : String(error)); void operations.current.stop(sessionId); }
      }
    }
    void pump();
    return () => {
      stopped = true; window.clearTimeout(timer);
      for (const player of scheduled) { try { player.stop(); } catch { /* already ended */ } player.disconnect(); }
      void operations.current.stop(sessionId);
      void audio.close();
      if (context.current === audio) { context.current = undefined; output.current = undefined; }
    };
  }, [sessionId, ended]);

  async function listenMic() {
    if (!selected?.online) return;
    setBusy(true); setStatus(""); setPlayed(0);
    try {
      const audio = new AudioContext({ latencyHint: "interactive" });
      if (sinkId && "setSinkId" in audio) {
        try {
          await (audio as AudioContext & { setSinkId: (id: string) => Promise<void> }).setSinkId(sinkId);
        } catch { /* fallback to default output */ }
      }
      await audio.resume();
      const node = audio.createGain(); node.gain.value = muted ? 0 : gain; node.connect(audio.destination);
      context.current = audio; output.current = node;
      setSessionId(await request(target));
    } catch (failure) {
      if (context.current) void context.current.close();
      context.current = undefined; output.current = undefined;
      setStatus(failure instanceof Error ? failure.message : String(failure));
    } finally { setBusy(false); }
  }

  const sourceActive = source?.state === "pending" || source?.state === "active";
  const receiving = !!sessionId && !ended;

  return (
    <div style={{ display: "grid", gap: 14 }} aria-live="polite">
      {sourceActive && source && (
        <div className="list-row" style={{ borderColor: "var(--accent-border)", background: "var(--accent-soft)" }}>
          <div className="row-icon"><Headphones size={18} /></div>
          <div className="row-body">
            <div className="row-title">{source.state === "pending" ? "PC audio request" : "Sharing Windows audio"}</div>
            <div className="row-subtitle">{sourcePeer?.name ?? "Paired device"} · Default output</div>
          </div>
          {source.state === "pending" && (
            <button
              type="button"
              className="btn btn-primary btn-sm"
              disabled={busy}
              onClick={async () => {
                setBusy(true);
                try { await approve(source.session_id); setStatus("Windows audio sharing started."); }
                catch (err) { setStatus(err instanceof Error ? err.message : String(err)); }
                finally { setBusy(false); }
              }}
            >
              Allow
            </button>
          )}
          <button type="button" className="btn btn-danger btn-sm" onClick={() => void stop(source.session_id)}>
            {source.state === "pending" ? "Decline" : "Stop"}
          </button>
        </div>
      )}

      <div className="card" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
          <div>
            <h3 className="section-heading">Wireless microphone</h3>
            <p className="page-subtitle" style={{ fontSize: 13 }}>
              Receive live microphone audio from your Android device inside Unify.
            </p>
          </div>
          {receiving && (
            <span className="pill ok">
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
            <button type="button" className="btn btn-primary" disabled={!selected?.online || busy} onClick={() => void listenMic()}>
              <Mic size={14} /> Request microphone
            </button>
          ) : (
            <button type="button" className="btn btn-danger" onClick={() => { void stop(sessionId); setSessionId(""); }}>
              <Square size={13} /> Stop listening
            </button>
          )}
        </div>

        <div style={{ display: "flex", gap: 16, flexWrap: "wrap", alignItems: "center" }}>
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
            style={{ width: 140 }}
          />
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
              onChange={e => setSinkId(e.target.value)}
            >
              <option value="">Default PC speakers (monitor only)</option>
              {outputDevices.map(d => (
                <option key={d.deviceId} value={d.deviceId}>{d.label}</option>
              ))}
            </select>
          )}
        </div>
        {!vbCableFound && (
          <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
            To use your phone as a <strong>system microphone</strong> in Discord, Zoom, or OBS, install the WHQL-signed <strong>VB-CABLE Virtual Audio Cable</strong> (staged in <code>AI/driver-staging/vbcable/</code>) and select <strong>CABLE Input</strong> above; other apps then pick <strong>CABLE Output</strong>.
          </div>
        )}

        {(status || microphone?.error || source?.error) && (
          <div className={`alert ${microphone?.error || source?.error ? "danger" : ""}`} role="status">
            {microphone?.error ?? source?.error ?? status}
          </div>
        )}
      </div>
    </div>
  );
}
