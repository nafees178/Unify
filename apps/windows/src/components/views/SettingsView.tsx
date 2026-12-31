import { useState } from "react";
import { Activity, Cpu, Info, Palette, Shield, Sliders } from "lucide-react";
import type { AgentStatus, AuditEvent, RuntimeSnapshot } from "../../hooks/useUnifyAgent";
import { ToggleSwitch } from "../ui/Primitives";

export type ThemeChoice = "dark" | "light" | "system";

interface SystemComponentsStatus {
  virtual_display_driver: string;
  virtual_display_pipe: string;
  virtual_microphone: string;
  virtual_camera: string;
  virtual_gamepad: string;
}

interface SettingsViewProps {
  theme: ThemeChoice;
  onThemeChange: (next: ThemeChoice) => void;
  runtime: RuntimeSnapshot | null;
  status: AgentStatus | null;
  localIps: string[];
  auditEvents: AuditEvent[];
  systemComponents: SystemComponentsStatus | null;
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
  localIps,
  auditEvents,
  systemComponents,
  onSetAvailability,
  onSetClipboardPaused,
}: SettingsViewProps) {
  const [cat, setCat] = useState<Category>("general");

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
            <h2 className="section-heading" style={{ marginBottom: 10 }}>Privacy & security</h2>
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
          </div>
        )}

        {cat === "components" && (
          <div>
            <h2 className="section-heading" style={{ marginBottom: 10 }}>System Components</h2>
            <p className="page-subtitle" style={{ fontSize: 13, marginBottom: 10 }}>
              Optional Windows drivers extend Unify with native virtual hardware devices.
            </p>
            {[
              {
                name: "Virtual Display Driver (IddCx)",
                status: systemComponents?.virtual_display_driver === "detected" ? "Detected" : "Not installed",
                ok: systemComponents?.virtual_display_driver === "detected",
                desc: "Required for true extended desktop monitors (VirtualDrivers/Virtual-Display-Driver).",
              },
              { name: "Virtual Microphone (SysVAD)", status: "Not installed", ok: false, desc: "Exposes your phone microphone to other Windows apps." },
              { name: "Virtual Camera (Media Foundation)", status: "Not installed", ok: false, desc: "Exposes your phone camera as a Windows webcam." },
              { name: "Virtual Gamepad (VHF)", status: "Not installed", ok: false, desc: "Optional controller emulation for games." },
            ].map(comp => (
              <div key={comp.name} className="settings-row">
                <div>
                  <div className="settings-row-title">{comp.name}</div>
                  <div className="settings-row-desc">{comp.desc}</div>
                </div>
                <span className={`pill ${comp.ok ? "ok" : "warn"}`}>{comp.status}</span>
              </div>
            ))}
          </div>
        )}

        {cat === "diagnostics" && (
          <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
            <h2 className="section-heading">Advanced Diagnostics</h2>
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
                <div className="row-subtitle">Schema version</div>
                <div className="row-title">v{status?.schema_version ?? "—"}</div>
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
