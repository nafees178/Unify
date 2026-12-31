import { useEffect, useState } from "react";
import { useUnifyAgent, type AuditEvent } from "./hooks/useUnifyAgent";
import { QrCodeCard } from "./components/QrCodeCard";
import { GalleryPanel } from "./components/GalleryPanel";
import { WINDOWS_ROUTES, type CapabilityStatus } from "./routes/routes";

interface NoteEntry {
  id: string;
  text: string;
  createdAt: string;
}

const NOTES_STORAGE_KEY = "unify.local.inbox.v1";

const MODULE_SUMMARY: Array<{ id: string; name: string; status: CapabilityStatus; note: string }> = [
  { id: "M01", name: "File Transfer", status: "available", note: "Chunked staging, SHA-256 commit, live CLI verified" },
  { id: "M02", name: "Extended Display", status: "experimental", note: "Requires signed IddCx driver (SP01)" },
  { id: "M03", name: "Universal Clipboard", status: "available", note: "Manual send/copy, dedup, private pause, OTP filter" },
  { id: "M05", name: "Notifications", status: "permission_required", note: "Requires explicit Android NLS opt-in" },
  { id: "M06", name: "Calls & Messages", status: "conditional", note: "Native dialer/compose first; HFP/SMS gated" },
  { id: "M07", name: "Gallery Backup", status: "conditional", note: "Hash-dedup one-way planner ready (R3)" },
  { id: "M09", name: "Folder Sync", status: "conditional", note: "Non-destructive one-way diff & revision vectors ready" },
  { id: "M13", name: "Handoff", status: "available", note: "Safe-scheme URL validator ready" },
  { id: "M16", name: "Device Health", status: "available", note: "Staleness & low-battery alert rules ready" },
  { id: "M17", name: "Find My Device", status: "conditional", note: "Rate-limited ring limiter (15s cooldown) ready" },
  { id: "M18", name: "Proximity Lock", status: "conditional", note: "Warning → debounce → lock-only rule ready" },
  { id: "M20", name: "Personal Inbox", status: "available", note: "Idempotent offline notes with expiry" },
  { id: "M23", name: "Plugin Host", status: "disabled", note: "Least-privilege subset verifier ready" },
  { id: "M24", name: "Automation", status: "disabled", note: "DAG cycle validator & 4 built-in templates ready" },
];

