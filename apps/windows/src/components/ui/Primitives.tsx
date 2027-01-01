import { useEffect, type ReactNode } from "react";
import { AlertCircle } from "lucide-react";
import { toFriendlyError } from "../../lib/errorCopy";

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

export function StatusDot({
  tone = "offline",
  pulse = false,
  size = 7,
  label,
}: {
  tone?: "online" | "live" | "syncing" | "warn" | "offline" | "danger";
  pulse?: boolean;
  size?: number;
  label?: string;
}) {
  return (
    <span
      className={`led-dot ${tone}${pulse ? " pulse" : ""}`}
      style={size !== 7 ? { width: size, height: size } : undefined}
      role={label ? "status" : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
    />
  );
}

export interface SegmentedOption<T extends string> {
  value: T;
  label: string;
  badge?: number;
  icon?: ReactNode;
}

export function SegmentedControl<T extends string>({
  options,
  value,
  onChange,
  ariaLabel,
}: {
  options: Array<SegmentedOption<T>>;
  value: T;
  onChange: (next: T) => void;
  ariaLabel?: string;
}) {
  return (
    <div className="segmented" role="tablist" aria-label={ariaLabel}>
      {options.map(opt => {
        const active = opt.value === value;
        return (
          <button
            key={opt.value}
            type="button"
            role="tab"
            aria-selected={active}
            className={active ? "active" : ""}
            onClick={() => onChange(opt.value)}
            style={opt.icon || opt.badge ? { display: "inline-flex", alignItems: "center", gap: 6 } : undefined}
          >
            {opt.icon}
            <span>{opt.label}</span>
            {opt.badge != null && opt.badge > 0 ? (
              <span
                style={{
                  fontSize: 10.5,
                  fontWeight: 600,
                  padding: "0 5px",
                  borderRadius: 999,
                  background: active ? "var(--accent)" : "var(--surface-elevated)",
                  color: active ? "var(--accent-fg)" : "var(--text-secondary)",
                  fontVariantNumeric: "tabular-nums",
                }}
              >
                {opt.badge}
              </span>
            ) : null}
          </button>
        );
      })}
    </div>
  );
}

export function ModalBackdrop({
  open,
  onClose,
  ariaLabel,
  className = "modal-backdrop",
  children,
}: {
  open: boolean;
  onClose?: () => void;
  ariaLabel: string;
  className?: string;
  children: ReactNode;
}) {
  useEffect(() => {
    if (!open || !onClose) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open) return null;
  return (
    <div
      className={className}
      role="dialog"
      aria-modal="true"
      aria-label={ariaLabel}
      onClick={onClose}
    >
      {children}
    </div>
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
 * Plain-English error card that keeps raw `ERROR_CODE_*`, ffmpeg, and pipe messages
 * strictly inside a collapsible "Technical details" section.
 */
export function FriendlyErrorCard({
  error,
  peerName,
  featureHint,
  onOpenPermissions,
  onRetry,
  retryLabel,
  extraActions,
}: {
  error: unknown;
  peerName?: string;
  featureHint?: string;
  onOpenPermissions?: () => void;
  onRetry?: () => void;
  retryLabel?: string;
  extraActions?: ReactNode;
}) {
  const info = toFriendlyError(error);
  const title = info.isPermission && featureHint
    ? `Permission needed — ${featureHint}`
    : info.title;
  const description = info.isPermission
    ? `Open Devices → ${peerName || "the other device"} → Permissions to allow this capability, then retry.`
    : info.description;

  return (
    <div className="friendly-error" role="alert">
      <div className="friendly-error-head">
        <AlertCircle size={17} />
        <div style={{ minWidth: 0, flex: 1 }}>
          <div className="friendly-error-title">{title}</div>
          <div className="friendly-error-desc">{description}</div>
          {!info.isPermission && info.hint && (
            <div className="friendly-error-hint">{info.hint}</div>
          )}
        </div>
      </div>

      {(onOpenPermissions || onRetry || extraActions) && (
        <div className="friendly-error-actions">
          {info.isPermission && onOpenPermissions && (
            <button type="button" className="btn btn-sm btn-primary" onClick={onOpenPermissions}>
              Open device permissions
            </button>
          )}
          {onRetry && (
            <button type="button" className={`btn btn-sm ${info.isPermission ? "" : "btn-primary"}`} onClick={onRetry}>
              {retryLabel ?? info.primaryLabel ?? "Retry"}
            </button>
          )}
          {extraActions}
        </div>
      )}

      {info.technicalDetail && (
        <details className="friendly-error-details">
          <summary>Technical details</summary>
          <pre>{info.technicalDetail}</pre>
        </details>
      )}
    </div>
  );
}

/**
 * Actionable recovery banner replacing raw permission errors with plain-English copy
 * and a collapsible Technical details section.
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
  return (
    <FriendlyErrorCard
      error={message}
      peerName={peerName}
      featureHint={featureHint}
      onOpenPermissions={onOpenPermissions}
      onRetry={onRetry}
    />
  );
}
