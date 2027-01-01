import { useState } from "react";
import { ExternalLink, Link2, Send, StickyNote, Trash2 } from "lucide-react";
import type { RuntimeSnapshot } from "../../hooks/useUnifyAgent";
import { EmptyState, FriendlyErrorCard } from "../ui/Primitives";

interface NoteEntry {
  id: string;
  text: string;
  createdAt: string;
}

interface InboxViewProps {
  runtime: RuntimeSnapshot | null;
  notes: NoteEntry[];
  onAddNote: (text: string) => Promise<void>;
  onDeleteNote: (id: string) => Promise<void>;
  onSendNoteToPeer: (peerId: string, body: string) => Promise<string | null>;
  onSendHandoff: (peerId: string, url: string) => Promise<string>;
  onResolveHandoff: (activityId: string, open: boolean) => Promise<void>;
}

export function InboxView({
  runtime,
  notes,
  onAddNote,
  onDeleteNote,
  onSendNoteToPeer,
  onSendHandoff,
  onResolveHandoff,
}: InboxViewProps) {
  const peers = runtime?.trusted_peers ?? [];
  const handoffs = runtime?.pending_handoffs ?? [];
  const [noteDraft, setNoteDraft] = useState("");
  const [noteTarget, setNoteTarget] = useState("");
  const [urlDraft, setUrlDraft] = useState("");
  const [urlTarget, setUrlTarget] = useState(() => peers.find(p => p.online)?.peer_id ?? "");
  const [status, setStatus] = useState("");
  const [error, setError] = useState("");

  async function saveOrSend() {
    const trimmed = noteDraft.trim();
    if (!trimmed) return;
    setStatus(""); setError("");
    try {
      if (noteTarget) {
        await onSendNoteToPeer(noteTarget, trimmed);
        const name = peers.find(p => p.peer_id === noteTarget)?.name ?? "device";
        setStatus(`Note sent to ${name}.`);
      } else {
        await onAddNote(trimmed);
        setStatus("Note saved locally.");
      }
      setNoteDraft("");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }

  async function sendUrl() {
    const trimmed = urlDraft.trim();
    if (!trimmed || !urlTarget) return;
    setStatus(""); setError("");
    try {
      await onSendHandoff(urlTarget, trimmed);
      setStatus("Link handoff offer sent.");
      setUrlDraft("");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      {handoffs.length > 0 && (
        <section>
          <div className="section-row"><h2 className="section-heading">Incoming links</h2></div>
          <div className="list-stack">
            {handoffs.map(h => (
              <div key={h.activity_id} className="list-row">
                <div className="row-icon"><Link2 size={16} /></div>
                <div className="row-body">
                  <div className="row-title">{h.url}</div>
                  <div className="row-subtitle">From {h.from_name}</div>
                </div>
                <button type="button" className="btn btn-primary btn-sm" onClick={() => void onResolveHandoff(h.activity_id, true)}>
                  <ExternalLink size={13} /> Open
                </button>
                <button type="button" className="btn btn-sm" onClick={() => void onResolveHandoff(h.activity_id, false)}>Decline</button>
              </div>
            ))}
          </div>
        </section>
      )}

      {/* Compose Note */}
      <div className="card" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10, flexWrap: "wrap" }}>
          <h3 className="section-heading">New note</h3>
          <select className="select" aria-label="Note destination" value={noteTarget} onChange={e => setNoteTarget(e.target.value)}>
            <option value="">Save locally</option>
            {peers.map(p => (
              <option key={p.peer_id} value={p.peer_id}>Send to {p.name} · {p.online ? "Online" : "Offline"}</option>
            ))}
          </select>
        </div>
        <textarea
          className="textarea"
          placeholder="Write a note, reminder, or snippet…"
          value={noteDraft}
          onChange={e => setNoteDraft(e.target.value)}
        />
        <div style={{ display: "flex", justifyContent: "flex-end" }}>
          <button type="button" className="btn btn-primary" disabled={!noteDraft.trim()} onClick={() => void saveOrSend()}>
            <Send size={14} /> {noteTarget ? "Send note" : "Save note"}
          </button>
        </div>
      </div>

      {/* Send URL Handoff */}
      <div className="card card-compact" style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
        <Link2 size={16} style={{ color: "var(--accent)", marginLeft: 4 }} />
        <input
          className="input"
          style={{ flex: 1, minWidth: 180 }}
          placeholder="https://example.com"
          value={urlDraft}
          onChange={e => setUrlDraft(e.target.value)}
        />
        <select className="select" aria-label="Handoff target device" value={urlTarget} onChange={e => setUrlTarget(e.target.value)}>
          <option value="">Select device…</option>
          {peers.map(p => (
            <option key={p.peer_id} value={p.peer_id}>{p.name} · {p.online ? "Online" : "Offline"}</option>
          ))}
        </select>
        <button type="button" className="btn" disabled={!urlDraft.trim() || !urlTarget} onClick={() => void sendUrl()}>
          Open on device
        </button>
      </div>

      {error && <FriendlyErrorCard error={error} />}
      {status && <div className="alert ok">{status}</div>}

      {/* Saved Notes */}
      <section>
        <div className="section-row"><h2 className="section-heading">Notes ({notes.length})</h2></div>
        {notes.length === 0 ? (
          <EmptyState
            icon={<StickyNote size={30} strokeWidth={1.5} />}
            title="Inbox is empty"
            description="Saved notes and received snippets appear here offline and persist locally."
          />
        ) : (
          <div className="list-stack">
            {notes.map(note => (
              <div key={note.id} className="list-row">
                <div className="row-icon"><StickyNote size={16} /></div>
                <div className="row-body">
                  <div className="row-title" style={{ whiteSpace: "pre-wrap", fontWeight: 500 }}>{note.text}</div>
                  <div className="row-subtitle">{note.createdAt}</div>
                </div>
                <button type="button" className="btn-icon" aria-label="Delete note" onClick={() => void onDeleteNote(note.id)}>
                  <Trash2 size={15} />
                </button>
              </div>
            ))}
          </div>
        )}
      </section>
    </div>
  );
}
