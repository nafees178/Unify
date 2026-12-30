import { useState } from "react";
import { WINDOWS_ROUTES } from "./routes/routes";

export function App() {
  const [activeId, setActiveId] = useState("dashboard");
  const current = WINDOWS_ROUTES.find((r) => r.id === activeId) ?? WINDOWS_ROUTES[0];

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

        <section className="card" aria-live="polite">
          <h2 style={{ marginTop: 0, fontSize: 16 }}>Local Agent Status</h2>
          <p style={{ marginBottom: 0, color: "var(--text-muted)" }}>
            Desktop shell is running in R0 baseline mode. Connect to the per-user{" "}
            <code>unify-win-agent</code> named pipe to manage trusted peers, grants, and
            active sessions. No internet connection or cloud account is required.
          </p>
        </section>
      </main>
    </div>
  );
}
