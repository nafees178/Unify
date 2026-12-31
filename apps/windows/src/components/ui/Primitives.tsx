import type { ReactNode } from "react";

export function ToggleSwitch({
  checked,
  onChange,
  label,
  disabled,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      className="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
    />
  );
}

export function EmptyState({
  icon,
  title,
  description,
  action,
}: {
  icon: ReactNode;
  title: string;
  description: string;
  action?: ReactNode;
}) {
  return (
    <div className="empty-state">
      {icon}
      <p className="empty-state-title">{title}</p>
      <p className="empty-state-desc">{description}</p>
      {action ? <div style={{ marginTop: 6 }}>{action}</div> : null}
    </div>
  );
}

export function ProgressBar({
  value,
  max = 100,
  tone = "connected",
}: {
  value: number;
  max?: number;
  tone?: "connected" | "accent";
}) {
  const pct = max > 0 ? Math.max(0, Math.min(100, (value / max) * 100)) : 0;
  return (
    <div className="progress-track" role="progressbar" aria-valuenow={Math.round(pct)} aria-valuemin={0} aria-valuemax={100}>
      <div className={`progress-fill ${tone === "accent" ? "accent" : ""}`} style={{ width: `${pct}%` }} />
    </div>
  );
}

/**
 * Actionable recovery banner replacing bare `ERROR_CODE_PERMISSION_REQUIRED` errors
 * with which device grants the permission, a direct link to Device Details → Permissions,
 * and an optional Retry button.
 */
export function PermissionErrorNotice({
  message,
  peerName,
  featureHint,
  onOpenPermissions,
  onRetry,
}: {
  message: string;
  peerName?: string;
  featureHint: string;
  onOpenPermissions?: () => void;
  onRetry?: () => void;
}) {
  const isPerm = /permission_required|permission required|not authorized|grant/i.test(message);
  if (!isPerm) {
    return (
      <div className="alert danger" role="alert" style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10, flexWrap: "wrap" }}>
        <span>{message}</span>
        {onRetry && <button type="button" className="btn btn-sm" onClick={onRetry}>Retry</button>}
      </div>
    );
  }
  return (
    <div className="alert danger" role="alert" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      <div>
        <strong>Permission required — {featureHint}.</strong>{" "}
        <span>
          Open <strong>Devices → {peerName || "target device"} → Device permissions</strong> on the receiving device to grant this Unify capability, then retry.
        </span>
      </div>
      <div style={{ fontSize: 12, opacity: 0.85 }}>{message}</div>
      <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
        {onOpenPermissions && (
          <button type="button" className="btn btn-sm btn-primary" onClick={onOpenPermissions}>
            Open device permissions
          </button>
        )}
        {onRetry && (
          <button type="button" className="btn btn-sm" onClick={onRetry}>
            Retry
          </button>
        )}
      </div>
    </div>
  );
}
