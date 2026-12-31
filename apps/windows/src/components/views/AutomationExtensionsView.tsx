import { useEffect, useState } from "react";
import { Blocks, Lock, Workflow } from "lucide-react";
import type { RuntimeTrustedPeer } from "../../hooks/useUnifyAgent";
import { ToggleSwitch } from "../ui/Primitives";

interface ProximityLockConfig {
  enabled: boolean;
  peer_id: string | null;
  debounce_seconds: number;
  cooldown_seconds: number;
  last_locked_ms: number | null;
  warning_active: boolean;
  status: string;
}

interface AutomationRule {
  id: string;
  name: string;
  trigger: string;
  action: string;
  enabled: boolean;
  cooldown_seconds: number;
  last_run_ms: number | null;
  run_count: number;
}

interface AutomationLogEntry {
  rule_id: string;
  rule_name: string;
  outcome: string;
  timestamp_ms: number;
}

interface AutomationViewProps {
  peers: RuntimeTrustedPeer[];
  getAutomationState: () => Promise<{
    proximity: ProximityLockConfig;
    rules: AutomationRule[];
    history: AutomationLogEntry[];
  } | null>;
  toggleRule: (ruleId: string, enabled: boolean) => Promise<void>;
  dryRunRule: (ruleId: string) => Promise<AutomationLogEntry | null>;
  configureProximity: (enabled: boolean, peerId: string | null, debounceSec: number, cooldownSec: number) => Promise<ProximityLockConfig | null>;
}

