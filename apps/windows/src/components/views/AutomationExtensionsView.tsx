import { useEffect, useState } from "react";
import {
  Blocks,
  Check,
  Edit3,
  Lock,
  Play,
  Plus,
  Radio,
  Trash2,
  Workflow,
  X,
} from "lucide-react";
import type { RuntimeTrustedPeer } from "../../hooks/useUnifyAgent";
import { EmptyState, FriendlyErrorCard, ToggleSwitch } from "../ui/Primitives";

type TauriInvokeFn = <T = unknown>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
function getTauriInvoke(): TauriInvokeFn | null {
  const win = window as unknown as { __TAURI_INTERNALS__?: { invoke?: TauriInvokeFn } };
  return typeof win.__TAURI_INTERNALS__?.invoke === "function"
    ? win.__TAURI_INTERNALS__.invoke.bind(win.__TAURI_INTERNALS__)
    : null;
}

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

interface RuleDraft {
  name: string;
  trigger: string;
  action: string;
  cooldown_seconds: number;
  enabled: boolean;
}

const TRIGGER_OPTIONS: Array<{ value: string; label: string }> = [
  { value: "peer_connected", label: "Device connected" },
  { value: "peer_disconnected", label: "Device disconnected" },
  { value: "peer_battery_below_15", label: "Device battery below 15%" },
  { value: "file_received", label: "File received" },
  { value: "notification_received", label: "Notification received" },
  { value: "clipboard_synced", label: "Clipboard synced" },
];

const ACTION_OPTIONS: Array<{ value: string; label: string }> = [
  { value: "notify_pc", label: "Show PC notification" },
  { value: "audit_and_notify", label: "Audit & notify" },
  { value: "log_reconnect", label: "Log reconnect" },
  { value: "trigger_gallery_backup", label: "Trigger gallery backup" },
  { value: "forward_notification_to_phone", label: "Send notification to phone" },
  { value: "lock_workstation", label: "Lock workstation" },
];

function formatLabel(value: string, options: Array<{ value: string; label: string }>): string {
  return options.find(o => o.value === value)?.label ?? value.replace(/_/g, " ");
}

function friendlyCommandError(err: unknown, fallbackCmd?: string): string {
  const msg = err instanceof Error ? err.message : String(err);
  if (fallbackCmd && new RegExp(`unknown command|not found|${fallbackCmd}`, "i").test(msg)) {
    return `Saving custom rules (${fallbackCmd}) isn't available in this backend build yet. Restart or rebuild the desktop app to enable it.`;
  }
  return msg;
}

