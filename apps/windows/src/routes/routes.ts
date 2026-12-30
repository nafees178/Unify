export type CapabilityStatus =
  | "available"
  | "disabled"
  | "permission_required"
  | "conditional"
  | "experimental"
  | "unsupported";

export interface RouteDefinition {
  id: string;
  label: string;
  description: string;
  status: CapabilityStatus;
  stage: string;
}

/**
 * Windows routes matching Master Implementation Plan §7.1.
 */
export const WINDOWS_ROUTES: RouteDefinition[] = [
  { id: "dashboard", label: "Dashboard", description: "Trusted peer cards, status, battery, and quick actions.", status: "available", stage: "R1" },
  { id: "pair", label: "Welcome / Pair", description: "Local discovery, manual IP, QR invite, and SAS code approval.", status: "available", stage: "R1" },
  { id: "transfers", label: "Transfer Center", description: "Queue, resumable multi-GB transfers, history, and safe destinations.", status: "available", stage: "R2" },
  { id: "clipboard", label: "Clipboard", description: "Manual send/copy, private pause, and sensitive filtering.", status: "available", stage: "R2" },
  { id: "notifications", label: "Notifications", description: "Allowlisted Android notifications, grouping, and reply actions.", status: "permission_required", stage: "R2" },
  { id: "gallery", label: "Gallery & Files", description: "Authorized albums, lazy thumbnails, backups, and sync conflicts.", status: "conditional", stage: "R3" },
  { id: "comms", label: "Communications", description: "Contacts, native dialer offers, and notification replies.", status: "conditional", stage: "R5" },
  { id: "display", label: "Display & Media", description: "Extended display (IddCx), duplicate (WGC), and Android mirror.", status: "experimental", stage: "R4" },
  { id: "layout", label: "Layout Editor", description: "Physical device arrangement and virtual monitor placement.", status: "conditional", stage: "R4" },
  { id: "controller", label: "Controller & Stylus", description: "Authorized input lease, touchpad, and pressure calibration.", status: "conditional", stage: "R3" },
  { id: "media", label: "Media Controls", description: "GSMTC/MediaSession playback controls across peers.", status: "conditional", stage: "R3" },
  { id: "inbox", label: "Inbox & Handoff", description: "Durable offline notes, links, and safe document handoffs.", status: "available", stage: "R2" },
  { id: "automations", label: "Automations", description: "Validated declarative DAG workflows and dry-run templates.", status: "disabled", stage: "R6" },
  { id: "extensions", label: "Extensions", description: "Capability-scoped plugins and manifest provenance.", status: "disabled", stage: "R6" },
  { id: "settings", label: "Settings", description: "Device, network, permissions, retention, diagnostics, and licenses.", status: "available", stage: "R1" },
];
