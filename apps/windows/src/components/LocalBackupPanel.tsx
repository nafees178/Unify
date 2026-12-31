import { useState } from "react";
import { HardDrive } from "lucide-react";

interface Props {
  chooseFolder: (destination: boolean) => Promise<string | null>;
  runBackup: (source: string, destination: string) => Promise<{ copied_files: number; skipped_unchanged: number; copied_bytes: number; conflict_copies: number } | null>;
}

export function LocalBackupPanel({ chooseFolder, runBackup }: Props) {
  const [source, setSource] = useState("");
  const [destination, setDestination] = useState("");
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState(false);

  async function selectFolder(isDestination: boolean) {
    setBusy(true);
    try {
      const path = await chooseFolder(isDestination);
      if (path) {
        if (isDestination) setDestination(path); else setSource(path);
        setStatus("");
      }
    } catch (error) { setStatus(error instanceof Error ? error.message : String(error)); }
    finally { setBusy(false); }
  }

  async function backup() {
    setBusy(true);
    setStatus("Comparing and verifying files…");
    try {
      const report = await runBackup(source, destination);
      setStatus(report ? `${report.copied_files} copied · ${report.skipped_unchanged} unchanged · ${report.conflict_copies} conflict copies` : "Desktop runtime unavailable");
    } catch (error) { setStatus(error instanceof Error ? error.message : String(error)); }
    finally { setBusy(false); }
  }

  return (
    <div className="card" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
      <div>
        <h3 className="section-heading">Local folder backup</h3>
        <p className="page-subtitle" style={{ fontSize: 13 }}>
          Skip unchanged files and keep both copies if a file changed in both folders.
        </p>
      </div>
      <div style={{ display: "grid", gridTemplateColumns: "auto 1fr", alignItems: "center", gap: 10 }}>
        <button type="button" className="btn" disabled={busy} onClick={() => void selectFolder(false)}>Source folder</button>
        <span style={{ fontSize: 12.5, color: "var(--text-secondary)", overflowWrap: "anywhere" }}>{source || "Not selected"}</span>
        <button type="button" className="btn" disabled={busy} onClick={() => void selectFolder(true)}>Destination</button>
        <span style={{ fontSize: 12.5, color: "var(--text-secondary)", overflowWrap: "anywhere" }}>{destination || "Not selected"}</span>
      </div>
      <div>
        <button type="button" className="btn btn-primary" disabled={busy || !source || !destination} onClick={() => void backup()}>
          <HardDrive size={14} /> {busy ? "Backing up…" : "Run backup"}
        </button>
      </div>
      {status && <div className="alert" role="status">{status}</div>}
    </div>
  );
}