const DEFAULT_DRAFT: RuleDraft = {
  name: "",
  trigger: "file_received",
  action: "notify_pc",
  cooldown_seconds: 30,
  enabled: true,
};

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

  const [creating, setCreating] = useState(false);
  const [newDraft, setNewDraft] = useState<RuleDraft>(DEFAULT_DRAFT);
  const [editingRuleId, setEditingRuleId] = useState<string | null>(null);
  const [editDraft, setEditDraft] = useState<RuleDraft>(DEFAULT_DRAFT);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [statusMsg, setStatusMsg] = useState("");
  const [errorMsg, setErrorMsg] = useState("");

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

  const watchedPeer = peers.find(p => p.peer_id === prox.peer_id);

  const handleUpdateProximity = async (
    enabled: boolean,
    peerId: string | null,
    debounceSec: number,
    cooldownSec: number,
  ) => {
    setErrorMsg("");
    setStatusMsg("");
    try {
      const updated = await configureProximity(enabled, peerId, debounceSec, cooldownSec);
      if (updated) {
        setProx(updated);
        setStatusMsg(enabled ? "Proximity lock updated (lock-only)." : "Proximity lock disabled.");
      }
    } catch (err) {
      setErrorMsg(friendlyCommandError(err, "configure_proximity_lock"));
    }
  };

  const handleCreateRule = async () => {
    const cleanName = newDraft.name.trim();
    if (!cleanName) {
      setErrorMsg("Give your rule a name before saving.");
      return;
    }
    const invoke = getTauriInvoke();
    if (!invoke) {
      setErrorMsg("Unify desktop runtime unavailable.");
      return;
    }
    setBusy(true);
    setErrorMsg("");
    setStatusMsg("");
    try {
      await invoke("add_automation_rule", {
        name: cleanName,
        trigger: newDraft.trigger,
        action: newDraft.action,
        cooldownSeconds: Math.max(0, Math.round(newDraft.cooldown_seconds)),
        enabled: newDraft.enabled,
      });
      await refresh();
      setCreating(false);
      setNewDraft(DEFAULT_DRAFT);
      setStatusMsg(`Created rule "${cleanName}".`);
    } catch (err) {
      setErrorMsg(friendlyCommandError(err, "add_automation_rule"));
    } finally {
      setBusy(false);
    }
  };

  const startEditing = (rule: AutomationRule) => {
    setConfirmDeleteId(null);
    setCreating(false);
    setErrorMsg("");
    setStatusMsg("");
    if (editingRuleId === rule.id) {
      setEditingRuleId(null);
      return;
    }
    setEditingRuleId(rule.id);
    setEditDraft({
      name: rule.name,
      trigger: rule.trigger,
      action: rule.action,
      cooldown_seconds: rule.cooldown_seconds,
      enabled: rule.enabled,
    });
  };

  const handleSaveEdit = async (ruleId: string) => {
    const cleanName = editDraft.name.trim();
    if (!cleanName) {
      setErrorMsg("Rule name cannot be empty.");
      return;
    }
    const invoke = getTauriInvoke();
    if (!invoke) {
      setErrorMsg("Unify desktop runtime unavailable.");
      return;
    }
    setBusy(true);
    setErrorMsg("");
    setStatusMsg("");
    try {
      await invoke("update_automation_rule", {
        ruleId,
        name: cleanName,
        trigger: editDraft.trigger,
        action: editDraft.action,
        cooldownSeconds: Math.max(0, Math.round(editDraft.cooldown_seconds)),
        enabled: editDraft.enabled,
      });
      await refresh();
      setEditingRuleId(null);
      setStatusMsg(`Saved changes to "${cleanName}".`);
    } catch (err) {
      setErrorMsg(friendlyCommandError(err, "update_automation_rule"));
    } finally {
      setBusy(false);
    }
  };

  const handleDeleteRule = async (rule: AutomationRule) => {
    const invoke = getTauriInvoke();
    if (!invoke) {
      setErrorMsg("Unify desktop runtime unavailable.");
      return;
    }
    setBusy(true);
    setErrorMsg("");
    setStatusMsg("");
    try {
      await invoke("delete_automation_rule", { ruleId: rule.id });
      if (editingRuleId === rule.id) setEditingRuleId(null);
      setConfirmDeleteId(null);
      await refresh();
      setStatusMsg(`Deleted rule "${rule.name}".`);
    } catch (err) {
      setErrorMsg(friendlyCommandError(err, "delete_automation_rule"));
    } finally {
      setBusy(false);
    }
  };

  const renderRuleForm = (
    draft: RuleDraft,
    setDraft: (next: RuleDraft) => void,
    onSave: () => void,
    onCancel: () => void,
    saveLabel: string,
  ) => (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        gap: 12,
        padding: 14,
        borderRadius: "var(--radius-sm)",
        background: "var(--sidebar)",
        border: "1px solid var(--border-subtle)",
      }}
    >
      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(210px, 1fr))", gap: 10 }}>
        <label style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12, color: "var(--text-secondary)" }}>
          Rule name
          <input
            className="input"
            placeholder="e.g. Alert when battery is low"
            value={draft.name}
            onChange={e => setDraft({ ...draft, name: e.target.value })}
          />
        </label>

        <label style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12, color: "var(--text-secondary)" }}>
          Trigger
          <select
            className="select"
            value={draft.trigger}
            onChange={e => setDraft({ ...draft, trigger: e.target.value })}
          >
            {TRIGGER_OPTIONS.map(opt => (
              <option key={opt.value} value={opt.value}>{opt.label}</option>
            ))}
            {!TRIGGER_OPTIONS.some(o => o.value === draft.trigger) && (
              <option value={draft.trigger}>{draft.trigger.replace(/_/g, " ")}</option>
            )}
          </select>
        </label>

        <label style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12, color: "var(--text-secondary)" }}>
          Action
          <select
            className="select"
            value={draft.action}
            onChange={e => setDraft({ ...draft, action: e.target.value })}
          >
            {ACTION_OPTIONS.map(opt => (
              <option key={opt.value} value={opt.value}>{opt.label}</option>
            ))}
            {!ACTION_OPTIONS.some(o => o.value === draft.action) && (
              <option value={draft.action}>{draft.action.replace(/_/g, " ")}</option>
            )}
          </select>
        </label>

        <label style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12, color: "var(--text-secondary)" }}>
          Cooldown (seconds)
          <input
            type="number"
            min={0}
            max={86400}
            className="input"
            value={draft.cooldown_seconds}
            onChange={e => setDraft({ ...draft, cooldown_seconds: Number(e.target.value) || 0 })}
          />
        </label>
      </div>

      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10, flexWrap: "wrap" }}>
        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <ToggleSwitch
            checked={draft.enabled}
            label="Rule enabled"
            onChange={enabled => setDraft({ ...draft, enabled })}
          />
          <span style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
            {draft.enabled ? "Enabled" : "Disabled"}
          </span>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <button type="button" className="btn btn-sm btn-ghost" disabled={busy} onClick={onCancel}>
            <X size={13} /> Cancel
          </button>
          <button
            type="button"
            className="btn btn-sm btn-primary"
            disabled={busy || !draft.name.trim()}
            onClick={onSave}
          >
            <Check size={13} /> {busy ? "Saving…" : saveLabel}
          </button>
        </div>
      </div>
    </div>
  );

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      {/* Honest Proximity / LAN Heartbeat Status Card */}
      <section className="card" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        <div style={{ display: "flex", alignItems: "flex-start", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
          <div style={{ display: "flex", alignItems: "flex-start", gap: 12 }}>
            <div
              className="row-icon"
              style={{
                background: prox.enabled ? "var(--accent-soft)" : "var(--surface-elevated)",
                color: prox.enabled ? "var(--accent)" : "var(--text-muted)",
              }}
            >
              <Lock size={17} />
            </div>
            <div>
              <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                <h2 className="section-heading">Proximity Lock</h2>
                <span className="pill info" style={{ fontSize: 11 }}>
                  <Radio size={11} /> LAN heartbeat
                </span>
                <span className={`pill ${prox.enabled ? "ok" : ""}`} style={{ fontSize: 11 }}>
                  {prox.enabled ? "Lock-only active" : "Disabled"}
                </span>
              </div>
              <p className="page-subtitle" style={{ fontSize: 12.5, marginTop: 3 }}>
                {prox.status}
              </p>
            </div>
          </div>
          <ToggleSwitch
            checked={prox.enabled}
            label="Enable proximity lock"
            onChange={async checked => {
              const target = prox.peer_id ?? peers[0]?.peer_id ?? null;
              await handleUpdateProximity(checked, target, prox.debounce_seconds, prox.cooldown_seconds);
            }}
          />
        </div>

        <div
          style={{
            display: "flex",
            gap: 10,
            flexWrap: "wrap",
            alignItems: "center",
            padding: 12,
            borderRadius: "var(--radius-sm)",
            background: "var(--sidebar)",
            border: "1px solid var(--border-subtle)",
          }}
        >
          <select
            className="select"
            aria-label="Watched device"
            style={{ minWidth: 210 }}
            value={prox.peer_id ?? ""}
            onChange={async e => {
              await handleUpdateProximity(prox.enabled, e.target.value || null, prox.debounce_seconds, prox.cooldown_seconds);
            }}
          >
            <option value="">Select watched phone or tablet…</option>
            {peers.map(p => (
              <option key={p.peer_id} value={p.peer_id}>
                {p.name} · {p.online ? "Online" : "Offline"}
              </option>
            ))}
          </select>

          <select
            className="select"
            aria-label="Lock delay debounce"
            value={prox.debounce_seconds}
            onChange={async e => {
              await handleUpdateProximity(prox.enabled, prox.peer_id, Number(e.target.value), prox.cooldown_seconds);
            }}
          >
            <option value={10}>Debounce: 10s</option>
            <option value={15}>Debounce: 15s</option>
            <option value={30}>Debounce: 30s</option>
            <option value={60}>Debounce: 60s</option>
            <option value={120}>Debounce: 120s</option>
          </select>

          <select
            className="select"
            aria-label="Lock cooldown"
            value={prox.cooldown_seconds}
            onChange={async e => {
              await handleUpdateProximity(prox.enabled, prox.peer_id, prox.debounce_seconds, Number(e.target.value));
            }}
          >
            <option value={30}>Cooldown: 30s</option>
            <option value={60}>Cooldown: 1m</option>
            <option value={120}>Cooldown: 2m</option>
            <option value={300}>Cooldown: 5m</option>
            <option value={600}>Cooldown: 10m</option>
          </select>
        </div>

        <div style={{ fontSize: 12, color: "var(--text-muted)", lineHeight: 1.5 }}>
          <strong>How detection works:</strong> Unify uses encrypted <strong>LAN heartbeat / disconnect detection</strong> over your local Wi-Fi — it does <em>not</em> use Bluetooth LE signal strength (RSSI).
          {watchedPeer ? ` Currently watching ${watchedPeer.name} (${watchedPeer.online ? "connected" : "offline"}).` : ""}
          {" "}For safety, this rule is strictly <strong>lock-only</strong> and never auto-unlocks Windows.
        </div>
      </section>

      {statusMsg && !errorMsg && <div className="alert ok" role="status">{statusMsg}</div>}
      {errorMsg && (
        <FriendlyErrorCard
          error={errorMsg}
          featureHint="Automation"
          extraActions={<button type="button" className="btn btn-sm" onClick={() => setErrorMsg("")}>Dismiss</button>}
        />
      )}

      {/* Automation Rules Section */}
      <section style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <h2 className="section-heading">Automation Rules</h2>
            <span className="pill" style={{ fontVariantNumeric: "tabular-nums" }}>{rules.length}</span>
          </div>
          <button
            type="button"
            className="btn btn-primary btn-sm"
            onClick={() => {
              setEditingRuleId(null);
              setConfirmDeleteId(null);
              setErrorMsg("");
              setStatusMsg("");
              setCreating(prev => !prev);
            }}
          >
            <Plus size={14} /> New rule
          </button>
        </div>

        {creating && (
          <div className="card card-compact" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
            <div className="row-title">Create automation rule</div>
            {renderRuleForm(
              newDraft,
              setNewDraft,
              () => void handleCreateRule(),
              () => { setCreating(false); setNewDraft(DEFAULT_DRAFT); },
              "Create rule",
            )}
          </div>
        )}

        {rules.length === 0 ? (
          <EmptyState
            icon={<Workflow size={30} strokeWidth={1.5} />}
            title="No automation rules yet"
            description="Create a rule to trigger notifications, backups, or actions when your paired devices connect or send files."
          />
        ) : (
          <div className="list-stack">
            {rules.map(rule => {
              const isEditing = editingRuleId === rule.id;
              const isConfirmingDelete = confirmDeleteId === rule.id;
              return (
                <div
                  key={rule.id}
                  className="card card-compact"
                  style={{
                    display: "flex",
                    flexDirection: "column",
                    gap: 12,
                    borderColor: isEditing ? "var(--accent-border)" : undefined,
                  }}
                >
                  <div style={{ display: "flex", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
                    <button
                      type="button"
                      onClick={() => startEditing(rule)}
                      style={{
                        display: "flex",
                        alignItems: "center",
                        gap: 12,
                        flex: 1,
                        minWidth: 220,
                        background: "transparent",
                        border: "none",
                        padding: 0,
                        textAlign: "left",
                        cursor: "pointer",
                        color: "inherit",
                      }}
                    >
                      <div className="row-icon">
                        <Workflow size={17} />
                      </div>
                      <div className="row-body">
                        <div className="row-title">{rule.name}</div>
                        <div className="row-subtitle" style={{ fontVariantNumeric: "tabular-nums" }}>
                          {formatLabel(rule.trigger, TRIGGER_OPTIONS)} → {formatLabel(rule.action, ACTION_OPTIONS)}
                          {" · "}Cooldown {rule.cooldown_seconds}s
                          {" · "}Runs: {rule.run_count}
                        </div>
                      </div>
                    </button>

                    <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                      <button
                        type="button"
                        className="btn btn-sm btn-ghost"
                        onClick={() => startEditing(rule)}
                      >
                        <Edit3 size={13} /> {isEditing ? "Close" : "Edit"}
                      </button>

                      <button
                        type="button"
                        className="btn btn-sm"
                        disabled={busy}
                        onClick={async () => {
                          setErrorMsg("");
                          try {
                            const entry = await dryRunRule(rule.id);
                            await refresh();
                            setStatusMsg(entry?.outcome ?? `Dry run completed for "${rule.name}".`);
                          } catch (err) {
                            setErrorMsg(friendlyCommandError(err, "dry_run_automation_rule"));
                          }
                        }}
                      >
                        <Play size={12} /> Dry run
                      </button>

                      {isConfirmingDelete ? (
                        <>
                          <button
                            type="button"
                            className="btn btn-sm btn-danger"
                            disabled={busy}
                            onClick={() => void handleDeleteRule(rule)}
                          >
                            Confirm
                          </button>
                          <button
                            type="button"
                            className="btn btn-sm btn-ghost"
                            disabled={busy}
                            onClick={() => setConfirmDeleteId(null)}
                          >
                            Cancel
                          </button>
                        </>
                      ) : (
                        <button
                          type="button"
                          className="btn-icon"
                          aria-label={`Delete rule ${rule.name}`}
                          onClick={() => setConfirmDeleteId(rule.id)}
                        >
                          <Trash2 size={14} />
                        </button>
                      )}

                      <ToggleSwitch
                        checked={rule.enabled}
                        label={`Toggle ${rule.name}`}
                        onChange={async checked => {
                          setErrorMsg("");
                          try {
                            await toggleRule(rule.id, checked);
                            await refresh();
                          } catch (err) {
                            setErrorMsg(friendlyCommandError(err, "toggle_automation_rule"));
                          }
                        }}
                      />
                    </div>
                  </div>

                  {isEditing &&
                    renderRuleForm(
                      editDraft,
                      setEditDraft,
                      () => void handleSaveEdit(rule.id),
                      () => setEditingRuleId(null),
                      "Save changes",
                    )}
                </div>
              );
            })}
          </div>
        )}
      </section>

      {history.length > 0 && (
        <div className="card card-compact">
          <div className="nav-section-label" style={{ paddingLeft: 0 }}>Recent automation runs</div>
          <div className="list-stack">
            {history.slice(0, 10).map((h, i) => (
              <div key={`${h.timestamp_ms}-${i}`} className="list-row" style={{ padding: "8px 10px", fontSize: 12.5 }}>
                <strong>{h.rule_name}</strong>
                <span style={{ flex: 1, color: "var(--text-secondary)" }}>{h.outcome}</span>
                <span style={{ color: "var(--text-muted)", fontVariantNumeric: "tabular-nums" }}>
                  {new Date(h.timestamp_ms).toLocaleTimeString()}
                </span>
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
