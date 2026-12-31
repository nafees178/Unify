import { useState } from "react";
import { Activity, Cpu, Info, Palette, RefreshCw, Shield, Sliders } from "lucide-react";
import type { AgentStatus, AuditEvent, RuntimeSnapshot } from "../../hooks/useUnifyAgent";
import { ToggleSwitch } from "../ui/Primitives";

export type ThemeChoice = "dark" | "light" | "system";

export interface ComponentInfo {
  id: string;
  name: string;
  role: string;
  installed: boolean;
  ready: boolean;
  status: string;
  version: string | null;
  signature: string;
  compatibility: string;
  details: string;
  installable: boolean;
  removable: boolean;
}

export interface SystemComponentsStatus {
  components?: ComponentInfo[];
  virtual_display_driver: string;
  virtual_display_pipe: string;
  virtual_microphone: string;
  virtual_camera: string;
  virtual_gamepad: string;
  video_encoder?: string | null;
}

export interface SecurityStatus {
  dpapi_available: boolean;
  plugins_dir: string;
  tls_resumption_disabled: boolean;
}

interface SettingsViewProps {
  theme: ThemeChoice;
  onThemeChange: (next: ThemeChoice) => void;
  runtime: RuntimeSnapshot | null;
  status: AgentStatus | null;
  securityStatus?: SecurityStatus | null;
  localIps: string[];
  auditEvents: AuditEvent[];
  systemComponents: SystemComponentsStatus | null;
  onRefreshComponents: () => Promise<void>;
  onInstallComponent: (id: string) => Promise<string>;
  onUninstallComponent: (id: string) => Promise<string>;
  onSetAvailability: (mode: "available" | "paused" | "offline") => void;
  onSetClipboardPaused: (paused: boolean) => void;
}

type Category = "general" | "connectivity" | "privacy" | "components" | "diagnostics" | "about";

const CATEGORIES: Array<{ id: Category; label: string; icon: typeof Sliders }> = [
  { id: "general", label: "General", icon: Palette },
  { id: "connectivity", label: "Connectivity", icon: Activity },
  { id: "privacy", label: "Privacy", icon: Shield },
  { id: "components", label: "System Components", icon: Cpu },
  { id: "diagnostics", label: "Advanced Diagnostics", icon: Sliders },
  { id: "about", label: "About", icon: Info },
];