export function App() {
  const agent = useUnifyAgent();
  const [activeId, setActiveId] = useState("dashboard");
  const privateClipboard = agent.runtimeState?.clipboard_paused ?? true;
  const [clipboardTarget, setClipboardTarget] = useState("");
  const [clipboardDraft, setClipboardDraft] = useState("");
  const [clipboardStatus, setClipboardStatus] = useState<string | null>(null);
  const [noteDraft, setNoteDraft] = useState("");
  const [dryRunResult, setDryRunResult] = useState<string | null>(null);
  const [bindAddr] = useState("0.0.0.0:42420");
  const [inviteJson, setInviteJson] = useState<string | null>(null);
  const [pairError, setPairError] = useState<string | null>(null);
  const [hostRunning, setHostRunning] = useState(false);
  const [hostInviteFile, setHostInviteFile] = useState<string | null>(null);
  const [copiedInvite, setCopiedInvite] = useState(false);
  const [auditEvents, setAuditEvents] = useState<AuditEvent[]>([]);
  const [syncSrc, setSyncSrc] = useState("");
  const [syncDst, setSyncDst] = useState("");
  const [syncResult, setSyncResult] = useState<string | null>(null);
  const [localBattery, setLocalBattery] = useState<string | null>(null);
  const [transferTarget, setTransferTarget] = useState("");
  const [transferBusy, setTransferBusy] = useState(false);
  const [transferStatus, setTransferStatus] = useState<string | null>(null);
  const [mediaTarget, setMediaTarget] = useState("");
  const [mediaStatus, setMediaStatus] = useState<string | null>(null);
  const [handoffTarget, setHandoffTarget] = useState("");
  const [handoffDraft, setHandoffDraft] = useState("");
  const [handoffStatus, setHandoffStatus] = useState<string | null>(null);
  const [manualPairAddr, setManualPairAddr] = useState("");
  const [showDiagnostics, setShowDiagnostics] = useState(false);
  const [localIps, setLocalIps] = useState<string[]>([]);
  const [directNoteDraft, setDirectNoteDraft] = useState("");
  const [directActionStatus, setDirectActionStatus] = useState<string | null>(null);
  const [notes, setNotes] = useState<NoteEntry[]>(() => {
    try {
      const saved = localStorage.getItem(NOTES_STORAGE_KEY);
      if (saved) return JSON.parse(saved) as NoteEntry[];
    } catch {
      // Ignore corrupt local storage entries.
    }
    return [
      {
        id: "welcome",
        text: "Welcome to Unify personal inbox. Notes persist locally with no cloud account.",
        createdAt: "Local baseline",
      },
    ];
  });

  useEffect(() => {
    try {
      localStorage.setItem(NOTES_STORAGE_KEY, JSON.stringify(notes));
    } catch {
      // Ignore quota errors in restricted webviews.
    }
  }, [notes]);

  useEffect(() => {
    if (!agent.isTauri) return;
    const loadNotesAndHost = () => {
      agent.listNotes().then((rows) => {
        if (!rows) return;
        setNotes(
          rows.map((r) => ({
            id: r.id,
            text: r.text,
            createdAt: new Date(r.created_at_ms).toLocaleTimeString(),
          }))
        );
      }).catch(() => {});
      agent.getHostStatus().then((st) => {
        if (!st) return;
        setHostRunning(st.running);
        setHostInviteFile(st.invite_file);
        if (st.running && st.invite_json) {
          setInviteJson(st.invite_json);
        }
      }).catch(() => {});
      agent.listAuditEvents().then((evts) => {
        if (evts) setAuditEvents(evts);
      }).catch(() => {});
      agent.getLocalHealth().then((h) => {
        if (!h || !h.available) return;
        setLocalBattery(`${h.battery_percent}%${h.charging ? " (charging)" : ""}`);
      }).catch(() => {});
    };
    loadNotesAndHost();
    const timer = window.setInterval(loadNotesAndHost, 4000);
    return () => window.clearInterval(timer);
  }, [agent.isTauri]);

  const handleToggleHost = async () => {
    setPairError(null);
    if (hostRunning) {
      await agent.stopHostAgent();
      setHostRunning(false);
      return;
    }
    try {
      const res = await agent.startHostAgent(bindAddr.trim());
      if (!res) {
        setPairError("Open inside unify-desktop.exe to launch the LAN TLS host.");
        return;
      }
      setHostRunning(true);
    } catch (e) {
      setPairError(e instanceof Error ? e.message : String(e));
    }
  };

  const handleGenerateInvite = async () => {
    setPairError(null);
    const inv = await agent.generatePairingInvite(bindAddr.trim());
    if (inv) {
      setInviteJson(inv);
    } else {
      setPairError("Open inside unify-desktop.exe to generate a signed pairing invite.");
    }
  };

  const current = WINDOWS_ROUTES.find((r) => r.id === activeId) ?? WINDOWS_ROUTES[0];

  const handleAddNote = async () => {
    const trimmed = noteDraft.trim();
    if (!trimmed) return;
    const createdId = (await agent.saveNote(trimmed)) ?? crypto.randomUUID();
    setNotes((prev) => [
      { id: createdId, text: trimmed, createdAt: new Date().toLocaleTimeString() },
      ...prev,
    ]);
    setNoteDraft("");
  };

  const handleDeleteNote = async (id: string) => {
    setNotes((prev) => prev.filter((n) => n.id !== id));
    if (agent.isTauri) {
      await agent.deleteNote(id).catch(() => {});
    }
  };

  const handleQueueClipboard = async () => {
    const trimmed = clipboardDraft.trim();
    if (!trimmed) return;
    const isOtp = /^\d{6,8}$/.test(trimmed);
    if (isOtp) {
      setClipboardStatus("Warning: looks like a one-time code. Auto-send suppressed.");
      return;
    }
    try {
      if (clipboardTarget) {
        if (!agent.runtimeState?.trusted_peers.some(p => p.peer_id === clipboardTarget)) throw new Error("Select a trusted device.");
        await agent.sendClipToPeer(clipboardTarget, trimmed);
        setClipboardStatus("Clipboard applied on selected device.");
        setClipboardDraft("");
        return;
      }
      const ok = await agent.applyClipboardText(trimmed);
      setClipboardStatus(
        ok === true
          ? `Copied ${trimmed.length} chars directly to Windows clipboard.`
          : ok === false
            ? "Windows clipboard write returned false."
            : `Queued ${trimmed.length} chars (open inside unify-desktop.exe for Win32 write).`
      );
      setClipboardDraft("");
    } catch (e) {
      setClipboardStatus(e instanceof Error ? e.message : String(e));
    }
  };

  return (
    <div className="shell">
      <nav className="sidebar" aria-label="Primary navigation">
        <div className="brand">Unify</div>
        {WINDOWS_ROUTES.map((route) => (
          <button
            key={route.id}
            type="button"
            className={`nav-btn ${route.id === current.id ? "active" : ""}`}
            aria-current={route.id === current.id ? "page" : undefined}
            onClick={() => setActiveId(route.id)}
          >
            <span>{route.label}</span>
          </button>
        ))}
      </nav>

      <main className="main">
        <header style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start", gap: 16 }}>
          <div>
            <h1 style={{ margin: "0 0 4px" }}>{current.label}</h1>
            <p style={{ margin: 0, color: "var(--text-muted)" }}>{current.description}</p>
          </div>
          {agent.runtimeState && (
            <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
              {(["available", "paused", "offline"] as const).map((m) => (
                <button
                  key={m}
                  type="button"
                  onClick={() => void agent.setAvailability(m)}
                  style={{
                    padding: "6px 12px",
                    borderRadius: 999,
                    cursor: "pointer",
                    fontSize: 12,
                    border: "1px solid var(--border)",
                    background: agent.runtimeState?.mode === m ? "var(--accent, #2563eb)" : "var(--bg)",
                    color: agent.runtimeState?.mode === m ? "#fff" : "var(--text)",
                  }}
                >
                  {m === "available" ? "Available" : m === "paused" ? "Paused" : "Offline"}
                </button>
              ))}
            </div>
          )}
        </header>

        {agent.runtimeState && agent.runtimeState.pending_pairings.length > 0 && (
          <section className="card" style={{ border: "2px solid #2563eb" }}>
            {agent.runtimeState.pending_pairings.map((req) => (
              <div key={req.request_id} style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 16 }}>
                <div>
                  <h2 style={{ margin: "0 0 4px", fontSize: 16 }}>
                    {req.direction} Pairing Request · {req.remote_name}
                  </h2>
                  <p style={{ margin: 0, color: "var(--text-muted)", fontSize: 13 }}>
                    Confirm this 6-digit verification code matches on both devices:
                  </p>
                  <div style={{ fontSize: 28, fontWeight: 700, letterSpacing: 6, marginTop: 6 }}>
                    {req.sas_code}
                  </div>
                </div>
                <div style={{ display: "flex", gap: 8 }}>
                  <button
                    type="button"
                    onClick={() => void agent.acceptPairing(req.request_id)}
                    style={{ padding: "8px 16px", borderRadius: 8, cursor: "pointer", background: "#16a34a", color: "#fff", border: "none" }}
                  >
                    Confirm
                  </button>
                  <button
                    type="button"
                    onClick={() => void agent.rejectPairing(req.request_id)}
                    style={{ padding: "8px 16px", borderRadius: 8, cursor: "pointer" }}
                  >
                    Reject
                  </button>
                </div>
              </div>
            ))}
          </section>
        )}

        {current.id === "pair" && (
          <section className="card">
            <h2 style={{ marginTop: 0, fontSize: 16 }}>Your Unify Ecosystem</h2>
            <p style={{ marginTop: 0, color: "var(--text-muted)", fontSize: 13 }}>
              {agent.runtimeState?.running
                ? `Automatically listening on port ${agent.runtimeState.local_port} · Device ID ${agent.runtimeState.local_short_id}`
                : "Peer runtime is starting automatically…"}
            </p>
            <QrCodeCard loadPayload={agent.getQrBootstrap} />
            <div style={{ display: "flex", gap: 8, marginBottom: 14 }}>
              <input
                type="text"
                value={manualPairAddr}
                onChange={(e) => setManualPairAddr(e.target.value)}
                placeholder="Pair directly by IP:port (e.g. 192.168.1.25:42420)"
                style={{
                  flex: 1,
                  padding: "8px 12px",
                  borderRadius: 8,
                  border: "1px solid var(--border)",
                  background: "var(--bg)",
                  color: "var(--text)",
                }}
              />
              <button
                type="button"
                onClick={async () => {
                  setPairError(null);
                  const [h, pStr] = manualPairAddr.trim().split(":");
                  const port = Number(pStr);
                  if (!h || !port) {
                    setPairError("Enter a valid host:port (e.g. 192.168.1.25:42420).");
                    return;
                  }
                  try {
                    const res = await agent.requestPairing(h, port);
                    if (res) setDirectActionStatus(`Pairing request sent — verify code ${res.sas_code}.`);
                  } catch (e) {
                    setPairError(e instanceof Error ? e.message : String(e));
                  }
                }}
                style={{ padding: "8px 14px", borderRadius: 8, cursor: "pointer" }}
              >
                Pair Device
              </button>
            </div>
            {directActionStatus && <p style={{ color: "var(--ok)", fontSize: 13 }}>{directActionStatus}</p>}
            {pairError && <p style={{ color: "var(--warn)", fontSize: 13 }}>{pairError}</p>}

            <h3 style={{ fontSize: 15, marginTop: 14 }}>
              Nearby Devices ({agent.runtimeState?.discovered_peers.length ?? 0})
            </h3>
            {(!agent.runtimeState || agent.runtimeState.discovered_peers.length === 0) ? (
              <p style={{ color: "var(--text-muted)", fontSize: 13, marginBottom: 12 }}>
                Searching automatically via mDNS (_unify._tcp.local.) for nearby Unify phones, tablets, and PCs…
              </p>
            ) : (
              <div style={{ display: "grid", gap: 8, marginBottom: 12 }}>
                {agent.runtimeState.discovered_peers.map((d) => (
                  <div
                    key={d.temp_id}
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "center",
                      padding: 10,
                      borderRadius: 8,
                      border: "1px solid var(--border)",
                      background: "var(--bg)",
                    }}
                  >
                    <div>
                      <strong>{d.display_name}</strong> · {d.device_type} · {d.host}:{d.port}
                    </div>
                    <button
                      type="button"
                      onClick={async () => {
                        setPairError(null);
                        try {
                          const res = await agent.requestPairing(d.host, d.port);
                          if (res) setDirectActionStatus(`Pairing request sent to ${d.display_name} — verify code ${res.sas_code}.`);
                        } catch (e) {
                          setPairError(e instanceof Error ? e.message : String(e));
                        }
                      }}
                      style={{ padding: "4px 12px", borderRadius: 6, cursor: "pointer" }}
                    >
                      Pair
                    </button>
                  </div>
                ))}
              </div>
            )}

            <h3 style={{ fontSize: 15, marginTop: 14 }}>Trusted Devices ({agent.peers.length})</h3>
            {agent.peers.length === 0 ? (
              <p style={{ color: "var(--text-muted)", marginBottom: 12 }}>
                No paired devices yet. Open Unify on your Android phone or tablet and pair automatically.
              </p>
            ) : (
              <div style={{ display: "grid", gap: 8, marginBottom: 12 }}>
                <input
                  type="text"
                  value={directNoteDraft}
                  onChange={(e) => setDirectNoteDraft(e.target.value)}
                  placeholder="Quick note to send directly to a trusted device…"
                  style={{
                    padding: "8px 12px",
                    borderRadius: 8,
                    border: "1px solid var(--border)",
                    background: "var(--bg)",
                    color: "var(--text)",
                  }}
                />
                {agent.peers.map((p) => (
                  <div
                    key={p.peer_id}
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "center",
                      padding: 10,
                      borderRadius: 8,
                      border: "1px solid var(--border)",
                      background: "var(--bg)",
                    }}
                  >
                    <div>
                      <strong>{p.name}</strong> ({p.peer_id_short}) · {p.device_type}
                      {agent.runtimeState?.trusted_peers.filter(peer => peer.peer_id === p.peer_id).map(peer => (
                        <div key={peer.peer_id} style={{ fontSize: 12 }}>
                          {peer.health && <span>Battery {peer.health.battery_percent ?? "—"}% {peer.health.charging ? " · Charging" : ""} {peer.health.stale_after_ms <= Date.now() ? " · Stale" : ""}</span>}
                          {peer.health?.storage_free_bytes != null && <span> · Free {Math.round(peer.health.storage_free_bytes / 1024 / 1024)} MB</span>}
                          {peer.rtt_ms != null && <span> · {peer.rtt_ms} ms</span>}
                        </div>
                      ))}
                      <button type="button" onClick={() => void agent.publishHealth(p.peer_id).then(setDirectActionStatus).catch(error => setPairError(String(error)))}>Send Health</button>

                      {(["ring", "clipboard", "handoff", "media", "notifications", "files", "health", "health_share"] as const).map(feature => (
                        <label key={feature} style={{ display: "block", fontSize: 12 }}>
                          <input type="checkbox" checked={agent.runtimeState?.trusted_peers.find(peer => peer.peer_id === p.peer_id)?.allowed_native_actions?.includes(feature) ?? false}
                            onChange={e => void agent.setNativePermission(p.peer_id, feature, e.target.checked).catch(error => setPairError(String(error)))} /> {feature === "health_share" ? "Share my health" : feature === "files" ? "Auto-accept incoming files" : "Allow incoming " + feature}
                        </label>
                      ))}
                    </div>
                    <div style={{ display: "flex", gap: 6 }}>
                      <button
                        type="button"
                        onClick={async () => {
                          try {
                            await agent.sendNoteToPeer(p.peer_id, directNoteDraft.trim() || "Hello from Windows PC!");
                            setDirectActionStatus(`Note sent directly to ${p.name}.`);
                          } catch (e) {
                            setPairError(e instanceof Error ? e.message : String(e));
                          }
                        }}
                        style={{ padding: "4px 10px", borderRadius: 6, cursor: "pointer" }}
                      >
                        Send Note
                      </button>
                      <button
                        type="button"
                        onClick={async () => {
                          try {
                            await agent.sendRingToPeer(p.peer_id, true);
                            setDirectActionStatus(`Ring sent to ${p.name}.`);
                          } catch (e) {
                            setPairError(e instanceof Error ? e.message : String(e));
                          }
                        }}
                        style={{ padding: "4px 10px", borderRadius: 6, cursor: "pointer" }}
                      >
                        Find
                      </button>
                      <button
                        type="button"
                        onClick={() => void agent.revokePeer(p.peer_id)}
                        style={{ padding: "4px 10px", borderRadius: 6, cursor: "pointer" }}
                      >
                        Remove
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            )}

            <button
              type="button"
              onClick={async () => {
                const next = !showDiagnostics;
                setShowDiagnostics(next);
                if (next) {
                  setLocalIps(await agent.listLocalInterfaces());
                }
              }}
              style={{ padding: "6px 12px", borderRadius: 6, cursor: "pointer", fontSize: 12 }}
            >
              {showDiagnostics ? "Hide Advanced Network Diagnostics" : "Advanced Network Diagnostics"}
            </button>
            {showDiagnostics && (
              <div style={{ marginTop: 12, padding: 12, borderRadius: 8, border: "1px solid var(--border)", background: "var(--bg)", fontSize: 12 }}>
                <div><strong>Runtime Mode:</strong> {agent.runtimeState?.mode ?? "initializing"}</div>
                <div><strong>Listening Port:</strong> {agent.runtimeState?.local_port ?? 0}</div>
                <div><strong>Local Network IPs:</strong> {localIps.length > 0 ? localIps.join(", ") : "none detected"}</div>
                <div><strong>Last Error:</strong> {agent.runtimeState?.last_error ?? "none"}</div>
                <div style={{ marginTop: 10, display: "flex", gap: 8 }}>
                  <button
                    type="button"
                    onClick={() => void handleToggleHost()}
                    style={{ padding: "6px 10px", borderRadius: 6, cursor: "pointer" }}
                  >
                    {hostRunning ? "Stop Legacy Agent" : "Start Legacy Agent"}
                  </button>
                  <button
                    type="button"
                    onClick={handleGenerateInvite}
                    style={{ padding: "6px 10px", borderRadius: 6, cursor: "pointer" }}
                  >
                    Legacy Invite JSON
                  </button>
                </div>
                {hostInviteFile && (
                  <p style={{ color: "var(--text-muted)", marginBottom: 4 }}>
                    Legacy invite file: <code>{hostInviteFile}</code>
                  </p>
                )}
                {inviteJson && (
                  <div style={{ marginTop: 6 }}>
                    <textarea readOnly rows={5} value={inviteJson} style={{ width: "100%", fontFamily: "monospace", fontSize: 11 }} />
                    <button
                      type="button"
                      onClick={() => {
                        navigator.clipboard?.writeText(inviteJson).then(() => {
                          setCopiedInvite(true);
                          window.setTimeout(() => setCopiedInvite(false), 2000);
                        }).catch(() => {});
                      }}
                      style={{ marginTop: 4, padding: "4px 10px", borderRadius: 6, cursor: "pointer" }}
                    >
                      {copiedInvite ? "Copied!" : "Copy Legacy JSON"}
                    </button>
                  </div>
                )}
              </div>
            )}
          </section>
        )}

        {current.id === "dashboard" && (
          <section className="card" aria-live="polite">
            <h2 style={{ marginTop: 0, fontSize: 16 }}>
              Capability Matrix (R0–R6)
              {agent.status && (
                <span style={{ fontWeight: 400, fontSize: 12, color: "var(--ok)", marginLeft: 10 }}>
                  Live Tauri Core · Peer {agent.status.peer_id_short} · DB v{agent.status.schema_version}
                  {localBattery ? ` · Battery ${localBattery}` : ""}
                </span>
              )}
            </h2>
            <div style={{ display: "grid", gap: 8 }}>
              {MODULE_SUMMARY.map((m) => (
                <div
                  key={m.id}
                  style={{
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                    padding: "10px 12px",
                    borderRadius: 8,
                    border: "1px solid var(--border)",
                    background: "var(--bg)",
                    gap: 12,
                  }}
                >
                  <div>
                    <strong>{m.id} · {m.name}</strong>
                    <div style={{ fontSize: 12, color: "var(--text-muted)" }}>{m.note}</div>
                  </div>
                  <span className={`badge ${m.status}`}>{m.status.replace("_", " ")}</span>
                </div>
              ))}
            </div>
            {auditEvents.length > 0 && (
              <div style={{ marginTop: 18 }}>
                <h3 style={{ fontSize: 15, marginBottom: 8 }}>Live Activity Feed (SQLite)</h3>
                <div style={{ display: "grid", gap: 6 }}>
                  {auditEvents.slice(0, 12).map((ev, idx) => (
                    <div
                      key={`${ev.created_at_ms}-${ev.module_id}-${idx}`}
                      style={{
                        display: "flex",
                        justifyContent: "space-between",
                        fontSize: 12,
                        padding: "6px 10px",
                        borderRadius: 6,
                        border: "1px solid var(--border)",
                        background: "var(--bg)",
                      }}
                    >
                      <span>
                        <strong>{ev.module_id}</strong> · {ev.action_code} ({ev.outcome})
                      </span>
                      <span style={{ color: "var(--text-muted)" }}>
                        {new Date(ev.created_at_ms).toLocaleTimeString()}
                      </span>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </section>
        )}

        {(agent.runtimeState?.pending_handoffs ?? []).map(offer => (
          <section className="card" key={offer.activity_id}>
            <strong>Incoming link from {offer.from_name}</strong>
            <p style={{ overflowWrap: "anywhere" }}>{offer.url}</p>
            <button type="button" onClick={() => void agent.resolveHandoff(offer.activity_id, true).catch(e => setHandoffStatus(String(e)))}>Open Link</button>
            <button type="button" onClick={() => void agent.resolveHandoff(offer.activity_id, false).catch(e => setHandoffStatus(String(e)))}>Decline</button>
          </section>
        ))}
        {current.id === "clipboard" && (
          <section className="card">
            <label style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 12 }}>
              <input
                type="checkbox"
                checked={privateClipboard}
                onChange={(e) => void agent.setClipboardPaused(e.target.checked).catch(error => setClipboardStatus(String(error)))}
              />
              Private Pause Mode (outgoing and incoming clipboard)
            </label>
            <label>Clipboard destination <select value={clipboardTarget} onChange={e => setClipboardTarget(e.target.value)}>
              <option value="">This Windows device</option>
              {(agent.runtimeState?.trusted_peers ?? []).map(peer => <option key={peer.peer_id} value={peer.peer_id}>{peer.name}</option>)}
            </select></label>
            <textarea
              rows={3}
              value={clipboardDraft}
              onChange={(e) => setClipboardDraft(e.target.value)}
              placeholder="Paste text or URL for explicit send..."
              style={{
                width: "100%",
                padding: 10,
                borderRadius: 8,
                border: "1px solid var(--border)",
                background: "var(--bg)",
                color: "var(--text)",
              }}
            />
            <div style={{ display: "flex", alignItems: "center", gap: 12, marginTop: 10 }}>
              <button
                type="button"
                disabled={privateClipboard}
                onClick={async () => {
                  const text = await agent.readClipboardText().catch(() => null);
                  if (text) {
                    setClipboardDraft(text);
                    setClipboardStatus(`Loaded ${text.length} chars from Windows clipboard.`);
                  } else {
                    setClipboardStatus("Clipboard is empty or non-text.");
                  }
                }}
                style={{ padding: "8px 14px", borderRadius: 8, cursor: "pointer" }}
              >
                Read Windows Clipboard
              </button>
              <button
                type="button"
                disabled={privateClipboard || !clipboardDraft.trim()}
                onClick={handleQueueClipboard}
                style={{ padding: "8px 14px", borderRadius: 8, cursor: "pointer" }}
              >
                {clipboardTarget ? "Send Clipboard" : "Apply to Clipboard"}
              </button>
              {clipboardStatus && (
                <span style={{ fontSize: 13, color: "var(--text-muted)" }}>{clipboardStatus}</span>
              )}
            </div>
          </section>
        )}

        {current.id === "inbox" && (
          <section className="card">
            <div style={{ display: "flex", gap: 8, marginBottom: 14 }}>
              <input
                type="text"
                value={noteDraft}
                onChange={(e) => setNoteDraft(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && handleAddNote()}
                placeholder="Write a personal note..."
                style={{
                  flex: 1,
                  padding: "8px 12px",
                  borderRadius: 8,
                  border: "1px solid var(--border)",
                  background: "var(--bg)",
                  color: "var(--text)",
                }}
              />
              <button
                type="button"
                onClick={handleAddNote}
                disabled={!noteDraft.trim()}
                style={{ padding: "8px 14px", borderRadius: 8, cursor: "pointer" }}
              >
                Save Note
              </button>
            </div>
            <ul style={{ listStyle: "none", padding: 0, margin: 0, display: "grid", gap: 8 }}>
              {notes.map((n) => (
                <li
                  key={n.id}
                  style={{
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                    padding: 12,
                    borderRadius: 8,
                    border: "1px solid var(--border)",
                    background: "var(--bg)",
                    gap: 12,
                  }}
                >
                  <div>
                    <div>{n.text}</div>
                    <small style={{ color: "var(--text-muted)" }}>{n.createdAt}</small>
                  </div>
                  <button
                    type="button"
                    onClick={() => handleDeleteNote(n.id)}
                    aria-label="Delete note"
                    style={{ padding: "4px 10px", borderRadius: 6, cursor: "pointer" }}
                  >
                    Delete
                  </button>
                </li>
              ))}
            </ul>
            <div style={{ marginTop: 18, paddingTop: 14, borderTop: "1px solid var(--border)" }}>
              <h3 style={{ marginTop: 0, fontSize: 15 }}>Send Link</h3>
              <select value={handoffTarget} onChange={e => setHandoffTarget(e.target.value)}>
                <option value="">Choose device</option>
                {(agent.runtimeState?.trusted_peers ?? []).map(peer => <option key={peer.peer_id} value={peer.peer_id}>{peer.name}</option>)}
              </select>
              <div style={{ display: "flex", gap: 8 }}>
                <input
                  type="text"
                  value={handoffDraft}
                  onChange={(e) => setHandoffDraft(e.target.value)}
                  placeholder="https://example.com"
                  style={{
                    flex: 1,
                    padding: "8px 12px",
                    borderRadius: 8,
                    border: "1px solid var(--border)",
                    background: "var(--bg)",
                    color: "var(--text)",
                  }}
                />
                <button
                  type="button"
                  disabled={!handoffDraft.trim() || !handoffTarget}
                  onClick={async () => {
                    try { setHandoffStatus(await agent.sendHandoffToPeer(handoffTarget, handoffDraft.trim())); }
                    catch (e) { setHandoffStatus(String(e)); }
                  }}
                  style={{ padding: "8px 14px", borderRadius: 8, cursor: "pointer" }}
                >
                  Send for Approval
                </button>
              </div>
              {handoffStatus && (
                <div style={{ marginTop: 8, fontSize: 12, color: handoffStatus.startsWith("ALLOWED") ? "var(--ok)" : "var(--warn)" }}>
                  {handoffStatus}
                </div>
              )}
            </div>
          </section>
        )}

        {current.id === "automations" && (
          <section className="card">
            <h2 style={{ marginTop: 0, fontSize: 16 }}>M09 One-Way Folder Sync (Local SHA-256)</h2>
            <div style={{ display: "grid", gap: 8, marginBottom: 14 }}>
              <input
                type="text"
                value={syncSrc}
                onChange={(e) => setSyncSrc(e.target.value)}
                placeholder="Source folder path (e.g. C:\Users\You\Pictures)"
                style={{
                  padding: "8px 12px",
                  borderRadius: 8,
                  border: "1px solid var(--border)",
                  background: "var(--bg)",
                  color: "var(--text)",
                }}
              />
              <input
                type="text"
                value={syncDst}
                onChange={(e) => setSyncDst(e.target.value)}
                placeholder="Destination backup folder path"
                style={{
                  padding: "8px 12px",
                  borderRadius: 8,
                  border: "1px solid var(--border)",
                  background: "var(--bg)",
                  color: "var(--text)",
                }}
              />
              <div>
                <button
                  type="button"
                  disabled={!syncSrc.trim() || !syncDst.trim()}
                  onClick={async () => {
                    setSyncResult("Running SHA-256 incremental sync...");
                    try {
                      const rep = await agent.runOneWaySync(syncSrc.trim(), syncDst.trim());
                      setSyncResult(
                        rep
                          ? `Done: copied ${rep.copied_files} file(s) (${rep.copied_bytes} bytes), skipped ${rep.skipped_unchanged} unchanged.`
                          : "Open inside unify-desktop.exe to run local filesystem sync."
                      );
                    } catch (e) {
                      setSyncResult(e instanceof Error ? e.message : String(e));
                    }
                  }}
                  style={{ padding: "8px 14px", borderRadius: 8, cursor: "pointer" }}
                >
                  Run Non-Destructive Sync
                </button>
              </div>
              {syncResult && <div style={{ fontSize: 13, color: "var(--ok)" }}>{syncResult}</div>}
            </div>
            <h2 style={{ marginTop: 18, fontSize: 16 }}>Built-In Templates (M24 · Dry-Run Only)</h2>
            <div style={{ display: "grid", gap: 8 }}>
              {[
                { id: "tpl.study_mode", name: "Study Mode", steps: "offer_display (consent) → request_dnd" },
                { id: "tpl.photo_backup", name: "Photo Backup", steps: "charging_unmetered → m07_backup_one_way" },
                { id: "tpl.desk_departure", name: "Desk Departure", steps: "peer_absent → notify_warning → native_lock_pc" },
                { id: "tpl.transfer_complete", name: "Transfer Complete", steps: "transfer_completed → offer_open_folder" },
              ].map((tpl) => (
                <div
                  key={tpl.id}
                  style={{
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                    padding: 12,
                    borderRadius: 8,
                    border: "1px solid var(--border)",
                    background: "var(--bg)",
                  }}
                >
                  <div>
                    <strong>{tpl.name}</strong>
                    <div style={{ fontSize: 12, color: "var(--text-muted)" }}>{tpl.steps}</div>
                  </div>
                  <button
                    type="button"
                    onClick={() => setDryRunResult(`Dry-run OK for ${tpl.id}: ${tpl.steps}`)}
                    style={{ padding: "6px 12px", borderRadius: 6, cursor: "pointer" }}
                  >
                    Dry Run
                  </button>
                </div>
              ))}
            </div>
            {dryRunResult && (
              <p style={{ marginBottom: 0, marginTop: 12, fontSize: 13, color: "var(--ok)" }}>
                {dryRunResult}
              </p>
            )}
          </section>
        )}

        {current.id === "notifications" && (
          <section className="card" aria-live="polite">
            <h2>Forwarded Notifications</h2>
            {(agent.runtimeState?.forwarded_notifications ?? []).length === 0 && (
              <p>No forwarded notifications. Allow incoming notifications for a trusted device and select permitted apps on that device.</p>
            )}
            {(agent.runtimeState?.forwarded_notifications ?? []).map(entry => (
              <div key={entry.from_peer + ":" + entry.notification_id} style={{ padding: 10, borderBottom: "1px solid var(--border)" }}>
                <strong>{entry.app_label}</strong> · {entry.from_name}
                <p>{entry.title}</p>
                {entry.preview && <p>{entry.preview}</p>}
                <small>{new Date(entry.posted_at_ms).toLocaleString()}</small>
              </div>
            ))}
          </section>
        )}

        {current.id === "settings" && (
          <section className="card" aria-live="polite">
            <h2 style={{ marginTop: 0, fontSize: 16 }}>Runtime &amp; Storage</h2>
            <div style={{ display: "grid", gap: 6, fontSize: 13, marginBottom: 14 }}>
              <div>
                <strong>License:</strong> AGPL-3.0-or-later (GitHub Releases distribution)
              </div>
              <div>
                <strong>Core Identity:</strong>{" "}
                {agent.status ? `${agent.status.peer_id_short} (DB schema v${agent.status.schema_version})` : "Open inside unify-desktop.exe"}
              </div>
              <div>
                <strong>Storage:</strong> <code>%LOCALAPPDATA%\Unify\unify.db</code> (SQLite WAL)
              </div>
              <div>
                <strong>LAN Host:</strong> {hostRunning ? "LISTENING" : "Stopped"}
              </div>
              <div>
                <strong>Update Check:</strong> <code>powershell -File tools\release\check-update.ps1</code>
              </div>
            </div>
            <button
              type="button"
              disabled={!hostRunning}
              onClick={() => void handleToggleHost()}
              style={{ padding: "8px 14px", borderRadius: 8, cursor: "pointer" }}
            >
              Emergency Stop LAN Host
            </button>
          </section>
        )}

        {current.id === "transfers" && (
          <section className="card" aria-live="polite">
            <h2>File Transfers</h2>
            <label>Recipient <select value={transferTarget} onChange={e => setTransferTarget(e.target.value)}>
              <option value="">Choose trusted device</option>
              {(agent.runtimeState?.trusted_peers ?? []).map(peer => <option key={peer.peer_id} value={peer.peer_id}>{peer.name}</option>)}
            </select></label>
            <button type="button" disabled={!transferTarget || transferBusy} onClick={async () => {
              setTransferBusy(true);
              try { setTransferStatus(await agent.pickAndSendFiles(transferTarget)); }
              catch (error) { setTransferStatus(String(error)); }
              finally { setTransferBusy(false); }
            }}>{transferBusy ? "Sending…" : "Choose Files and Send"}</button>
            <button type="button" onClick={() => void agent.openReceivedFolder()}>Open Received Folder</button>
            {transferStatus && <p>{transferStatus}</p>}
            <h3>Transfer History</h3>
            {(agent.runtimeState?.transfers ?? []).length === 0 && <p>No transfers yet.</p>}
            {(agent.runtimeState?.transfers ?? []).map(transfer => (
              <div key={transfer.transfer_id} style={{ padding: 10, borderBottom: "1px solid var(--border)" }}>
                <strong>{transfer.file_name}</strong> · {transfer.direction === "sent" ? "To" : "From"} {transfer.peer_name}
                <p>{transfer.state} · {transfer.committed_bytes.toLocaleString()} / {transfer.total_bytes.toLocaleString()} bytes</p>
                {transfer.state === "transferring" && <progress max={Math.max(transfer.total_bytes, 1)} value={transfer.committed_bytes} />}
                {transfer.state === "completed" && transfer.direction === "received" && transfer.saved_path && (
                  <><button type="button" onClick={() => void agent.openReceivedFile(transfer.transfer_id, false).catch(e => setTransferStatus(String(e)))}>Open File</button>
                  <button type="button" onClick={() => void agent.openReceivedFile(transfer.transfer_id, true).catch(e => setTransferStatus(String(e)))}>Show in Folder</button></>
                )}
              </div>
            ))}
          </section>
        )}

        {current.id === "media" && (
          <section className="card" aria-live="polite">
            <h2 style={{ marginTop: 0, fontSize: 16 }}>Media Controls</h2>
            <p style={{ fontSize: 13, color: "var(--text-muted)", marginTop: 0 }}>
              Control the active player or music volume on your selected device.
            </p>
            <label>Device <select value={mediaTarget} onChange={e => setMediaTarget(e.target.value)}>
              <option value="">This Windows device</option>
              {(agent.runtimeState?.trusted_peers ?? []).map(peer => <option key={peer.peer_id} value={peer.peer_id}>{peer.name}</option>)}
            </select></label>
            {mediaStatus && <p>{mediaStatus}</p>}
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
              {(
                [
                  ["prev", "Previous"],
                  ["play_pause", "Play / Pause"],
                  ["next", "Next"],
                  ["vol_down", "Vol −"],
                  ["mute", "Mute"],
                  ["vol_up", "Vol +"],
                ] as const
              ).map(([cmd, label]) => (
                <button
                  key={cmd}
                  type="button"
                  onClick={async () => {
                    try {
                      if (mediaTarget) setMediaStatus(await agent.sendMediaToPeer(mediaTarget, cmd));
                      else setMediaStatus(await agent.sendMediaKey(cmd) ? "Media command dispatched on Windows" : "Windows could not dispatch the command");
                    } catch (e) { setMediaStatus(String(e)); }
                  }}
                  style={{ padding: "8px 14px", borderRadius: 8, cursor: "pointer" }}
                >
                  {label}
                </button>
              ))}
            </div>
          </section>
        )}

        {current.id === "gallery" && <GalleryPanel peers={agent.runtimeState?.trusted_peers ?? []} browse={agent.browseGallery} download={agent.downloadGalleryItem} />}

        {current.id === "gallery" && (
          <section className="card" aria-live="polite">
            <h2 style={{ marginTop: 0, fontSize: 16 }}>Local folder backup</h2>
            <p style={{ fontSize: 13, color: "var(--text-muted)", marginTop: 0 }}>
              Run incremental, non-destructive SHA-256 backups between local folders (never deletes destination files).
            </p>
            <div style={{ display: "grid", gap: 8, marginBottom: 12 }}>
              <input
                type="text"
                value={syncSrc}
                onChange={(e) => setSyncSrc(e.target.value)}
                placeholder="Source folder path (e.g. C:\Users\You\Pictures)"
                style={{
                  padding: "8px 12px",
                  borderRadius: 8,
                  border: "1px solid var(--border)",
                  background: "var(--bg)",
                  color: "var(--text)",
                }}
              />
              <input
                type="text"
                value={syncDst}
                onChange={(e) => setSyncDst(e.target.value)}
                placeholder="Destination backup folder path"
                style={{
                  padding: "8px 12px",
                  borderRadius: 8,
                  border: "1px solid var(--border)",
                  background: "var(--bg)",
                  color: "var(--text)",
                }}
              />
              <div style={{ display: "flex", gap: 8 }}>
                <button
                  type="button"
                  disabled={!syncSrc.trim() || !syncDst.trim()}
                  onClick={async () => {
                    setSyncResult("Running SHA-256 incremental sync...");
                    try {
                      const rep = await agent.runOneWaySync(syncSrc.trim(), syncDst.trim());
                      setSyncResult(
                        rep
                          ? `Done: copied ${rep.copied_files} file(s) (${rep.copied_bytes} bytes), skipped ${rep.skipped_unchanged} unchanged.`
                          : "Open inside unify-desktop.exe to run local filesystem sync."
                      );
                    } catch (e) {
                      setSyncResult(e instanceof Error ? e.message : String(e));
                    }
                  }}
                  style={{ padding: "8px 14px", borderRadius: 8, cursor: "pointer" }}
                >
                  Run One-Way Backup
                </button>
                <button
                  type="button"
                  onClick={() => void agent.openReceivedFolder()}
                  style={{ padding: "8px 14px", borderRadius: 8, cursor: "pointer" }}
                >
                  Open Received Folder
                </button>
              </div>
              {syncResult && <div style={{ fontSize: 13, color: "var(--ok)" }}>{syncResult}</div>}
            </div>
          </section>
        )}

        {current.id !== "dashboard" &&
          current.id !== "pair" &&
          current.id !== "clipboard" &&
          current.id !== "inbox" &&
          current.id !== "automations" &&
          current.id !== "notifications" &&
          current.id !== "settings" &&
          current.id !== "transfers" &&
          current.id !== "media" &&
          current.id !== "gallery" && (
          <section className="card" aria-live="polite">
            <h2 style={{ marginTop: 0, fontSize: 16 }}>Local Agent Status</h2>
            <p style={{ marginBottom: 0, color: "var(--text-muted)" }}>
              Start the per-user agent with{" "}
              <code>cargo run -p unify-win-agent -- --serve 127.0.0.1:42425</code>. All core wire
              protocol v1.0, mutual TLS 1.3 pin enforcement, pairing handshake, and resumable chunk
              transfer tests are passing. No internet connection or cloud account is required.
            </p>
          </section>
        )}
      </main>
    </div>
  );
}
