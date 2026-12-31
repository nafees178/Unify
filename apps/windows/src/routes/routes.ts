export type NavSection = "workspace" | "continuity" | "footer";

export type RouteId =
  | "overview"
  | "devices"
  | "files"
  | "gallery"
  | "clipboard"
  | "notifications"
  | "calls"
  | "inbox"
  | "displays"
  | "media"
  | "control"
  | "automation"
  | "extensions"
  | "settings";

export interface RouteDefinition {
  id: RouteId;
  label: string;
  description: string;
  section: NavSection;
}

export const WINDOWS_ROUTES: RouteDefinition[] = [
  { id: "overview", label: "Overview", description: "Everything, connected.", section: "workspace" },
  { id: "devices", label: "Devices", description: "Connected, trusted, and nearby devices.", section: "workspace" },
  { id: "files", label: "Files", description: "Send files, browse transfers, and sync folders.", section: "workspace" },
  { id: "gallery", label: "Gallery", description: "Authorized photos, albums, and backups.", section: "workspace" },
  { id: "clipboard", label: "Clipboard", description: "Synchronized text and copy history.", section: "workspace" },
  { id: "notifications", label: "Notifications", description: "Live alerts from your paired devices.", section: "workspace" },
  { id: "calls", label: "Calls", description: "Contacts, call offers, and messages.", section: "workspace" },
  { id: "inbox", label: "Inbox", description: "Personal notes and link handoffs across devices.", section: "workspace" },

  { id: "displays", label: "Displays", description: "Extended monitors, screen mirroring, and camera.", section: "continuity" },
  { id: "media", label: "Media", description: "Playback controls and audio streaming.", section: "continuity" },
  { id: "control", label: "Control", description: "Remote touchpad, keyboard, and stylus.", section: "continuity" },
  { id: "automation", label: "Automation", description: "Event-driven workflows across your devices.", section: "continuity" },
  { id: "extensions", label: "Extensions", description: "Capability-scoped plugins and integrations.", section: "continuity" },

  { id: "settings", label: "Settings", description: "Preferences, permissions, components, and diagnostics.", section: "footer" },
];