export function SettingsView({
  theme,
  onThemeChange,
  runtime,
  status,
  securityStatus,
  localIps,
  auditEvents,
  systemComponents,
  onRefreshComponents,
  onInstallComponent,
  onUninstallComponent,
  onSetAvailability,
  onSetClipboardPaused,
}: SettingsViewProps) {
  const [cat, setCat] = useState<Category>("general");
  const [compBusy, setCompBusy] = useState<string | null>(null);
  const [compMsg, setCompMsg] = useState("");
  const [compErr, setCompErr] = useState("");
  const [diagMsg, setDiagMsg] = useState("");

  function buildRedactedReport(): string {
    return JSON.stringify(
      {
        exported_at: new Date().toISOString(),
        runtime: {
          running: runtime?.running ?? false,
          mode: runtime?.mode ?? "unknown",
          local_port: runtime?.local_port ?? null,
          local_short_id: runtime?.local_short_id ?? status?.peer_id_short ?? null,
          clipboard_paused: runtime?.clipboard_paused ?? false,
          last_error: runtime?.last_error ?? null,
        },
        security: {
          dpapi_available: securityStatus?.dpapi_available ?? null,
          tls_resumption_disabled: securityStatus?.tls_resumption_disabled ?? true,
        },
        interfaces_count: localIps.length,
        components: items.map(c => ({
          id: c.id,
          installed: c.installed,
          ready: c.ready,
          version: c.version,
          signature: c.signature,
          status: c.status,
        })),
        video_encoder: systemComponents?.video_encoder ?? null,
        trusted_peers: (runtime?.trusted_peers ?? []).map(p => ({
          device_type: p.device_type,
          online: p.online,
          rtt_ms: p.rtt_ms ?? null,
          allowed_native_actions: p.allowed_native_actions,
        })),
        media_sessions: (runtime?.media_sessions ?? []).map(s => ({
          kind: s.kind,
          direction: s.direction,
          state: s.state,
          width: s.width,
          height: s.height,
          fps: s.fps,
          frames: s.frames,
          dropped_frames: s.dropped_frames,
          bytes_received: s.bytes_received,
          error: s.error ?? null,
        })),
        recent_audit: auditEvents.slice(0, 30).map(e => ({
          module_id: e.module_id,
          action_code: e.action_code,
          outcome: e.outcome,
          created_at_ms: e.created_at_ms,
        })),
      },
      null,
      2,
    );
  }

  const items: ComponentInfo[] = systemComponents?.components ?? [
    {
      id: "virtual_display",
      name: "Virtual Display Driver",
      role: "IddCx 1.11 virtual monitor for true extended desktop (MttVDD)",
      installed: systemComponents?.virtual_display_driver === "detected" || systemComponents?.virtual_display_driver === "ready",
      ready: systemComponents?.virtual_display_driver === "detected" || systemComponents?.virtual_display_driver === "ready",
      status: systemComponents?.virtual_display_driver ?? "not_installed",
      version: null,
      signature: "SignPath Foundation",
      compatibility: "Windows 10/11 x64",
      details: "",
      installable: true,
      removable: false,
    },
    {
      id: "virtual_microphone",
      name: "Virtual Microphone",
      role: "System recording endpoint for Android wireless mic",
      installed: false,
      ready: false,
      status: "not_installed",
      version: null,
      signature: "Optional signed driver",
      compatibility: "Windows 10/11 x64",
      details: "",
      installable: false,
      removable: false,
    },
    {
      id: "virtual_camera",
      name: "Virtual Camera",
      role: "Media Foundation virtual webcam source",
      installed: false,
      ready: false,
      status: "not_installed",
      version: null,
      signature: "Media Foundation COM source",
      compatibility: "Windows 11+",
      details: "",
      installable: false,
      removable: false,
    },
    {
      id: "virtual_gamepad",
      name: "Virtual Gamepad",
      role: "Virtual Xbox 360 / DS4 controller bus",
      installed: false,
      ready: false,
      status: "not_installed",
      version: null,
      signature: "Optional ViGEmBus 1.22.0",
      compatibility: "Windows 10/11 x64",
      details: "",
      installable: false,
      removable: false,
    },
  ];

  return (
    <div className="settings-layout">
      <aside className="card card-compact" style={{ display: "flex", flexDirection: "column", gap: 3, alignSelf: "start" }}>
        {CATEGORIES.map(item => {
          const Icon = item.icon;
          return (
            <button
              key={item.id}
              type="button"
              className={`nav-item ${cat === item.id ? "active" : ""}`}
              onClick={() => setCat(item.id)}
            >
              <Icon size={15} />
              <span>{item.label}</span>
            </button>
          );
        })}
      </aside>

      <div className="card">
        {cat === "general" && (
          <div>
            <h2 className="section-heading" style={{ marginBottom: 10 }}>General</h2>
            <div className="settings-row">
              <div>
                <div className="settings-row-title">Appearance</div>
                <div className="settings-row-desc">Choose Dark, Light, or match Windows theme.</div>
              </div>
              <div className="segmented" role="group" aria-label="Theme">
                {(["dark", "light", "system"] as const).map(choice => (
                  <button
                    key={choice}
                    type="button"
                    className={theme === choice ? "active" : ""}
                    onClick={() => onThemeChange(choice)}
                  >
                    {choice.charAt(0).toUpperCase() + choice.slice(1)}
                  </button>
                ))}
              </div>
            </div>
            <div className="settings-row">
              <div>
                <div className="settings-row-title">Device name</div>
                <div className="settings-row-desc">Shown to nearby phones and tablets during pairing.</div>
              </div>
              <span className="pill">{runtime?.device_name ?? "This PC"}</span>
            </div>
          </div>
        )}

        {cat === "connectivity" && (
          <div>
            <h2 className="section-heading" style={{ marginBottom: 10 }}>Connectivity</h2>
            <div className="settings-row">
              <div>
                <div className="settings-row-title">Availability</div>
                <div className="settings-row-desc">Control whether your PC is discoverable and accepts connections.</div>
              </div>
              <div className="segmented">
                {(["available", "paused", "offline"] as const).map(mode => (
                  <button
                    key={mode}
                    type="button"
                    className={runtime?.mode === mode ? "active" : ""}
                    onClick={() => onSetAvailability(mode)}
                  >
                    {mode.charAt(0).toUpperCase() + mode.slice(1)}
                  </button>
                ))}
              </div>
            </div>
            <div className="settings-row">
              <div>
                <div className="settings-row-title">Transport encryption</div>
                <div className="settings-row-desc">All device-to-device connections use mutual TLS with pinned certificates.</div>
              </div>
              <span className="pill ok">Encrypted</span>
            </div>
          </div>
        )}

        {cat === "privacy" && (
          <div>
            <h2 className="section-heading" style={{ marginBottom: 10 }}>Privacy &amp; security</h2>
            <div className="settings-row">
              <div>
                <div className="settings-row-title">Pause clipboard sync</div>
                <div className="settings-row-desc">Temporarily block incoming and outgoing clipboard transfers.</div>
              </div>
              <ToggleSwitch
                checked={runtime?.clipboard_paused ?? false}
                label="Pause clipboard sync"
                onChange={onSetClipboardPaused}
              />
            </div>
            <div className="settings-row">
              <div>
                <div className="settings-row-title">One-time password protection</div>
                <div className="settings-row-desc">Numeric verification codes are automatically suppressed from clipboard send.</div>
              </div>
              <span className="pill ok">Enabled</span>
            </div>
            <div className="settings-row">
              <div>
                <div className="settings-row-title">Windows DPAPI secret protection</div>
                <div className="settings-row-desc">OS-backed CryptProtectData encryption for local device credentials.</div>
              </div>
              <span className={`pill ${securityStatus?.dpapi_available ? "ok" : "warn"}`}>
                {securityStatus == null ? "Checking…" : securityStatus.dpapi_available ? "Available" : "Unavailable"}
              </span>
            </div>
            <div className="settings-row">
              <div>
                <div className="settings-row-title">TLS session resumption</div>
                <div className="settings-row-desc">Disabled to enforce fresh mutual-TLS certificate verification per session.</div>
              </div>
              <span className={`pill ${securityStatus?.tls_resumption_disabled !== false ? "ok" : "warn"}`}>
                {securityStatus?.tls_resumption_disabled !== false ? "Hardened" : "Default"}
              </span>
            </div>
          </div>
        )}

        {cat === "components" && (
          <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
              <div>
                <h2 className="section-heading">System Components</h2>
                <p className="page-subtitle" style={{ fontSize: 13 }}>
                  Optional Windows drivers extend Unify with native virtual hardware devices.
                </p>
              </div>
              <button
                type="button"
                className="btn btn-sm"
                disabled={compBusy === "refresh"}
                onClick={async () => {
                  setCompBusy("refresh");
                  setCompErr("");
                  await onRefreshComponents();
                  setCompBusy(null);
                }}
              >
                <RefreshCw size={13} /> Refresh
              </button>
            </div>
            {compMsg && <div className="alert ok">{compMsg}</div>}
            {compErr && <div className="alert danger">{compErr}</div>}

            {items.map(comp => (
              <div key={comp.id} className="card card-compact" style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10, flexWrap: "wrap" }}>
                  <div>
                    <div className="settings-row-title">
                      {comp.name} {comp.version ? <span style={{ color: "var(--text-muted)", fontWeight: 400 }}>v{comp.version}</span> : null}
                    </div>
                    <div className="settings-row-desc">{comp.role}</div>
                  </div>
                  <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                    <span className={`pill ${comp.ready ? "ok" : comp.installed ? "accent" : "warn"}`}>
                      {comp.ready ? "Ready" : comp.installed ? "Installed" : "Not installed"}
                    </span>
                    {comp.installable && (
                      <button
                        type="button"
                        className="btn btn-primary btn-sm"
                        disabled={compBusy === comp.id}
                        onClick={async () => {
                          setCompBusy(comp.id);
                          setCompErr("");
                          setCompMsg("");
                          try {
                            setCompMsg(await onInstallComponent(comp.id));
                            await onRefreshComponents();
                          } catch (e) {
                            setCompErr(e instanceof Error ? e.message : String(e));
                          } finally {
                            setCompBusy(null);
                          }
                        }}
                      >
                        Install
                      </button>
                    )}
                    {comp.removable && (
                      <button
                        type="button"
                        className="btn btn-danger btn-sm"
                        disabled={compBusy === comp.id}
                        onClick={async () => {
                          setCompBusy(comp.id);
                          setCompErr("");
                          setCompMsg("");
                          try {
                            setCompMsg(await onUninstallComponent(comp.id));
                            await onRefreshComponents();
                          } catch (e) {
                            setCompErr(e instanceof Error ? e.message : String(e));
                          } finally {
                            setCompBusy(null);
                          }
                        }}
                      >
                        Uninstall
                      </button>
                    )}
                  </div>
                </div>
                <div style={{ fontSize: 12, color: "var(--text-muted)", display: "flex", gap: 14, flexWrap: "wrap" }}>
                  <span>Signature: {comp.signature}</span>
                  <span>{comp.compatibility}</span>
                </div>
                {comp.details && <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>{comp.details}</div>}
              </div>
            ))}
          </div>
        )}

        {cat === "diagnostics" && (
          <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8, flexWrap: "wrap" }}>
              <h2 className="section-heading">Advanced Diagnostics</h2>
              <div style={{ display: "flex", gap: 8 }}>
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={() => {
                    const text = buildRedactedReport();
                    void navigator.clipboard.writeText(text).then(
                      () => setDiagMsg("Copied redacted diagnostics report to clipboard."),
                      () => setDiagMsg("Clipboard unavailable; use Save JSON instead."),
                    );
                  }}
                >
                  Copy redacted report
                </button>
                <button
                  type="button"
                  className="btn btn-sm btn-primary"
                  onClick={() => {
                    const blob = new Blob([buildRedactedReport()], { type: "application/json" });
                    const url = URL.createObjectURL(blob);
                    const a = document.createElement("a");
                    a.href = url;
                    a.download = `unify-diagnostics-${Date.now()}.json`;
                    a.click();
                    URL.revokeObjectURL(url);
                    setDiagMsg("Saved redacted diagnostics JSON.");
                  }}
                >
                  Save JSON
                </button>
              </div>
            </div>
            {diagMsg && <div className="alert ok" role="status">{diagMsg}</div>}
            <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(180px, 1fr))", gap: 10 }}>
              <div className="card card-compact">
                <div className="row-subtitle">Runtime</div>
                <div className="row-title">{runtime?.running ? "Running" : "Starting"}</div>
              </div>
              <div className="card card-compact">
                <div className="row-subtitle">Listener port</div>
                <div className="row-title">{runtime?.local_port ?? "—"}</div>
              </div>
              <div className="card card-compact">
                <div className="row-subtitle">Local Peer ID</div>
                <div className="row-title" style={{ fontFamily: "ui-monospace, Consolas, monospace" }}>
                  {runtime?.local_short_id ?? status?.peer_id_short ?? "—"}
                </div>
              </div>
              <div className="card card-compact">
                <div className="row-subtitle">Video encoder</div>
                <div className="row-title">{systemComponents?.video_encoder ?? "Not found"}</div>
              </div>
            </div>

            {localIps.length > 0 && (
              <div className="card card-compact">
                <div className="row-subtitle">Detected interfaces</div>
                <div className="row-title" style={{ fontFamily: "ui-monospace, Consolas, monospace", fontSize: 13 }}>
                  {localIps.join(", ")}
                </div>
              </div>
            )}

            <div>
              <div className="nav-section-label" style={{ paddingLeft: 0 }}>Recent audit events</div>
              <div className="list-stack" style={{ maxHeight: 240, overflowY: "auto" }}>
                {auditEvents.slice(0, 20).map((evt, i) => (
                  <div key={`${evt.created_at_ms}-${i}`} className="list-row" style={{ padding: "8px 12px", fontSize: 12 }}>
                    <span className="pill">{evt.module_id}</span>
                    <span style={{ flex: 1 }}>{evt.action_code}</span>
                    <span style={{ color: "var(--text-muted)" }}>{evt.outcome}</span>
                  </div>
                ))}
              </div>
            </div>
          </div>
        )}

        {cat === "about" && (
          <div>
            <h2 className="section-heading" style={{ marginBottom: 10 }}>About Unify</h2>
            <div className="settings-row">
              <div>
                <div className="settings-row-title">Unify Desktop</div>
                <div className="settings-row-desc">Local-first, open-source cross-device ecosystem.</div>
              </div>
              <span className="pill accent">v0.1.0</span>
            </div>
            <div className="settings-row">
              <div>
                <div className="settings-row-title">License</div>
                <div className="settings-row-desc">GNU Affero General Public License v3.0 or later.</div>
              </div>
              <span className="pill">AGPL-3.0</span>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
