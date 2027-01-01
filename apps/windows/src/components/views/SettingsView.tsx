import { useState } from "react";
import {
  Activity,
  Cpu,
  Info,
  Loader2,
  Palette,
  RefreshCw,
  Shield,
  Sliders,
} from "lucide-react";
import type { AgentStatus, AuditEvent, RuntimeSnapshot } from "../../hooks/useUnifyAgent";
import type { SettingsTabId } from "../../routes/routes";
import { FriendlyErrorCard, SegmentedControl, ToggleSwitch } from "../ui/Primitives";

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
  activeTab?: SettingsTabId;
  onTabChange?: (tab: SettingsTabId) => void;
  runtime: RuntimeSnapshot | null;
  status: AgentStatus | null;
  securityStatus?: SecurityStatus | null;
  localIps: string[];
  auditEvents: AuditEvent[];
  systemComponents: SystemComponentsStatus | null;
  onRefreshComponents: () => Promise<void>;
  onInstallComponent: (id: string) => Promise<string>;
  onUninstallComponent: (id: string) => Promise<string>;
  onRegisterVirtualCamera?: () => Promise<string>;
  onSetAvailability: (mode: "available" | "paused" | "offline") => void;
  onSetClipboardPaused: (paused: boolean) => void;
}

const CATEGORIES: Array<{ id: SettingsTabId; label: string; icon: typeof Sliders; group: "general" | "system" }> = [
  { id: "appearance", label: "Appearance", icon: Palette, group: "general" },
  { id: "drivers", label: "Permissions & Drivers", icon: Cpu, group: "general" },
  { id: "privacy", label: "Privacy & Security", icon: Shield, group: "system" },
  { id: "diagnostics", label: "Diagnostics", icon: Activity, group: "system" },
  { id: "about", label: "About", icon: Info, group: "system" },
];

function getTauriInvoke(): (<T>(cmd: string, args?: Record<string, unknown>) => Promise<T>) | null {
  const win = window as unknown as {
    __TAURI_INTERNALS__?: { invoke?: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T> };
  };
  return typeof win.__TAURI_INTERNALS__?.invoke === "function"
    ? win.__TAURI_INTERNALS__.invoke.bind(win.__TAURI_INTERNALS__)
    : null;
}

