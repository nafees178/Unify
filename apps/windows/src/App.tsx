import { useState } from "react";
import { WINDOWS_ROUTES } from "./routes/routes";

interface NoteEntry {
  id: string;
  text: string;
  createdAt: string;
}

export function App() {
  const [activeId, setActiveId] = useState("dashboard");
  const [privateClipboard, setPrivateClipboard] = useState(false);
  const [clipboardDraft, setClipboardDraft] = useState("");
  const [noteDraft, setNoteDraft] = useState("");
  const [notes, setNotes] = useState<NoteEntry[]>([
    {
      id: "welcome",
      text: "Welcome to Unify personal inbox. Notes are queued locally with no cloud account.",
      createdAt: "Local baseline",
    },
  ]);

  const current = WINDOWS_ROUTES.find((r) => r.id === activeId) ?? WINDOWS_ROUTES[0];

  const handleAddNote = () => {
    const trimmed = noteDraft.trim();
    if (!trimmed) return;
    setNotes((prev) => [
      { id: crypto.randomUUID(), text: trimmed, createdAt: new Date().toLocaleTimeString() },
      ...prev,
    ]);
    setNoteDraft("");
  };

  return (
    <div className="shell">
      <nav className="sidebar" aria-label="Primary navigation">
        <div className="brand">Unify</div>
        {WINDOWS_ROUTES.map((route) => (
          <button
            key={route.id}
            type="button"
            className={`nav-btn ${route.id === current.id ? "active" : ""}`}
            aria-current={route.id === current.id ? "page" : undefined}
            onClick={() => setActiveId(route.id)}
          >
            <span>{route.label}</span>
            <span className="badge">{route.stage}</span>
          </button>
        ))}
      </nav>

      <main className="main">
        <header>
          <span className={`badge ${current.status}`}>{current.status.replace("_", " ")}</span>
          <h1 style={{ margin: "8px 0 4px" }}>{current.label}</h1>
          <p style={{ margin: 0, color: "var(--text-muted)" }}>{current.description}</p>
        </header>

        {current.id === "clipboard" && (
          <section className="card">
            <label style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 12 }}>
              <input
                type="checkbox"
                checked={privateClipboard}
                onChange={(e) => setPrivateClipboard(e.target.checked)}
              />
              Private Pause Mode (stops all outgoing &amp; incoming clipboard sync)
            </label>
            <textarea
              rows={3}
              value={clipboardDraft}
              onChange={(e) => setClipboardDraft(e.target.value)}
              placeholder="Paste text or URL for explicit send..."
              style={{
                width: "100%",
                padding: 10,
                borderRadius: 8,
                border: "1px solid var(--border)",
                background: "var(--bg)",
                color: "var(--text)",
              }}
            />
            <button
              type="button"
              disabled={privateClipboard || !clipboardDraft.trim()}
              onClick={() => setClipboardDraft("")}
              style={{ marginTop: 10, padding: "8px 14px", borderRadius: 8, cursor: "pointer" }}
            >
              Queue Manual Send
            </button>
          </section>
        )}

        {current.id === "inbox" && (
          <section className="card">
            <div style={{ display: "flex", gap: 8, marginBottom: 14 }}>
              <input
                type="text"
                value={noteDraft}
                onChange={(e) => setNoteDraft(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && handleAddNote()}
                placeholder="Write a personal note..."
                style={{
                  flex: 1,
                  padding: "8px 12px",
                  borderRadius: 8,
                  border: "1px solid var(--border)",
                  background: "var(--bg)",
                  color: "var(--text)",
                }}
              />
              <button
                type="button"
                onClick={handleAddNote}
                disabled={!noteDraft.trim()}
                style={{ padding: "8px 14px", borderRadius: 8, cursor: "pointer" }}
              >
                Save Note
              </button>
            </div>
            <ul style={{ listStyle: "none", padding: 0, margin: 0, display: "grid", gap: 8 }}>
              {notes.map((n) => (
                <li
                  key={n.id}
                  style={{
                    padding: 12,
                    borderRadius: 8,
                    border: "1px solid var(--border)",
                    background: "var(--bg)",
                  }}
                >
                  <div>{n.text}</div>
                  <small style={{ color: "var(--text-muted)" }}>{n.createdAt}</small>
                </li>
              ))}
            </ul>
          </section>
        )}

        {current.id !== "clipboard" && current.id !== "inbox" && (
          <section className="card" aria-live="polite">
            <h2 style={{ marginTop: 0, fontSize: 16 }}>Local Agent Status</h2>
            <p style={{ marginBottom: 0, color: "var(--text-muted)" }}>
              Running in R2 preview mode. Wire protocol v1.0, mutual TLS 1.3 pin store (resumption
              disabled), pairing handshake, and resumable chunk staging are implemented and tested
              in Rust. No internet connection or cloud account is required.
            </p>
          </section>
        )}
      </main>
    </div>
  );
}
