export type NavSection = "primary" | "continuity" | "footer";

export type PrimaryRouteId =
  | "overview"
  | "send"
  | "gallery"
  | "displays"
  | "mirror"
  | "camera"
  | "sync"
  | "clipboard"
  | "notifications"
  | "comms"
  | "media_control"
  | "automation"
  | "devices"
  | "settings";

export type LegacyRouteId =
  | "files"
  | "calls"
  | "inbox"
  | "media"
  | "control"
  | "extensions";

export type RouteId = PrimaryRouteId | LegacyRouteId;

export type SettingsTabId =
  | "appearance"
  | "drivers"
  | "privacy"
  | "diagnostics"
  | "about";

export interface RouteDefinition {
  id: PrimaryRouteId;
  label: string;
  description: string;
  section: NavSection;
}

export const WINDOWS_ROUTES: RouteDefinition[] = [
  { id: "overview", label: "Overview", description: "Everything, connected.", section: "primary" },
  { id: "send", label: "Send Files", description: "Drop files to send over your local network.", section: "primary" },
  { id: "gallery", label: "Gallery", description: "Browse authorized photos and videos.", section: "primary" },
  { id: "displays", label: "Displays", description: "Extend your desktop across paired devices.", section: "primary" },
  { id: "mirror", label: "Screen Mirror", description: "View and interact with your phone screen.", section: "primary" },
  { id: "camera", label: "Camera & Mic", description: "Use your phone camera and microphone wirelessly.", section: "primary" },
  { id: "sync", label: "Folder Sync", description: "Sync folders between this PC and paired devices.", section: "primary" },

  { id: "clipboard", label: "Clipboard", description: "Sync copied text securely across your devices.", section: "continuity" },
  { id: "notifications", label: "Notifications", description: "View forwarded alerts and send notifications to your phone.", section: "continuity" },
  { id: "comms", label: "Calls & Inbox", description: "Contacts, call handoffs, notes, and shared links.", section: "continuity" },
  { id: "media_control", label: "Media & Control", description: "Playback controls, wireless mic, and remote input.", section: "continuity" },
  { id: "automation", label: "Automation", description: "Custom rules, proximity lock, and extensions.", section: "continuity" },

  { id: "devices", label: "Devices", description: "Paired, trusted, and nearby devices.", section: "footer" },
  { id: "settings", label: "Settings", description: "Appearance, drivers, privacy, diagnostics, and app info.", section: "footer" },
];

export const LEGACY_ROUTE_MAP: Partial<Record<RouteId, { route: PrimaryRouteId; settingsTab?: SettingsTabId; focus?: string }>> = {
  files: { route: "send" },
  calls: { route: "comms", focus: "calls" },
  inbox: { route: "comms", focus: "inbox" },
  media: { route: "media_control", focus: "media" },
  control: { route: "media_control", focus: "control" },
  extensions: { route: "automation", focus: "extensions" },
};

export function resolveRoute(route: RouteId, focusHint?: string): { route: PrimaryRouteId; settingsTab?: SettingsTabId; focus?: string } {
  if (route === "displays" && focusHint === "mirror") return { route: "mirror" };
  if (route === "displays" && focusHint === "camera") return { route: "camera" };
  if (route === "media" && focusHint === "mic") return { route: "camera", focus: "mic" };
  const mapped = LEGACY_ROUTE_MAP[route];
  if (mapped) return mapped;
  return { route: route as PrimaryRouteId, focus: focusHint };
}