export function SettingsView({
  theme,
  onThemeChange,
  activeTab,
  onTabChange,
  runtime,
  status,
  securityStatus,
  localIps,
  auditEvents,
  systemComponents,
  onRefreshComponents,
  onInstallComponent,
  onUninstallComponent,
  onRegisterVirtualCamera,
  onSetAvailability,
  onSetClipboardPaused,
}: SettingsViewProps) {
  const [localCat, setLocalCat] = useState<SettingsTabId>(activeTab ?? "appearance");
  const cat = activeTab ?? localCat;
  const setCat = (next: SettingsTabId) => {
    setLocalCat(next);
    onTabChange?.(next);
  };

  const [compBusy, setCompBusy] = useState<string | null>(null);
  const [compMsg, setCompMsg] = useState("");
  const [compErr, setCompErr] = useState("");
  const [diagMsg, setDiagMsg] = useState("");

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
      name: "VB-CABLE Virtual Mic",
      role: "System recording endpoint so Zoom, Discord, and Teams can use your phone mic",
      installed: systemComponents?.virtual_microphone === "detected" || systemComponents?.virtual_microphone === "ready",
      ready: systemComponents?.virtual_microphone === "detected" || systemComponents?.virtual_microphone === "ready",
      status: systemComponents?.virtual_microphone ?? "not_installed",
      version: null,
      signature: "WHQL-signed VB-Audio driver",
      compatibility: "Windows 10/11 x64",
      details: "After installing, select CABLE Input in Unify and CABLE Output in your meeting app.",
      installable: false,
      removable: false,
    },
    {
      id: "virtual_camera",
      name: "Unify Virtual Camera",
      role: "Media Foundation virtual webcam source for Zoom, Discord, and Teams",
      installed: systemComponents?.virtual_camera === "detected" || systemComponents?.virtual_camera === "ready",
      ready: systemComponents?.virtual_camera === "detected" || systemComponents?.virtual_camera === "ready",
      status: systemComponents?.virtual_camera ?? "not_installed",
      version: null,
      signature: "Media Foundation COM source",
      compatibility: "Windows 11+",
      details: "Exposes your streamed phone camera as Unify Camera in meeting apps.",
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

  const handleEnableVirtualCamera = async () => {
    setCompBusy("virtual_camera");
    setCompErr("");
    setCompMsg("");
    try {
      let resultMsg = "Unify Virtual Camera enabled.";
      if (onRegisterVirtualCamera) {
        resultMsg = await onRegisterVirtualCamera();
      } else {
        const invoke = getTauriInvoke();
        if (!invoke) throw new Error("Unify desktop runtime unavailable");
        const res = await invoke<string | null>("register_virtual_camera");
        if (typeof res === "string" && res.trim()) resultMsg = res;
      }
      await onRefreshComponents();
      setCompMsg(resultMsg);
    } catch (e) {
      setCompErr(e instanceof Error ? e.message : String(e));
    } finally {
      setCompBusy(null);
    }
  };

  const renderCategoryGroup = (label: string, group: "general" | "system") => (
    <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
      <div className="nav-section-label" style={{ paddingTop: group === "general" ? 2 : 10 }}>{label}</div>
      {CATEGORIES.filter(c => c.group === group).map(item => {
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
    </div>
  );

  return (
    <div className="settings-layout">
      <aside className="card card-compact" style={{ display: "flex", flexDirection: "column", gap: 2, alignSelf: "start" }}>
        {renderCategoryGroup("Preferences", "general")}
        {renderCategoryGroup("System", "system")}
      </aside>

      <div style={{ minWidth: 0, display: "flex", flexDirection: "column", gap: 16 }}>
        {cat === "appearance" && (
          <div className="card">
            <h2 className="section-heading" style={{ marginBottom: 10 }}>Appearance &amp; General</h2>
            <div className="settings-row">
              <div>
                <div className="settings-row-title">Theme</div>
                <div className="settings-row-desc">Switch between Obsidian Dark, crisp Light, or follow Windows.</div>
              </div>
              <SegmentedControl
                ariaLabel="Theme"
                value={theme}
                onChange={onThemeChange}
                options={[
                  { value: "dark", label: "Dark" },
                  { value: "light", label: "Light" },
                  { value: "system", label: "System" },
                ]}
              />
            </div>
            <div className="settings-row">
              <div>
                <div className="settings-row-title">Availability</div>
                <div className="settings-row-desc">Control whether your PC is discoverable and accepts connections.</div>
              </div>
              <SegmentedControl
                ariaLabel="Availability"
                value={runtime?.mode ?? "available"}
                onChange={onSetAvailability}
                options={[
                  { value: "available", label: "Available" },
                  { value: "paused", label: "Paused" },
                  { value: "offline", label: "Offline" },
                ]}
              />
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

        {cat === "privacy" && (
          <div className="card">
            <h2 className="section-heading" style={{ marginBottom: 10 }}>Privacy &amp; Security</h2>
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
                <div className="settings-row-title">Transport encryption</div>
                <div className="settings-row-desc">All device-to-device connections use mutual TLS with pinned certificates.</div>
              </div>
              <span className="pill ok">Encrypted</span>
            </div>
            <div className="settings-row">
              <div>
                <div className="settings-row-title">One-time password protection</div>
                <div className="settings-row-desc">Numeric verification codes are automatically skipped from clipboard send.</div>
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

        {cat === "drivers" && (
          <div className="card" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8, flexWrap: "wrap" }}>
              <div>
                <h2 className="section-heading">Permissions &amp; Drivers</h2>
                <p className="page-subtitle" style={{ fontSize: 13 }}>
                  One-click setup for optional virtual hardware devices used across Windows apps.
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
                <RefreshCw size={13} className={compBusy === "refresh" ? "spin" : undefined} />
                Refresh
              </button>
            </div>
            {compMsg && <div className="alert ok">{compMsg}</div>}
            {compErr && <FriendlyErrorCard error={compErr} />}

            {items.map(comp => {
              const isMic = comp.id === "virtual_microphone";
              const isCam = comp.id === "virtual_camera";
              const displayName = isMic ? "VB-CABLE Virtual Mic" : isCam ? "Unify Virtual Camera" : comp.name;
              return (
                <div
                  key={comp.id}
                  style={{
                    display: "flex",
                    flexDirection: "column",
                    gap: 8,
                    padding: "14px 16px",
                    borderRadius: "var(--radius-md)",
                    background: "var(--sidebar)",
                    border: "1px solid var(--border-subtle)",
                  }}
                >
                  <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10, flexWrap: "wrap" }}>
                    <div style={{ minWidth: 0, flex: 1 }}>
                      <div className="settings-row-title">
                        {displayName}{" "}
                        {comp.version ? <span style={{ color: "var(--text-muted)", fontWeight: 400 }}>v{comp.version}</span> : null}
                      </div>
                      <div className="settings-row-desc">{comp.role}</div>
                    </div>
                    <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                      <span className={`pill ${comp.ready ? "ok" : comp.installed ? "accent" : "warn"}`}>
                        {comp.ready ? "Ready" : comp.installed ? "Installed" : "Not installed"}
                      </span>
                      {isCam && (
                        <button
                          type="button"
                          className={`btn btn-sm ${comp.ready ? "" : "btn-primary"}`}
                          disabled={compBusy === "virtual_camera"}
                          onClick={() => void handleEnableVirtualCamera()}
                          title="Requests Windows administrator permission (UAC) to register Unify Virtual Camera."
                        >
                          {compBusy === "virtual_camera" ? (
                            <Loader2 size={13} style={{ animation: "spin 1s linear infinite" }} />
                          ) : (
                            <Shield size={13} />
                          )}
                          {comp.ready ? "Re-register Camera" : "Enable Unify Camera"}
                        </button>
                      )}
                      {comp.installable && !isCam && (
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
                  {isMic && !comp.ready && (
                    <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                      Official download:{" "}
                      <a href="https://vb-audio.com/Cable/" target="_blank" rel="noreferrer" style={{ color: "var(--accent)" }}>
                        vb-audio.com/Cable/
                      </a>{" "}
                      — after installing, route Unify to <strong>CABLE Input</strong> and select <strong>CABLE Output</strong> in Zoom, Discord, or Teams, then click <strong>Refresh</strong>.
                    </div>
                  )}
                  {isCam && (
                    <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                      Uses a Windows administrator prompt (UAC) — no manual PowerShell or command prompt needed. Once ready, choose <strong>Unify Camera</strong> in Zoom, Discord, or Teams.
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}

        {cat === "diagnostics" && (
          <div className="card" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8, flexWrap: "wrap" }}>
              <h2 className="section-heading">Diagnostics</h2>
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
              <div className="card card-compact" style={{ background: "var(--sidebar)" }}>
                <div className="row-subtitle">Runtime</div>
                <div className="row-title">{runtime?.running ? "Running" : "Starting"}</div>
              </div>
              <div className="card card-compact" style={{ background: "var(--sidebar)" }}>
                <div className="row-subtitle">Listener port</div>
                <div className="row-title" style={{ fontVariantNumeric: "tabular-nums" }}>{runtime?.local_port ?? "—"}</div>
              </div>
              <div className="card card-compact" style={{ background: "var(--sidebar)" }}>
                <div className="row-subtitle">Local Peer ID</div>
                <div className="row-title" style={{ fontFamily: "ui-monospace, Consolas, monospace" }}>
                  {runtime?.local_short_id ?? status?.peer_id_short ?? "—"}
                </div>
              </div>
              <div className="card card-compact" style={{ background: "var(--sidebar)" }}>
                <div className="row-subtitle">Video encoder</div>
                <div className="row-title">{systemComponents?.video_encoder ?? "Not found"}</div>
              </div>
            </div>

            {localIps.length > 0 && (
              <div className="card card-compact" style={{ background: "var(--sidebar)" }}>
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
          <div className="card">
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
