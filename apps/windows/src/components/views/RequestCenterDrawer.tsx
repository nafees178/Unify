import { useEffect, useState } from "react";
import { Check, ExternalLink, Link2, Loader2, ShieldCheck, X } from "lucide-react";
import type { PendingPairingView, RuntimeSnapshot } from "../../hooks/useUnifyAgent";
import { formatSasCode, humanizeSessionKind } from "../../lib/errorCopy";
import { DeviceIcon } from "../ui/DeviceIcon";
import { EmptyState, FriendlyErrorCard, ModalBackdrop, ToggleSwitch } from "../ui/Primitives";

interface PairingRequestModalProps {
  pairing: PendingPairingView | null;
  accepted: boolean;
  allowRecommended: boolean;
  error?: string | null;
  onAllowRecommendedChange: (next: boolean) => void;
  onAccept: (reqId: string, allowRecommended: boolean) => void;
  onReject: (reqId: string) => void;
  onDismiss: (reqId: string) => void;
}

interface RequestCenterDrawerProps {
  open: boolean;
  runtime: RuntimeSnapshot | null;
  error?: string | null;
  onClearError?: () => void;
  onClose: () => void;
  onAcceptPairing: (reqId: string, allowRecommended?: boolean) => void;
  onRejectPairing: (reqId: string) => void;
  onResolveHandoff: (activityId: string, open: boolean) => void;
  onApproveAudio: (sessionId: string) => void;
  onApproveDisplay?: (sessionId: string) => void;
  onStopMedia: (sessionId: string) => void;
}

function formatCountdown(expiresAtMs: number, nowMs: number): { label: string; expiring: boolean } {
  const remaining = Math.max(0, Math.ceil((expiresAtMs - nowMs) / 1000));
  if (remaining === 0) return { label: "Expired", expiring: true };
  const mins = Math.floor(remaining / 60);
  const secs = remaining % 60;
  return {
    label: mins > 0 ? `Expires in ${mins}m ${secs.toString().padStart(2, "0")}s` : `Expires in ${secs}s`,
    expiring: remaining <= 20,
  };
}

function formatDeviceType(type: string): string {
  switch (type.toLowerCase()) {
    case "phone":
    case "android":
      return "Phone";
    case "tablet":
      return "Tablet";
    case "desktop":
    case "windows":
      return "PC";
    default:
      return type ? type.charAt(0).toUpperCase() + type.slice(1) : "Device";
  }
}

