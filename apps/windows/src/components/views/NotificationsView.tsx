import { useEffect, useMemo, useState } from "react";
import { Bell, CheckCircle2, Search, Send, Smartphone, Trash2, X } from "lucide-react";
import type { RuntimeSnapshot } from "../../hooks/useUnifyAgent";
import { formatRelativeTime } from "../ui/DeviceIcon";
import { EmptyState, FriendlyErrorCard, ToggleSwitch } from "../ui/Primitives";

type TauriInvokeFn = <T = unknown>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
function getTauriInvoke(): TauriInvokeFn | null {
  const win = window as unknown as { __TAURI_INTERNALS__?: { invoke?: TauriInvokeFn } };
  return typeof win.__TAURI_INTERNALS__?.invoke === "function"
    ? win.__TAURI_INTERNALS__.invoke.bind(win.__TAURI_INTERNALS__)
    : null;
}

const FORWARD_ENABLED_KEY = "unify.notifications.forward_enabled.v1";
const DISMISSED_IDS_KEY = "unify.notifications.dismissed_ids.v1";
const QUICK_REPLIES = ["OK", "On my way", "Call you soon", "Thanks!"];

export function NotificationsView({ runtime }: { runtime: RuntimeSnapshot | null }) {
  const peers = runtime?.trusted_peers ?? [];
  const notifications = runtime?.forwarded_notifications ?? [];

  const [forwardEnabled, setForwardEnabled] = useState(() => {
    try {
      const saved = localStorage.getItem(FORWARD_ENABLED_KEY);
      return saved === null ? true : saved === "true";
    } catch {
      return true;
    }
  });
  const [targetPeerId, setTargetPeerId] = useState(() => peers.find(p => p.online)?.peer_id ?? peers[0]?.peer_id ?? "");
  const [title, setTitle] = useState("");
  const [body, setBody] = useState("");
  const [sending, setSending] = useState(false);
  const [sendSuccess, setSendSuccess] = useState("");
  const [sendError, setSendError] = useState("");

  const [query, setQuery] = useState("");
  const [deviceFilter, setDeviceFilter] = useState("all");
  const [dismissedIds, setDismissedIds] = useState<Record<string, boolean>>(() => {
    try {
      const raw = localStorage.getItem(DISMISSED_IDS_KEY);
      return raw ? JSON.parse(raw) : {};
    } catch {
      return {};
    }
  });
  const [replyOpenId, setReplyOpenId] = useState<string | null>(null);
  const [replyDraft, setReplyDraft] = useState("");
  const [replyBusy, setReplyBusy] = useState(false);
  const [actionToast, setActionToast] = useState("");

  useEffect(() => {
    try {
      localStorage.setItem(DISMISSED_IDS_KEY, JSON.stringify(dismissedIds));
    } catch { /* ignore */ }
    window.dispatchEvent(new Event("unify:notif-read-change"));
  }, [dismissedIds]);

  const sendReplyToNotif = async (peerId: string, notifId: string, text: string) => {
    const invoke = getTauriInvoke();
    const clean = text.trim();
    if (!invoke || !clean) return;
    setReplyBusy(true);
    setActionToast("");
    try {
      await invoke("reply_notification", { peerIdHex: peerId, notificationId: notifId, text: clean });
      setActionToast("Reply sent.");
      setReplyDraft("");
      setReplyOpenId(null);
    } catch (e) {
      setActionToast(e instanceof Error ? e.message : String(e));
    } finally {
      setReplyBusy(false);
    }
  };

  const markReadOnPhone = async (peerId: string, notifId: string) => {
    const invoke = getTauriInvoke();
    setDismissedIds(prev => ({ ...prev, [notifId]: true }));
    if (invoke) {
      try {
        await invoke("mark_notification_read", { peerIdHex: peerId, notificationId: notifId });
      } catch { /* best-effort */ }
    }
  };

  const dismissOnPhone = async (peerId: string, notifId: string) => {
    const invoke = getTauriInvoke();
    setDismissedIds(prev => ({ ...prev, [notifId]: true }));
    if (invoke) {
      try {
        await invoke("dismiss_notification", { peerIdHex: peerId, notificationId: notifId });
      } catch { /* best-effort */ }
    }
  };

  const hasOnlinePeer = peers.some(p => p.online);

  useEffect(() => {
    try {
      localStorage.setItem(FORWARD_ENABLED_KEY, String(forwardEnabled));
    } catch {
      /* ignore */
    }
  }, [forwardEnabled]);

  useEffect(() => {
    const valid = targetPeerId && peers.some(p => p.peer_id === targetPeerId);
    const currentOnline = valid && peers.some(p => p.peer_id === targetPeerId && p.online);
    const preferred = peers.find(p => p.online)?.peer_id ?? peers[0]?.peer_id ?? "";
    if ((!valid || !currentOnline) && preferred && preferred !== targetPeerId && (!valid || hasOnlinePeer)) {
      setTargetPeerId(preferred);
    } else if (!valid && !preferred && targetPeerId) {
      setTargetPeerId("");
    }
  }, [peers, hasOnlinePeer, targetPeerId]);

  const selectedPeer = peers.find(p => p.peer_id === targetPeerId);

  const visibleNotifications = useMemo(() => {
    const q = query.trim().toLowerCase();
    return notifications.filter(n => {
      if (dismissedIds[n.notification_id]) return false;
      if (deviceFilter !== "all" && n.from_peer !== deviceFilter) return false;
      if (!q) return true;
      return (
        n.title.toLowerCase().includes(q) ||
        n.preview.toLowerCase().includes(q) ||
        n.app_label.toLowerCase().includes(q) ||
        n.from_name.toLowerCase().includes(q)
      );
    });
  }, [notifications, dismissedIds, deviceFilter, query]);

  const uniqueSources = useMemo(() => {
    const seen = new Map<string, string>();
    for (const n of notifications) {
      if (!seen.has(n.from_peer)) seen.set(n.from_peer, n.from_name);
    }
    return Array.from(seen.entries());
  }, [notifications]);

  const dismissedCount = useMemo(
    () => notifications.filter(n => dismissedIds[n.notification_id]).length,
    [notifications, dismissedIds],
  );

  const handleSendNotification = async () => {
    setSendError("");
    setSendSuccess("");
    if (!forwardEnabled) {
      setSendError("Turn on Forward to Phone to send notifications to your device.");
      return;
    }
    if (!selectedPeer?.online) {
      setSendError("Open Unify on your phone to connect before sending a notification.");
      return;
    }
    const cleanTitle = title.trim();
    const cleanBody = body.trim();
    if (!cleanTitle && !cleanBody) {
      setSendError("Enter a notification title or message.");
      return;
    }
    const invoke = getTauriInvoke();
    if (!invoke) {
      setSendError("Unify desktop runtime unavailable.");
      return;
    }
    setSending(true);
    try {
      await invoke("send_pc_notification_to_peer", {
        peerIdHex: selectedPeer.peer_id,
        title: cleanTitle || "Unify Desktop",
        body: cleanBody,
      });
      setSendSuccess(`Notification sent to ${selectedPeer.name}.`);
      setTitle("");
      setBody("");
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      if (/unknown command|not found|send_pc_notification_to_peer/i.test(msg)) {
        setSendError("PC → Phone notification forwarding isn't available in this backend build yet. Restart or rebuild the desktop app to enable it.");
      } else {
        setSendError(msg);
      }
    } finally {
      setSending(false);
    }
  };

  const handleClearVisible = () => {
    if (visibleNotifications.length === 0) return;
    setDismissedIds(prev => {
      const next = { ...prev };
      for (const n of visibleNotifications) next[n.notification_id] = true;
      return next;
    });
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      {/* PC -> Phone Forwarding Card */}
      <section className="card" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
          <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
            <div className="row-icon" style={{ background: "var(--accent-soft)", color: "var(--accent)" }}>
              <Smartphone size={17} />
            </div>
            <div>
              <h2 className="section-heading">Forward to Phone</h2>
              <p className="page-subtitle" style={{ fontSize: 12.5, marginTop: 2 }}>
                Push alerts or quick reminders straight from this PC to your paired device.
              </p>
            </div>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <span style={{ fontSize: 12.5, color: forwardEnabled ? "var(--text-secondary)" : "var(--text-muted)" }}>
              {forwardEnabled ? "Enabled" : "Paused"}
            </span>
            <ToggleSwitch
              checked={forwardEnabled}
              label="Enable forwarding PC notifications to phone"
              onChange={next => {
                setForwardEnabled(next);
                setSendError("");
                setSendSuccess("");
              }}
            />
          </div>
        </div>

        <div
          style={{
            display: "grid",
            gridTemplateColumns: "minmax(0, 1fr)",
            gap: 10,
            padding: 14,
            borderRadius: "var(--radius-sm)",
            background: "var(--sidebar)",
            border: "1px solid var(--border-subtle)",
            opacity: forwardEnabled ? 1 : 0.6,
          }}
        >
          <div style={{ display: "flex", gap: 10, flexWrap: "wrap", alignItems: "center" }}>
            <select
              className="select"
              aria-label="Target phone for notification"
              style={{ minWidth: 200 }}
              value={targetPeerId}
              disabled={!forwardEnabled || sending}
              onChange={e => {
                setTargetPeerId(e.target.value);
                setSendError("");
                setSendSuccess("");
              }}
            >
              <option value="">Select target device…</option>
              {peers.map(p => (
                <option key={p.peer_id} value={p.peer_id}>
                  {p.name} · {p.online ? "Online" : "Offline"}
                </option>
              ))}
            </select>
            {!hasOnlinePeer && (
              <span style={{ fontSize: 12.5, color: "var(--text-muted)" }}>
                {peers.length === 0
                  ? "Pair a phone in Devices first"
                  : "Open Unify on your phone to connect"}
              </span>
            )}
          </div>

          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(220px, 1fr))", gap: 10 }}>
            <input
              className="input"
              aria-label="Notification title"
              placeholder="Title (e.g. Build finished)"
              value={title}
              disabled={!forwardEnabled || sending}
              onChange={e => setTitle(e.target.value)}
            />
            <input
              className="input"
              aria-label="Notification message"
              placeholder="Message…"
              value={body}
              disabled={!forwardEnabled || sending}
              onChange={e => setBody(e.target.value)}
              onKeyDown={e => {
                if (e.key === "Enter" && !sending && forwardEnabled && selectedPeer?.online && (title.trim() || body.trim())) {
                  void handleSendNotification();
                }
              }}
            />
          </div>

          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10, flexWrap: "wrap" }}>
            <span style={{ fontSize: 12, color: "var(--text-muted)" }}>
              Delivered over your encrypted local network session.
            </span>
            <button
              type="button"
              className="btn btn-primary"
              disabled={!forwardEnabled || !selectedPeer?.online || sending || (!title.trim() && !body.trim())}
              onClick={() => void handleSendNotification()}
            >
              <Send size={14} />
              {sending ? "Sending…" : "Send notification to phone"}
            </button>
          </div>
        </div>

        {sendSuccess && !sendError && (
          <div className="alert ok" role="status" style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <CheckCircle2 size={15} />
            <span>{sendSuccess}</span>
          </div>
        )}
        {sendError && (
          <FriendlyErrorCard
            error={sendError}
            peerName={selectedPeer?.name}
            featureHint="Forward to phone"
            extraActions={
              <button type="button" className="btn btn-sm" onClick={() => setSendError("")}>
                Dismiss
              </button>
            }
          />
        )}
      </section>

      {/* Incoming Notifications Feed */}
      <section style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <h2 className="section-heading">From your devices</h2>
            <span className="pill accent" style={{ fontVariantNumeric: "tabular-nums" }}>
              {visibleNotifications.length}
            </span>
          </div>

          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            <div className="topbar-search" style={{ width: 210, height: 32 }}>
              <Search size={13} />
              <input
                aria-label="Filter notifications"
                placeholder="Filter app or text…"
                value={query}
                onChange={e => setQuery(e.target.value)}
              />
              {query && (
                <button
                  type="button"
                  className="btn-icon"
                  style={{ width: 20, height: 20 }}
                  aria-label="Clear filter"
                  onClick={() => setQuery("")}
                >
                  <X size={12} />
                </button>
              )}
            </div>

            {uniqueSources.length > 1 && (
              <select
                className="select"
                aria-label="Filter by device"
                style={{ height: 32 }}
                value={deviceFilter}
                onChange={e => setDeviceFilter(e.target.value)}
              >
                <option value="all">All devices</option>
                {uniqueSources.map(([id, name]) => (
                  <option key={id} value={id}>{name}</option>
                ))}
              </select>
            )}

            {dismissedCount > 0 && (
              <button
                type="button"
                className="btn btn-sm btn-ghost"
                onClick={() => setDismissedIds({})}
              >
                Restore ({dismissedCount})
              </button>
            )}

            {visibleNotifications.length > 0 && (
              <button
                type="button"
                className="btn btn-sm"
                onClick={handleClearVisible}
              >
                <Trash2 size={13} />
                Clear all
              </button>
            )}
          </div>
        </div>

        {actionToast && (
          <div className="alert info" role="status" style={{ fontSize: 12.5 }}>
            {actionToast}
          </div>
        )}

        {visibleNotifications.length === 0 ? (
          <EmptyState
            icon={<Bell size={32} strokeWidth={1.5} />}
            title={notifications.length === 0 ? "No forwarded notifications yet" : "No matching notifications"}
            description={
              notifications.length === 0
                ? "On Android, open Unify → Settings → Notifications → Enable Notification Access, turn on Forward to PC, and pick which apps to mirror."
                : "Try clearing your filter or restoring dismissed notifications."
            }
          />
        ) : (
          <div className="list-stack">
            {visibleNotifications.map(n => (
              <article
                key={n.notification_id}
                className="card card-compact"
                style={{
                  display: "flex",
                  alignItems: "flex-start",
                  gap: 12,
                  padding: "13px 15px",
                  transition: "border-color 140ms ease, background 140ms ease",
                }}
              >
                <div
                  className="row-icon"
                  style={{
                    width: 36,
                    height: 36,
                    borderRadius: 10,
                    background: "var(--accent-soft)",
                    border: "1px solid var(--accent-border)",
                    color: "var(--accent)",
                  }}
                >
                  <Bell size={16} />
                </div>

                <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", gap: 4 }}>
                  <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                    <span className="row-title" style={{ fontSize: 13.5 }}>
                      {n.title || n.app_label}
                    </span>
                    <span className="pill" style={{ fontSize: 10.5, padding: "1px 7px" }}>
                      {n.app_label}
                    </span>
                    <span style={{ fontSize: 11.5, color: "var(--text-muted)", marginLeft: "auto", fontVariantNumeric: "tabular-nums" }}>
                      {n.from_name} · {formatRelativeTime(n.posted_at_ms)}
                    </span>
                  </div>
                  {n.preview && (
                    <div
                      style={{
                        fontSize: 12.5,
                        color: "var(--text-secondary)",
                        lineHeight: 1.45,
                        wordBreak: "break-word",
                      }}
                    >
                      {n.preview}
                    </div>
                  )}

                  <div style={{ display: "flex", gap: 6, flexWrap: "wrap", alignItems: "center", marginTop: 6 }}>
                    <button
                      type="button"
                      className="btn btn-sm btn-ghost"
                      onClick={() => {
                        setReplyOpenId(prev => prev === n.notification_id ? null : n.notification_id);
                        setReplyDraft("");
                      }}
                    >
                      <Send size={12} /> Reply
                    </button>
                    <button
                      type="button"
                      className="btn btn-sm btn-ghost"
                      onClick={() => void markReadOnPhone(n.from_peer, n.notification_id)}
                    >
                      <CheckCircle2 size={12} /> Mark read
                    </button>
                    {replyOpenId === n.notification_id && QUICK_REPLIES.map(q => (
                      <button
                        key={q}
                        type="button"
                        className="pill"
                        style={{ cursor: "pointer", fontSize: 11 }}
                        disabled={replyBusy}
                        onClick={() => void sendReplyToNotif(n.from_peer, n.notification_id, q)}
                      >
                        {q}
                      </button>
                    ))}
                  </div>

                  {replyOpenId === n.notification_id && (
                    <div style={{ display: "flex", gap: 8, marginTop: 6 }}>
                      <input
                        className="input"
                        style={{ flex: 1, height: 32, fontSize: 12.5 }}
                        placeholder="Type a reply…"
                        value={replyDraft}
                        disabled={replyBusy}
                        onChange={e => setReplyDraft(e.target.value)}
                        onKeyDown={e => {
                          if (e.key === "Enter" && replyDraft.trim()) {
                            void sendReplyToNotif(n.from_peer, n.notification_id, replyDraft);
                          }
                        }}
                      />
                      <button
                        type="button"
                        className="btn btn-sm btn-primary"
                        disabled={replyBusy || !replyDraft.trim()}
                        onClick={() => void sendReplyToNotif(n.from_peer, n.notification_id, replyDraft)}
                      >
                        {replyBusy ? "Sending…" : "Send"}
                      </button>
                    </div>
                  )}
                </div>

                <button
                  type="button"
                  className="btn-icon"
                  aria-label={`Dismiss notification ${n.title || n.app_label}`}
                  onClick={() => void dismissOnPhone(n.from_peer, n.notification_id)}
                >
                  <X size={14} />
                </button>
              </article>
            ))}
          </div>
        )}
      </section>
    </div>
  );
}
