import { useEffect, useMemo, useState } from "react";
import {
  CheckCircle2,
  File,
  FileUp,
  FolderOpen,
  Send,
  Upload,
  X,
} from "lucide-react";
import type { RuntimeTrustedPeer } from "../../hooks/useUnifyAgent";
import { DeviceIcon, formatBytes, formatRelativeTime } from "../ui/DeviceIcon";
import { EmptyState, FriendlyErrorCard } from "../ui/Primitives";

export interface SendFilesViewProps {
  peers: RuntimeTrustedPeer[];
  transfers: any[];
  receiveFolder: string;
  droppedPaths: string[];
  onClearDroppedPaths: () => void;
  onSendPaths: (peerId: string, paths: string[]) => Promise<{ sent: number; errors: string[] }>;
  onPickAndSend: (peerId: string) => Promise<unknown>;
  onCancelTransfer: (id: string) => Promise<void>;
  onOpenFolder: () => Promise<void>;
  onChooseReceiveFolder: () => Promise<void>;
}

function basename(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

export function SendFilesView({
  peers,
  transfers,
  receiveFolder,
  droppedPaths,
  onClearDroppedPaths,
  onSendPaths,
  onPickAndSend,
  onCancelTransfer,
  onOpenFolder,
  onChooseReceiveFolder,
}: SendFilesViewProps) {
  const [selectedPeerId, setSelectedPeerId] = useState(
    () => peers.find(p => p.online)?.peer_id ?? peers[0]?.peer_id ?? "",
  );
  const [stagedPaths, setStagedPaths] = useState<string[]>(droppedPaths);
  const [dragActive, setDragActive] = useState(false);
  const [htmlDropHint, setHtmlDropHint] = useState("");
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("");
  const [error, setError] = useState("");

  // Keep selectedPeerId valid when peer list changes.
  useEffect(() => {
    if (selectedPeerId && peers.some(p => p.peer_id === selectedPeerId)) return;
    setSelectedPeerId(peers.find(p => p.online)?.peer_id ?? peers[0]?.peer_id ?? "");
  }, [peers, selectedPeerId]);

  // Sync incoming dropped paths from native Tauri drop events.
  useEffect(() => {
    if (droppedPaths.length > 0) {
      setStagedPaths(droppedPaths);
      setHtmlDropHint("");
      setError("");
    } else {
      setStagedPaths([]);
    }
  }, [droppedPaths]);

  const selectedPeer = useMemo(
    () => peers.find(p => p.peer_id === selectedPeerId),
    [peers, selectedPeerId],
  );

  const removePath = (targetPath: string) => {
    setStagedPaths(prev => {
      const next = prev.filter(p => p !== targetPath);
      if (next.length === 0) onClearDroppedPaths();
      return next;
    });
  };

  const clearAll = () => {
    setStagedPaths([]);
    setHtmlDropHint("");
    onClearDroppedPaths();
  };

  const handlePrimarySend = async () => {
    if (!selectedPeer?.online || busy) return;
    setBusy(true);
    setError("");
    setStatus("");
    setHtmlDropHint("");
    try {
      if (stagedPaths.length > 0) {
        const res = await onSendPaths(selectedPeer.peer_id, stagedPaths);
        if (res.sent > 0) {
          setStatus(
            `Sent ${res.sent} file${res.sent === 1 ? "" : "s"} to ${selectedPeer.name}.`,
          );
          clearAll();
        }
        if (res.errors?.length > 0) {
          setError(res.errors.join("\n"));
        }
      } else {
        const out = await onPickAndSend(selectedPeer.peer_id);
        if (typeof out === "string" && out.trim()) {
          if (out.toLowerCase().includes("sent 0 ") || out.toLowerCase().startsWith("failed")) {
            setError(out);
          } else {
            setStatus(out);
          }
        }
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handlePickFiles = async () => {
    if (!selectedPeer?.online || busy) return;
    setBusy(true);
    setError("");
    setStatus("");
    setHtmlDropHint("");
    try {
      const out = await onPickAndSend(selectedPeer.peer_id);
      if (typeof out === "string" && out.trim()) {
        if (out.toLowerCase().includes("sent 0 ") || out.toLowerCase().startsWith("failed")) {
          setError(out);
        } else {
          setStatus(out);
        }
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const activeCount = transfers.filter(tx => {
    const s = String(tx.state ?? "").toLowerCase();
    return s !== "completed" && s !== "failed" && s !== "cancelled" && s !== "rejected";
  }).length;

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 20 }}>
      {/* 2-Column LocalSend-grade Split */}
      <div
        style={{
          display: "grid",
          gridTemplateColumns: "minmax(0, 1.35fr) minmax(280px, 1fr)",
          gap: 16,
          alignItems: "stretch",
        }}
      >
        {/* Left: Crisp Dashed Dropzone */}
        <div
          className={`dropzone ${dragActive ? "active drag-over" : ""}`}
          onDragEnter={e => {
            e.preventDefault();
            e.stopPropagation();
            setDragActive(true);
          }}
          onDragOver={e => {
            e.preventDefault();
            e.stopPropagation();
            setDragActive(true);
          }}
          onDragLeave={e => {
            e.preventDefault();
            if (e.currentTarget === e.target) setDragActive(false);
          }}
          onDrop={e => {
            e.preventDefault();
            e.stopPropagation();
            setDragActive(false);
            const names = Array.from(e.dataTransfer.files ?? [])
              .map(f => f.name)
              .filter(Boolean);
            if (names.length > 0 && droppedPaths.length === 0) {
              setHtmlDropHint(
                `Detected ${names.length} dropped item${names.length === 1 ? "" : "s"} (${names.slice(0, 3).join(", ")}${names.length > 3 ? "…" : ""}). Use Choose files if native drag paths aren't exposed here.`,
              );
            }
          }}
          style={{
            minHeight: 290,
            borderRadius: 16,
            border: `2px dashed ${dragActive ? "var(--accent, #3B82F6)" : "var(--border-strong, #32323a)"}`,
            background: dragActive
              ? "rgba(59, 130, 246, 0.1)"
              : "var(--surface, #141417)",
            boxShadow: dragActive ? "0 0 0 4px rgba(59, 130, 246, 0.14)" : "none",
            padding: "28px 24px",
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            justifyContent: "center",
            textAlign: "center",
            gap: 12,
            transition: "border-color 150ms ease, background 150ms ease, box-shadow 150ms ease",
          }}
        >
          <div
            style={{
              width: 56,
              height: 56,
              borderRadius: 16,
              background: dragActive ? "rgba(59, 130, 246, 0.22)" : "rgba(59, 130, 246, 0.12)",
              border: "1px solid rgba(59, 130, 246, 0.3)",
              color: "var(--accent, #3B82F6)",
              display: "grid",
              placeItems: "center",
              transition: "transform 150ms ease",
              transform: dragActive ? "scale(1.06)" : "scale(1)",
            }}
          >
            <Upload size={26} strokeWidth={1.8} />
          </div>

          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <div style={{ fontSize: 17, fontWeight: 650, letterSpacing: "-0.015em", color: "var(--text)" }}>
              {dragActive ? "Release to stage files" : "Drop files here to send"}
            </div>
            <div style={{ fontSize: 13, color: "var(--text-secondary)", maxWidth: 340 }}>
              Encrypted direct transfer over your local Wi-Fi — zero cloud uploads, full original quality.
            </div>
          </div>

          <div style={{ display: "flex", gap: 8, flexWrap: "wrap", justifyContent: "center", marginTop: 2 }}>
            <button
              type="button"
              className="btn"
              style={{
                background: "var(--surface-elevated, #202024)",
                borderColor: "var(--border-strong, #32323a)",
              }}
              disabled={!selectedPeer?.online || busy}
              onClick={() => void handlePickFiles()}
            >
              <FileUp size={14} /> Choose files
            </button>
            {stagedPaths.length > 0 && (
              <button type="button" className="btn btn-ghost btn-sm" onClick={clearAll}>
                Clear ({stagedPaths.length})
              </button>
            )}
          </div>

          {/* Live Preview Chips for Dropped Paths */}
          {stagedPaths.length > 0 && (
            <div
              aria-label="Staged files"
              style={{
                width: "100%",
                display: "flex",
                flexWrap: "wrap",
                justifyContent: "center",
                gap: 6,
                marginTop: 8,
                paddingTop: 12,
                borderTop: "1px solid var(--border-subtle, #202024)",
                maxHeight: 112,
                overflowY: "auto",
              }}
            >
              {stagedPaths.map(path => (
                <span
                  key={path}
                  title={path}
                  style={{
                    display: "inline-flex",
                    alignItems: "center",
                    gap: 6,
                    padding: "4px 6px 4px 10px",
                    borderRadius: 999,
                    background: "var(--surface-elevated, #202024)",
                    border: "1px solid rgba(59, 130, 246, 0.35)",
                    color: "var(--text)",
                    fontSize: 12,
                    fontWeight: 500,
                    maxWidth: 240,
                  }}
                >
                  <File size={12} style={{ color: "var(--accent, #3B82F6)", flexShrink: 0 }} />
                  <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                    {basename(path)}
                  </span>
                  <button
                    type="button"
                    aria-label={`Remove ${basename(path)}`}
                    onClick={() => removePath(path)}
                    style={{
                      width: 18,
                      height: 18,
                      borderRadius: 999,
                      border: "none",
                      background: "rgba(255,255,255,0.08)",
                      color: "var(--text-secondary)",
                      display: "grid",
                      placeItems: "center",
                      cursor: "pointer",
                      padding: 0,
                      flexShrink: 0,
                    }}
                  >
                    <X size={11} />
                  </button>
                </span>
              ))}
            </div>
          )}

          {htmlDropHint && (
            <div style={{ fontSize: 12, color: "var(--text-secondary)", maxWidth: 380, marginTop: 4 }}>
              {htmlDropHint}
            </div>
          )}
        </div>

        {/* Right: Selectable Peer Cards + Single Primary CTA */}
        <div
          className="card"
          style={{
            display: "flex",
            flexDirection: "column",
            gap: 12,
            background: "var(--surface, #141417)",
            borderColor: "var(--border, #26262b)",
            padding: 16,
          }}
        >
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
            <div style={{ fontSize: 14, fontWeight: 600 }}>Recipient device</div>
            <span style={{ fontSize: 12, color: "var(--text-muted)", fontVariantNumeric: "tabular-nums" }}>
              {peers.filter(p => p.online).length} online
            </span>
          </div>

          {peers.length === 0 ? (
            <div style={{ flex: 1, display: "grid", placeItems: "center" }}>
              <EmptyState
                icon={<Send size={26} strokeWidth={1.5} />}
                title="No paired devices"
                description="Pair a phone, tablet, or PC under Devices to start sending files."
              />
            </div>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: 8, flex: 1, maxHeight: 220, overflowY: "auto" }}>
              {peers.map(peer => {
                const isSelected = peer.peer_id === selectedPeerId;
                return (
                  <button
                    key={peer.peer_id}
                    type="button"
                    onClick={() => setSelectedPeerId(peer.peer_id)}
                    style={{
                      width: "100%",
                      display: "flex",
                      alignItems: "center",
                      gap: 12,
                      padding: "11px 12px",
                      borderRadius: 10,
                      border: `1px solid ${isSelected ? "var(--accent, #3B82F6)" : "var(--border, #26262b)"}`,
                      background: isSelected ? "rgba(59, 130, 246, 0.1)" : "var(--surface-elevated, #202024)",
                      color: "var(--text)",
                      textAlign: "left",
                      cursor: "pointer",
                      transition: "border-color 130ms ease, background 130ms ease",
                    }}
                  >
                    <div
                      style={{
                        width: 34,
                        height: 34,
                        borderRadius: 9,
                        background: isSelected ? "rgba(59, 130, 246, 0.2)" : "rgba(255,255,255,0.05)",
                        color: isSelected ? "var(--accent, #3B82F6)" : "var(--text-secondary)",
                        display: "grid",
                        placeItems: "center",
                        flexShrink: 0,
                      }}
                    >
                      <DeviceIcon type={peer.device_type} size={17} />
                    </div>
                    <div style={{ flex: 1, minWidth: 0 }}>
                      <div style={{ fontWeight: 600, fontSize: 13.5, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                        {peer.name}
                      </div>
                      <div style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: "var(--text-secondary)", marginTop: 1 }}>
                        <span
                          className="status-dot"
                          style={{ background: peer.online ? "var(--connected, #22c55e)" : "var(--text-muted)" }}
                        />
                        <span>{peer.online ? "Online" : "Offline"}</span>
                        {peer.online && peer.rtt_ms != null && (
                          <span style={{ color: "var(--text-muted)", fontVariantNumeric: "tabular-nums" }}>
                            · {peer.rtt_ms} ms
                          </span>
                        )}
                      </div>
                    </div>
                    <div
                      style={{
                        width: 16,
                        height: 16,
                        borderRadius: 999,
                        border: `2px solid ${isSelected ? "var(--accent, #3B82F6)" : "var(--border-strong, #3f3f46)"}`,
                        background: isSelected ? "var(--accent, #3B82F6)" : "transparent",
                        display: "grid",
                        placeItems: "center",
                        flexShrink: 0,
                      }}
                    >
                      {isSelected && <span style={{ width: 6, height: 6, borderRadius: 999, background: "#fff" }} />}
                    </div>
                  </button>
                );
              })}
            </div>
          )}

          <button
            type="button"
            className="btn btn-primary"
            style={{
              width: "100%",
              height: 40,
              fontSize: 13.5,
              fontWeight: 600,
              background: "var(--accent, #3B82F6)",
              borderColor: "var(--accent, #3B82F6)",
              color: "#fff",
              marginTop: "auto",
            }}
            disabled={!selectedPeer?.online || busy}
            onClick={() => void handlePrimarySend()}
          >
            <Send size={15} />
            {busy
              ? "Sending…"
              : stagedPaths.length > 0
                ? `Send ${stagedPaths.length} file${stagedPaths.length === 1 ? "" : "s"}`
                : "Send files"}
          </button>
        </div>
      </div>

      {error && (
        <FriendlyErrorCard
          error={error}
          peerName={selectedPeer?.name}
          featureHint="Send files"
          onRetry={selectedPeer?.online && !busy ? () => void handlePrimarySend() : undefined}
        />
      )}
      {status && !error && <div className="alert ok" role="status">{status}</div>}

      {/* Clean Transfer Queue */}
      <section style={{ display: "flex", flexDirection: "column", gap: 10 }}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <h2 className="section-heading" style={{ fontSize: 16 }}>Transfer queue</h2>
            <span className="pill" style={{ fontVariantNumeric: "tabular-nums" }}>
              {activeCount > 0 ? `${activeCount} active` : transfers.length}
            </span>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            <button
              type="button"
              className="btn btn-sm btn-ghost"
              title={receiveFolder || "Choose receive folder"}
              onClick={() => void onChooseReceiveFolder()}
              style={{ maxWidth: 260, overflow: "hidden", textOverflow: "ellipsis" }}
            >
              {receiveFolder ? `Save to: ${basename(receiveFolder)}` : "Set receive folder"}
            </button>
            <button type="button" className="btn btn-sm" onClick={() => void onOpenFolder()}>
              <FolderOpen size={14} /> Open receive folder
            </button>
          </div>
        </div>

        {transfers.length === 0 ? (
          <div
            style={{
              padding: "20px 18px",
              borderRadius: 12,
              background: "var(--surface, #141417)",
              border: "1px solid var(--border, #26262b)",
              color: "var(--text-secondary)",
              fontSize: 13,
            }}
          >
            Files you send and receive appear here with live progress and integrity verification.
          </div>
        ) : (
          <div className="list-stack">
            {transfers.map(tx => {
              const id = String(tx.transfer_id ?? tx.id ?? "");
              const fileName = String(tx.file_name ?? tx.name ?? "File");
              const peerName = String(tx.peer_name ?? "Device");
              const direction = String(tx.direction ?? "send");
              const state = String(tx.state ?? "pending").toLowerCase();
              const total = Number(tx.total_bytes ?? 0);
              const committed = Number(tx.committed_bytes ?? 0);
              const pct = total > 0 ? Math.min(100, Math.round((committed / total) * 100)) : state === "completed" ? 100 : 0;
              const done = state === "completed";
              const failed = state === "failed" || state === "cancelled" || state === "rejected";
              const pillTone = done ? "ok" : failed ? "warn" : "accent";
              const pillLabel = done ? "Verified" : failed ? state.charAt(0).toUpperCase() + state.slice(1) : `${pct}%`;

              return (
                <div
                  key={id || fileName}
                  className="list-row"
                  style={{
                    flexDirection: "column",
                    alignItems: "stretch",
                    gap: 8,
                    padding: "11px 14px",
                    background: "var(--surface, #141417)",
                    borderColor: "var(--border, #26262b)",
                  }}
                >
                  <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
                    <div
                      className={`row-icon ${done ? "ok" : failed ? "warn" : ""}`}
                      style={{ width: 32, height: 32, borderRadius: 8 }}
                    >
                      {done ? <CheckCircle2 size={16} /> : <FileUp size={16} />}
                    </div>
                    <div className="row-body">
                      <div className="row-title" style={{ fontSize: 13.5 }}>{fileName}</div>
                      <div className="row-subtitle" style={{ fontVariantNumeric: "tabular-nums" }}>
                        {direction === "receive" ? "From" : "To"} {peerName}
                        {total > 0 ? ` · ${formatBytes(committed)} / ${formatBytes(total)}` : ""}
                        {tx.updated_at_ms ? ` · ${formatRelativeTime(Number(tx.updated_at_ms))}` : ""}
                      </div>
                    </div>
                    <span className={`pill ${pillTone}`} style={{ fontVariantNumeric: "tabular-nums" }}>
                      {pillLabel}
                    </span>
                    {!done && !failed && id && (
                      <button
                        type="button"
                        className="btn btn-sm btn-ghost"
                        onClick={() => void onCancelTransfer(id).catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)))}
                      >
                        <X size={13} /> Cancel
                      </button>
                    )}
                  </div>

                  {/* Crisp 3px Progress Bar */}
                  <div
                    role="progressbar"
                    aria-valuenow={pct}
                    aria-valuemin={0}
                    aria-valuemax={100}
                    style={{
                      width: "100%",
                      height: 3,
                      borderRadius: 999,
                      background: "var(--surface-elevated, #202024)",
                      overflow: "hidden",
                    }}
                  >
                    <div
                      style={{
                        width: `${pct}%`,
                        height: "100%",
                        borderRadius: 999,
                        background: done
                          ? "var(--connected, #22c55e)"
                          : failed
                            ? "var(--warn, #f59e0b)"
                            : "var(--accent, #3B82F6)",
                        transition: "width 200ms ease",
                      }}
                    />
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>
    </div>
  );
}