export function PairingRequestModal({
  pairing,
  accepted,
  allowRecommended,
  error,
  onAllowRecommendedChange,
  onAccept,
  onReject,
  onDismiss,
}: PairingRequestModalProps) {
  const [nowMs, setNowMs] = useState(() => Date.now());

  useEffect(() => {
    if (!pairing) return;
    setNowMs(Date.now());
    const timer = window.setInterval(() => setNowMs(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [pairing?.request_id]);

  if (!pairing) return null;

  const countdown = formatCountdown(pairing.expires_at_ms, nowMs);
  const expired = countdown.label === "Expired";

  return (
    <ModalBackdrop
      open
      className="pairing-modal"
      ariaLabel={`Pairing request from ${pairing.remote_name}`}
      onClose={() => onDismiss(pairing.request_id)}
    >
      <div className="pairing-modal-card" onClick={e => e.stopPropagation()}>
        <div style={{ display: "flex", alignItems: "flex-start", justifyContent: "space-between", gap: 12 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <span className="pill accent">
              {pairing.direction === "Incoming" ? "Incoming pairing" : "Confirm pairing"}
            </span>
          </div>
          <button
            type="button"
            className="btn-icon"
            aria-label="Hide pairing modal"
            title="Hide (remains in Requests)"
            onClick={() => onDismiss(pairing.request_id)}
          >
            <X size={16} />
          </button>
        </div>

        {/* Pulsing Link Visual: [PC] —···— [Phone] */}
        <div className="pairing-link-visual" aria-hidden="true">
          <div className="pairing-device-chip">
            <DeviceIcon type="desktop" size={24} />
          </div>
          <div className="pairing-link-line">
            <span style={{ width: 18, height: 1, background: "var(--border-strong)" }} />
            <span className="pairing-link-dot" />
            <span className="pairing-link-dot" />
            <span className="pairing-link-dot" />
            <span style={{ width: 18, height: 1, background: "var(--border-strong)" }} />
          </div>
          <div className="pairing-device-chip remote">
            <DeviceIcon type={pairing.remote_device_type} size={24} />
          </div>
        </div>

        <div style={{ textAlign: "center" }}>
          <h2 style={{ margin: 0, fontSize: 19, fontWeight: 700, letterSpacing: "-0.02em", color: "var(--text)" }}>
            {pairing.remote_name}
          </h2>
          <p className="page-subtitle" style={{ fontSize: 12.5, marginTop: 4, fontVariantNumeric: "tabular-nums" }}>
            {formatDeviceType(pairing.remote_device_type)}
            {pairing.remote_addr ? ` · ${pairing.remote_addr}` : ""}
          </p>
        </div>

        <div className="sas-code-box">
          <div style={{ fontSize: 11, fontWeight: 600, letterSpacing: "0.08em", textTransform: "uppercase", color: "var(--text-muted)" }}>
            Verification code
          </div>
          <div className="sas-digits" style={{ letterSpacing: "0.22em", paddingLeft: "0.22em" }}>
            {formatSasCode(pairing.sas_code)}
          </div>
          <div className={`sas-countdown ${countdown.expiring ? "expiring" : ""}`}>
            {countdown.label}
          </div>
        </div>

        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 14,
            padding: "11px 13px",
            borderRadius: "var(--radius-sm)",
            background: "var(--sidebar)",
            border: "1px solid var(--border-subtle)",
          }}
        >
          <div>
            <div style={{ fontSize: 13, fontWeight: 600, color: "var(--text)" }}>
              Allow all recommended permissions
            </div>
            <div style={{ fontSize: 11.5, color: "var(--text-secondary)", marginTop: 2 }}>
              Files, clipboard, gallery, notifications, media, health &amp; handoff. Remote input stays off.
            </div>
          </div>
          <ToggleSwitch
            checked={allowRecommended}
            disabled={accepted}
            label="Allow all recommended permissions"
            onChange={onAllowRecommendedChange}
          />
        </div>

        {error && <FriendlyErrorCard error={error} peerName={pairing.remote_name} />}

        {accepted ? (
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10 }}>
            <span className="pill info" style={{ padding: "5px 11px" }}>
              <Loader2 size={13} style={{ animation: "spin 1s linear infinite" }} />
              Waiting for {pairing.remote_name} to confirm…
            </span>
            <button type="button" className="btn btn-sm btn-ghost" onClick={() => onReject(pairing.request_id)}>
              Cancel
            </button>
          </div>
        ) : (
          <div style={{ display: "flex", gap: 8 }}>
            <button
              type="button"
              className="btn"
              style={{ flex: 0.9 }}
              onClick={() => onReject(pairing.request_id)}
            >
              Decline
            </button>
            <button
              type="button"
              className="btn btn-primary"
              style={{ flex: 1.4 }}
              disabled={expired}
              onClick={() => onAccept(pairing.request_id, allowRecommended)}
            >
              <Check size={15} strokeWidth={2.5} />
              {allowRecommended ? "Pair & Allow" : "Codes match"}
            </button>
          </div>
        )}
      </div>
    </ModalBackdrop>
  );
}

export function RequestCenterDrawer({
  open,
  runtime,
  error,
  onClearError,
  onClose,
  onAcceptPairing,
  onRejectPairing,
  onResolveHandoff,
  onApproveAudio,
  onApproveDisplay,
  onStopMedia,
}: RequestCenterDrawerProps) {
  const [acceptedIds, setAcceptedIds] = useState<Record<string, boolean>>({});
  const [nowMs, setNowMs] = useState(() => Date.now());

  const pairings = runtime?.pending_pairings ?? [];

  useEffect(() => {
    if (!open || pairings.length === 0) return;
    setNowMs(Date.now());
    const timer = window.setInterval(() => setNowMs(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [open, pairings.length]);

  useEffect(() => {
    const activeIds = new Set(pairings.map(p => p.request_id));
    setAcceptedIds(prev => {
      let changed = false;
      const next: Record<string, boolean> = {};
      for (const [id, val] of Object.entries(prev)) {
        if (activeIds.has(id)) next[id] = val;
        else changed = true;
      }
      return changed ? next : prev;
    });
  }, [pairings]);

  if (!open) return null;

  const handoffs = runtime?.pending_handoffs ?? [];
  const mediaRequests = (runtime?.media_sessions ?? []).filter(
    s => s.direction === "source" && s.state === "pending" && !s.initiated_locally,
  );
  const activeSessions = (runtime?.media_sessions ?? []).filter(
    s => s.state === "active" || (s.direction === "viewer" && s.state === "pending"),
  );
  const total = pairings.length + handoffs.length + mediaRequests.length;

  return (
    <div className="drawer-backdrop" onClick={onClose}>
      <aside
        className="drawer-panel"
        role="dialog"
        aria-modal="true"
        aria-label="Incoming requests"
        onClick={e => e.stopPropagation()}
      >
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

        {error && (
          <FriendlyErrorCard
            error={error}
            extraActions={onClearError ? (
              <button type="button" className="btn btn-sm" onClick={onClearError}>Dismiss</button>
            ) : undefined}
          />
        )}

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
                      <div style={{ fontWeight: 600, fontSize: 13.5 }}>{humanizeSessionKind(s.kind)}</div>
                      <div style={{ fontSize: 12, color: "var(--text-secondary)", fontVariantNumeric: "tabular-nums" }}>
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

            {pairings.map(req => {
              const accepted = Boolean(acceptedIds[req.request_id]);
              const countdown = formatCountdown(req.expires_at_ms, nowMs);
              return (
                <div key={req.request_id} className="card card-compact" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                  <div style={{ fontWeight: 600, fontSize: 14 }}>
                    {req.direction === "Incoming" ? "Pairing request" : "Verify pairing"} · {req.remote_name}
                  </div>
                  <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                    {accepted
                      ? `Waiting for ${req.remote_name} to confirm the code on its screen…`
                      : "Confirm this 6-digit code matches on both devices:"}
                  </div>
                  <div className="sas-code-box" style={{ padding: "12px 10px" }}>
                    <div className="sas-digits" style={{ fontSize: 28 }}>{formatSasCode(req.sas_code)}</div>
                    <div className={`sas-countdown ${countdown.expiring ? "expiring" : ""}`}>{countdown.label}</div>
                  </div>
                  {accepted ? (
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                      <span className="pill info">
                        <Loader2 size={12} style={{ animation: "spin 1s linear infinite" }} />
                        Waiting for {req.remote_name}…
                      </span>
                      <button
                        type="button"
                        className="btn btn-sm btn-ghost"
                        onClick={() => onRejectPairing(req.request_id)}
                      >
                        Cancel
                      </button>
                    </div>
                  ) : (
                    <div style={{ display: "flex", gap: 8 }}>
                      <button
                        type="button"
                        className="btn btn-primary btn-sm"
                        style={{ flex: 1 }}
                        disabled={countdown.label === "Expired"}
                        onClick={() => {
                          setAcceptedIds(prev => ({ ...prev, [req.request_id]: true }));
                          onAcceptPairing(req.request_id, true);
                        }}
                      >
                        <Check size={13} /> Pair &amp; Allow
                      </button>
                      <button type="button" className="btn btn-sm" onClick={() => onRejectPairing(req.request_id)}>
                        Decline
                      </button>
                    </div>
                  )}
                </div>
              );
            })}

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
                  {humanizeSessionKind(s.kind)} request
                </div>
                <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                  {s.kind === "windows_audio"
                    ? "A paired device asked to listen to this PC's audio."
                    : s.kind === "windows_display"
                      ? `A paired device asked to extend this PC's desktop (${s.width || 1920}×${s.height || 1080} · ${s.fps || 60} FPS).`
                      : "A paired device requested a live media session."}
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
