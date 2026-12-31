import { useState } from "react";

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
    } catch (error) { setStatus(String(error)); }
    finally { setBusy(false); }
  }

  async function backup() {
    setBusy(true);
    setStatus("Comparing and verifying source files…");
    try {
      const report = await runBackup(source, destination);
      setStatus(report ? `${report.copied_files} files copied, ${report.skipped_unchanged} unchanged, ${report.conflict_copies} conflict copies (${report.copied_bytes.toLocaleString()} bytes).` : "Desktop runtime unavailable");
    } catch (error) { setStatus(String(error)); }
    finally { setBusy(false); }
  }

  return <div style={{ display: "grid", gap: 10 }}>
    <h2 style={{ margin: 0 }}>Local folder backup</h2>
    <p style={{ margin: 0, color: "var(--text-muted)" }}>Back up one local folder to another. Changed files keep both versions and unchanged files are skipped.</p>
    <div style={{ display: "grid", gridTemplateColumns: "auto 1fr", alignItems: "center", gap: 8 }}>
      <button disabled={busy} onClick={() => void selectFolder(false)}>Choose source</button><span style={{ overflowWrap: "anywhere" }}>{source || "No source selected"}</span>
      <button disabled={busy} onClick={() => void selectFolder(true)}>Choose destination</button><span style={{ overflowWrap: "anywhere" }}>{destination || "No destination selected"}</span>
    </div>
    <button disabled={busy || !source || !destination} onClick={() => void backup()}>{busy ? "Working…" : "Run backup"}</button>
    {status && <p role="status">{status}</p>}
  </div>;
}