export function AutomationView({ peers, getAutomationState, toggleRule, dryRunRule, configureProximity }: AutomationViewProps) {
  const [rules, setRules] = useState<AutomationRule[]>([]);
  const [history, setHistory] = useState<AutomationLogEntry[]>([]);
  const [prox, setProx] = useState<ProximityLockConfig>({
    enabled: false,
    peer_id: null,
    debounce_seconds: 15,
    cooldown_seconds: 120,
    last_locked_ms: null,
    warning_active: false,
    status: "Disabled (lock-only; never auto-unlocks)",
  });

  const refresh = async () => {
    const res = await getAutomationState();
    if (res) {
      setRules(res.rules);
      setHistory(res.history);
      setProx(res.proximity);
    }
  };

  useEffect(() => {
    let cancelled = false;
    let inFlight = false;
    const tick = async () => {
      if (cancelled || inFlight || document.hidden) return;
      inFlight = true;
      try { await refresh(); } finally { inFlight = false; }
    };
    void tick();
    const t = window.setInterval(() => void tick(), 5000);
    return () => { cancelled = true; window.clearInterval(t); };
  }, []);

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      {/* Proximity Lock (Lock-only, NEVER auto-unlocks) */}
      <div className="card" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <Lock size={17} style={{ color: prox.enabled ? "var(--accent)" : "var(--text-muted)" }} />
            <div>
              <div className="section-heading">Proximity Lock</div>
              <div className="page-subtitle" style={{ fontSize: 12.5 }}>{prox.status}</div>
            </div>
          </div>
          <ToggleSwitch
            checked={prox.enabled}
            label="Enable proximity lock"
            onChange={async checked => {
              const target = prox.peer_id ?? peers[0]?.peer_id ?? null;
              const updated = await configureProximity(checked, target, prox.debounce_seconds, prox.cooldown_seconds);
              if (updated) setProx(updated);
            }}
          />
        </div>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
          <select
            className="select"
            aria-label="Watched device"
            value={prox.peer_id ?? ""}
            onChange={async e => {
              const updated = await configureProximity(prox.enabled, e.target.value || null, prox.debounce_seconds, prox.cooldown_seconds);
              if (updated) setProx(updated);
            }}
          >
            <option value="">Select watched phone or tablet…</option>
            {peers.map(p => (
              <option key={p.peer_id} value={p.peer_id}>{p.name}</option>
            ))}
          </select>
          <select
            className="select"
            aria-label="Lock delay"
            value={prox.debounce_seconds}
            onChange={async e => {
              const updated = await configureProximity(prox.enabled, prox.peer_id, Number(e.target.value), prox.cooldown_seconds);
              if (updated) setProx(updated);
            }}
          >
            <option value={10}>Lock after 10s</option>
            <option value={15}>Lock after 15s</option>
            <option value={30}>Lock after 30s</option>
            <option value={60}>Lock after 60s</option>
          </select>
        </div>
      </div>

      {/* Live Automation Rules */}
      <div className="list-stack">
        {rules.map(rule => (
          <div key={rule.id} className="list-row">
            <div className="row-icon"><Workflow size={18} /></div>
            <div className="row-body">
              <div className="row-title">{rule.name}</div>
              <div className="row-subtitle">
                {rule.trigger.replace(/_/g, " ")} → {rule.action.replace(/_/g, " ")} · Runs: {rule.run_count}
              </div>
            </div>
            <button
              type="button"
              className="btn btn-sm"
              onClick={async () => {
                await dryRunRule(rule.id);
                await refresh();
              }}
            >
              Dry run
            </button>
            <ToggleSwitch
              checked={rule.enabled}
              label={`Toggle ${rule.name}`}
              onChange={async checked => {
                await toggleRule(rule.id, checked);
                await refresh();
              }}
            />
          </div>
        ))}
      </div>

      {history.length > 0 && (
        <div className="card card-compact">
          <div className="nav-section-label" style={{ paddingLeft: 0 }}>Recent automation runs</div>
          <div className="list-stack">
            {history.slice(0, 10).map((h, i) => (
              <div key={`${h.timestamp_ms}-${i}`} className="list-row" style={{ padding: "8px 10px", fontSize: 12.5 }}>
                <strong>{h.rule_name}</strong>
                <span style={{ flex: 1, color: "var(--text-secondary)" }}>{h.outcome}</span>
                <span style={{ color: "var(--text-muted)" }}>{new Date(h.timestamp_ms).toLocaleTimeString()}</span>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

export interface PluginEntry {
  id: string;
  name: string;
  version: string;
  description: string;
  author: string;
  permissions: string[];
  rejected_permissions: string[];
  enabled: boolean;
  manifest_path: string;
  valid: boolean;
  status: string;
}

export function ExtensionsView({
  listPlugins,
  setPluginEnabled,
}: {
  listPlugins: () => Promise<PluginEntry[]>;
  setPluginEnabled: (id: string, enabled: boolean) => Promise<void>;
}) {
  const [plugins, setPlugins] = useState<PluginEntry[]>([]);
  const [loading, setLoading] = useState(false);

  const refresh = async () => {
    setLoading(true);
    try {
      setPlugins(await listPlugins());
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void refresh();
  }, []);

  if (!loading && plugins.length === 0) {
    return (
      <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
        <div className="empty-state">
          <Blocks size={34} strokeWidth={1.5} />
          <p className="empty-state-title">No extensions installed</p>
          <p className="empty-state-desc">
            Place validated <code>plugin.json</code> manifests inside <code>%LOCALAPPDATA%\Unify\plugins\&lt;id&gt;\</code>. Only scoped permissions (<code>events.read</code>, <code>notifications.send</code>, <code>inbox.write</code>, <code>health.read</code>, <code>files.metadata</code>) are accepted.
          </p>
        </div>
      </div>
    );
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
      {plugins.map(p => (
        <div key={p.id} className="card card-compact" style={{ display: "flex", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
          <div className="row-icon"><Blocks size={18} /></div>
          <div className="row-body">
            <div className="row-title">{p.name} <span style={{ color: "var(--text-muted)", fontWeight: 400 }}>v{p.version}</span></div>
            <div className="row-subtitle">{p.description || p.status}</div>
            <div style={{ fontSize: 11.5, color: "var(--text-muted)", marginTop: 3 }}>
              Scopes: {p.permissions.length ? p.permissions.join(", ") : "none"}
              {p.rejected_permissions.length ? ` · Blocked: ${p.rejected_permissions.join(", ")}` : ""}
            </div>
          </div>
          <ToggleSwitch
            checked={p.enabled}
            label={`Toggle ${p.name}`}
            onChange={async checked => {
              if (!p.valid) return;
              await setPluginEnabled(p.id, checked);
              await refresh();
            }}
          />
        </div>
      ))}
    </div>
  );
}
