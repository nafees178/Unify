import { Bell } from "lucide-react";
import type { RuntimeSnapshot } from "../../hooks/useUnifyAgent";
import { formatRelativeTime } from "../ui/DeviceIcon";
import { EmptyState } from "../ui/Primitives";

export function NotificationsView({ runtime }: { runtime: RuntimeSnapshot | null }) {
  const notifications = runtime?.forwarded_notifications ?? [];

  if (notifications.length === 0) {
    return (
      <EmptyState
        icon={<Bell size={32} strokeWidth={1.5} />}
        title="No forwarded notifications"
        description="On Android, open Unify → Settings → Notifications → Enable Notification Access, turn on Forward to PC, and choose apps (or Forward all apps). Live alerts will also appear as Windows toast notifications."
      />
    );
  }

  return (
    <div className="list-stack">
      {notifications.map(n => (
        <div key={n.notification_id} className="list-row">
          <div className="row-icon"><Bell size={17} /></div>
          <div className="row-body">
            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
              <span className="row-title">{n.title || n.app_label}</span>
              <span className="pill" style={{ fontSize: 10.5, padding: "1px 7px" }}>{n.app_label}</span>
            </div>
            {n.preview && <div className="row-subtitle" style={{ color: "var(--text-secondary)" }}>{n.preview}</div>}
            <div className="row-subtitle">{n.from_name} · {formatRelativeTime(n.posted_at_ms)}</div>
          </div>
        </div>
      ))}
    </div>
  );
}
