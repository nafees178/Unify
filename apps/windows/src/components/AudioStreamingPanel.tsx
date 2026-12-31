import { useEffect, useRef, useState } from "react";
import type { MediaSession, RuntimeTrustedPeer } from "../hooks/useUnifyAgent";

interface Props {
  peers: RuntimeTrustedPeer[];
  sessions: MediaSession[];
  request: (peer: string) => Promise<string>;
  approve: (session: string) => Promise<void>;
  packets: (session: string) => Promise<ArrayBuffer>;
  stop: (session: string) => Promise<void>;
}

export function AudioStreamingPanel({ peers, sessions, request, approve, packets, stop }: Props) {
  const [target, setTarget] = useState("");
  const [busy, setBusy] = useState(false);
  const [sessionId, setSessionId] = useState("");
  const [status, setStatus] = useState("");
  const [gain, setGain] = useState(0.8);
  const [muted, setMuted] = useState(false);
  const [latency, setLatency] = useState(100);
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
        const bytes = await operations.current.packets(sessionId);
        if (stopped) return;
        const view = new DataView(bytes);
        let offset = 0;
        while (offset + 21 <= view.byteLength) {
          const length = view.getUint32(offset, true);
          offset += 21;
          if (length !== 1920 || offset + length > view.byteLength) throw new Error("Invalid mono PCM packet");
          if (nextTime < audio.currentTime) nextTime = audio.currentTime + settings.current.latency / 1000;
          if (nextTime - audio.currentTime > 0.35) { offset += length; continue; }
          const buffer = audio.createBuffer(1, 960, 48000);
          const channel = buffer.getChannelData(0);
          for (let i = 0; i < channel.length; i++) channel[i] = view.getInt16(offset + i * 2, true) / 32768;
          offset += length;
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
        if (!stopped) { setStatus(String(error)); void operations.current.stop(sessionId); }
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
      await audio.resume();
      const node = audio.createGain(); node.gain.value = muted ? 0 : gain; node.connect(audio.destination);
      context.current = audio; output.current = node;
      setSessionId(await request(target));
    } catch (failure) {
      if (context.current) void context.current.close();
      context.current = undefined; output.current = undefined;
      setStatus(String(failure));
    } finally { setBusy(false); }
  }

  const sourceActive = source?.state === "pending" || source?.state === "active";
  const receiving = !!sessionId && !ended;
  return <section className="card" aria-live="polite">
    <h2>Audio streaming</h2>
    <p>To listen to this PC on Android, request PC audio from Unify Tools on that device.</p>
    {sourceActive && source && <div className="card">
      <h3>{source.state === "pending" ? "PC audio request" : "Sharing Windows audio"}</h3>
      <p>{sourcePeer?.name ?? "Paired device"} · {source.state} · default Windows output</p>
      {source.state === "pending" && <button disabled={busy} onClick={async () => { setBusy(true); try { await approve(source.session_id); setStatus("Starting Windows audio capture"); } catch (error) { setStatus(String(error)); } finally { setBusy(false); } }}>Allow audio sharing</button>}
      <button onClick={() => void stop(source.session_id)}>{source.state === "pending" ? "Decline" : "Stop sharing"}</button>
    </div>}
    {source?.error && <p role="alert">{source.error}</p>}
    <h3>Listen to Android microphone</h3>
    <select aria-label="Microphone device" value={target} disabled={receiving || busy} onChange={event => setTarget(event.target.value)}>
      <option value="">Select device</option>
      {peers.filter(peer => ["phone", "tablet", "android"].includes(peer.device_type)).map(peer => <option key={peer.peer_id} value={peer.peer_id}>{peer.name} · {peer.online ? "Online" : "Offline"}</option>)}
    </select>
    <button disabled={!selected?.online || busy || receiving} onClick={() => void listenMic()}>Request microphone</button>
    <button disabled={!receiving} onClick={() => { void stop(sessionId); setSessionId(""); }}>Stop listening</button>
    {receiving && <p>{microphone?.state ?? "Waiting for phone approval"} · {(played / 48000).toFixed(1)} seconds of audio scheduled</p>}
    <div style={{ display: "flex", gap: 12, flexWrap: "wrap", marginTop: 12 }}>
      <label>Volume <input type="range" min={0} max={1} step={0.01} value={gain} onChange={event => setGain(Number(event.target.value))} /></label>
      <label><input type="checkbox" checked={muted} onChange={event => setMuted(event.target.checked)} /> Mute</label>
      <label>Buffer <select value={latency} onChange={event => setLatency(Number(event.target.value))}><option value={60}>60 ms</option><option value={100}>100 ms</option><option value={160}>160 ms</option></select></label>
    </div>
    <p>Microphone audio plays through Unify. Windows system microphone registration requires the separate virtual microphone driver.</p>
    {(status || microphone?.error) && <p role="status">{microphone?.error ?? status}</p>}
  </section>;
}
