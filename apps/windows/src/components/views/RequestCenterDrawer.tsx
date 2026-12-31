import { Check, ExternalLink, Link2, ShieldCheck, X } from "lucide-react";
import type { RuntimeSnapshot } from "../../hooks/useUnifyAgent";
import { EmptyState } from "../ui/Primitives";

interface RequestCenterDrawerProps {
  open: boolean;
  runtime: RuntimeSnapshot | null;
  onClose: () => void;
  onAcceptPairing: (reqId: string) => void;
  onRejectPairing: (reqId: string) => void;
  onResolveHandoff: (activityId: string, open: boolean) => void;
  onApproveAudio: (sessionId: string) => void;
  onApproveDisplay?: (sessionId: string) => void;
  onStopMedia: (sessionId: string) => void;
}

export function RequestCenterDrawer({
  open,
  runtime,
  onClose,
  onAcceptPairing,
  onRejectPairing,
  onResolveHandoff,
  onApproveAudio,
  onApproveDisplay,
  onStopMedia,
}: RequestCenterDrawerProps) {
  if (!open) return null;

  const pairings = runtime?.pending_pairings ?? [];
  const handoffs = runtime?.pending_handoffs ?? [];
  const mediaRequests = (runtime?.media_sessions ?? []).filter(
    s => s.direction === "source" && s.state === "pending",
  );
  const activeSessions = (runtime?.media_sessions ?? []).filter(
    s => s.state === "active" || (s.direction === "viewer" && s.state === "pending"),
  );
  const total = pairings.length + handoffs.length + mediaRequests.length;

  return (
    <div className="drawer-backdrop" onClick={onClose}>
      <aside className="drawer-panel" aria-label="Incoming requests" onClick={e => e.stopPropagation()}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
          <div>
            <h2 className="section-heading">Requests</h2>
            <p className="page-subtitle" style={{ fontSize: 12.5 }}>
              {total === 0 ? "All caught up" : `${total} pending request${total === 1 ? "" : "s"}`}
            </p>
          </div>
          <button type="button" className="btn-icon" aria-label="Close requests" onClick={onClose}>
            <X size={18} />
          </button>
        </div>

        {total === 0 && activeSessions.length === 0 ? (
          <EmptyState
            icon={<ShieldCheck size={28} strokeWidth={1.5} />}
            title="No pending requests"
            description="Pairing codes, link handoffs, and incoming screen or audio requests will appear here from any screen."
          />
        ) : (
          <div className="list-stack">
            {activeSessions.length > 0 && (
              <>
                <div className="nav-section-label" style={{ paddingLeft: 0 }}>Active sessions ({activeSessions.length})</div>
                {activeSessions.map(s => (
                  <div key={s.session_id} className="card card-compact" style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                    <div>
                      <div style={{ fontWeight: 600, fontSize: 13.5 }}>
                        {s.kind === "windows_display"
                          ? "Extended display"
                          : s.kind === "android_mirror"
                            ? "Screen mirroring"
                            : s.kind === "android_camera"
                              ? "Continuity camera"
                              : s.kind === "wireless_mic"
                                ? "Wireless microphone"
                                : "Audio streaming"}
                      </div>
                      <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                        {s.state === "active" ? `Live · ${s.frames} frames` : "Waiting for remote approval…"}
                      </div>
                    </div>
                    <button type="button" className="btn btn-danger btn-sm" onClick={() => onStopMedia(s.session_id)}>
                      Stop
                    </button>
                  </div>
                ))}
              </>
            )}
            {pairings.map(req => (
              <div key={req.request_id} className="card card-compact" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                <div style={{ fontWeight: 600, fontSize: 14 }}>
                  {req.direction === "Incoming" ? "Pairing request" : "Waiting for approval"} · {req.remote_name}
                </div>
                <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                  Confirm matching code on both devices:
                </div>
                <div
                  style={{
                    fontFamily: "ui-monospace, Consolas, monospace",
                    fontSize: 22,
                    fontWeight: 700,
                    letterSpacing: "0.18em",
                    textAlign: "center",
                    padding: "10px",
                    borderRadius: 8,
                    background: "var(--bg)",
                    border: "1px solid var(--border)",
                  }}
                >
                  {req.sas_code}
                </div>
                <div style={{ display: "flex", gap: 8 }}>
                  <button type="button" className="btn btn-primary btn-sm" style={{ flex: 1 }} onClick={() => onAcceptPairing(req.request_id)}>
                    <Check size={13} /> Codes match
                  </button>
                  <button type="button" className="btn btn-sm" onClick={() => onRejectPairing(req.request_id)}>
                    Decline
                  </button>
                </div>
              </div>
            ))}

            {handoffs.map(h => (
              <div key={h.activity_id} className="card card-compact" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                <div style={{ display: "flex", alignItems: "center", gap: 8, fontWeight: 600, fontSize: 13.5 }}>
                  <Link2 size={15} style={{ color: "var(--accent)" }} />
                  Link from {h.from_name}
                </div>
                <div style={{ fontSize: 12.5, color: "var(--text-secondary)", overflowWrap: "anywhere" }}>{h.url}</div>
                <div style={{ display: "flex", gap: 8 }}>
                  <button type="button" className="btn btn-primary btn-sm" onClick={() => onResolveHandoff(h.activity_id, true)}>
                    <ExternalLink size={13} /> Open
                  </button>
                  <button type="button" className="btn btn-sm" onClick={() => onResolveHandoff(h.activity_id, false)}>
                    Decline
                  </button>
                </div>
              </div>
            ))}

            {mediaRequests.map(s => (
              <div key={s.session_id} className="card card-compact" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                <div style={{ fontWeight: 600, fontSize: 13.5 }}>
                  {s.kind === "windows_audio"
                    ? "PC audio share request"
                    : s.kind === "windows_display"
                      ? "Extended display request"
                      : "Media session request"}
                </div>
                <div style={{ display: "flex", gap: 8 }}>
                  {s.kind === "windows_audio" && (
                    <button type="button" className="btn btn-primary btn-sm" onClick={() => onApproveAudio(s.session_id)}>
                      Allow audio
                    </button>
                  )}
                  {s.kind === "windows_display" && onApproveDisplay && (
                    <button type="button" className="btn btn-primary btn-sm" onClick={() => onApproveDisplay(s.session_id)}>
                      Allow &amp; extend
                    </button>
                  )}
                  <button type="button" className="btn btn-danger btn-sm" onClick={() => onStopMedia(s.session_id)}>
                    Decline
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </aside>
    </div>
  );
}
