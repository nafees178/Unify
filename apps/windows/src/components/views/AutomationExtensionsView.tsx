import { useState } from "react";
import { Blocks, Play, Workflow } from "lucide-react";

const TEMPLATES = [
  {
    id: "photo-backup",
    title: "Back up new photos on reconnect",
    trigger: "When phone connects on Wi-Fi",
    action: "Sync authorized gallery albums to PC",
  },
  {
    id: "low-battery",
    title: "Low battery alert",
    trigger: "When phone battery drops below 15%",
    action: "Show a notification on this PC",
  },
  {
    id: "folder-sync",
    title: "Sync Documents folder",
    trigger: "When tablet becomes reachable",
    action: "Run non-destructive folder sync",
  },
  {
    id: "deliver-note",
    title: "Deliver queued inbox notes",
    trigger: "When recipient comes online",
    action: "Flush pending personal inbox messages",
  },
];

export function AutomationView() {
  const [result, setResult] = useState<string | null>(null);

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <div className="alert warn">
        Automation engine runtime execution is coming in a later update. Templates below support preview only.
      </div>
      <div className="list-stack">
        {TEMPLATES.map(tpl => (
          <div key={tpl.id} className="list-row">
            <div className="row-icon"><Workflow size={18} /></div>
            <div className="row-body">
              <div className="row-title">{tpl.title}</div>
              <div className="row-subtitle">{tpl.trigger} → {tpl.action}</div>
            </div>
            <button
              type="button"
              className="btn btn-sm"
              onClick={() => setResult(`Dry-run validated: "${tpl.title}" (no side effects executed).`)}
            >
              <Play size={13} /> Dry run
            </button>
          </div>
        ))}
      </div>
      {result && <div className="alert ok">{result}</div>}
    </div>
  );
}

export function ExtensionsView() {
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <div className="empty-state">
        <Blocks size={34} strokeWidth={1.5} />
        <p className="empty-state-title">No extensions installed</p>
        <p className="empty-state-desc">
          Unify extensions run with explicit capability permissions and isolated execution. The sandboxed plugin host is still in development.
        </p>
      </div>
    </div>
  );
}
