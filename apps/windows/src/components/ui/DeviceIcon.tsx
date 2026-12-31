import { Laptop, Monitor, Smartphone, Tablet } from "lucide-react";

export function DeviceIcon({ type, size = 20 }: { type: string; size?: number }) {
  const normalized = (type || "").toLowerCase();
  if (normalized.includes("tablet") || normalized.includes("pad")) {
    return <Tablet size={size} strokeWidth={1.75} />;
  }
  if (normalized.includes("phone") || normalized.includes("android") || normalized.includes("mobile")) {
    return <Smartphone size={size} strokeWidth={1.75} />;
  }
  if (normalized.includes("laptop")) {
    return <Laptop size={size} strokeWidth={1.75} />;
  }
  return <Monitor size={size} strokeWidth={1.75} />;
}

export function UnifyLogoMark({ size = 24 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 28 28" fill="none" aria-hidden="true">
      <circle cx="14" cy="14" r="9.5" stroke="currentColor" strokeWidth="2.2" strokeDasharray="44 16" />
      <circle cx="14" cy="14" r="3.4" fill="currentColor" />
      <circle cx="21.2" cy="7.4" r="2.2" fill="currentColor" />
      <circle cx="7.2" cy="20.6" r="1.8" fill="currentColor" />
    </svg>
  );
}

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined || !Number.isFinite(bytes)) return "—";
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(kb < 10 ? 1 : 0)} KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb.toFixed(mb < 10 ? 1 : 0)} MB`;
  return `${(mb / 1024).toFixed(1)} GB`;
}

export function formatRelativeTime(timestampMs: number | null | undefined): string {
  if (!timestampMs) return "Unknown";
  const diffSec = Math.max(0, Math.floor((Date.now() - timestampMs) / 1000));
  if (diffSec < 10) return "Just now";
  if (diffSec < 60) return `${diffSec}s ago`;
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) return `${diffMin}m ago`;
  const diffHr = Math.floor(diffMin / 60);
  if (diffHr < 24) return `${diffHr}h ago`;
  return `${Math.floor(diffHr / 24)}d ago`;
}
