import { useEffect, useMemo, useState } from "react";
import {
  Check,
  ChevronLeft,
  ChevronRight,
  Download,
  Film,
  Image as ImageIcon,
  RefreshCw,
  Search,
  X,
} from "lucide-react";
import type { GalleryItem, GalleryPage, RuntimeTrustedPeer } from "../hooks/useUnifyAgent";
import { EmptyState, FriendlyErrorCard } from "./ui/Primitives";
import { formatBytes } from "./ui/DeviceIcon";

interface Props {
  peers: RuntimeTrustedPeer[];
  browse: (peerId: string, offset: number, search: string, album: string, mediaType: string) => Promise<GalleryPage>;
  download: (peerId: string, item: GalleryItem) => Promise<void>;
}

function groupByDate(items: GalleryItem[]): Array<{ label: string; items: GalleryItem[] }> {
  const groups = new Map<string, GalleryItem[]>();
  for (const item of items) {
    const label = item.added_at_ms > 0
      ? new Date(item.added_at_ms).toLocaleDateString(undefined, { year: "numeric", month: "long", day: "numeric" })
      : "Undated";
    const bucket = groups.get(label) ?? [];
    bucket.push(item);
    groups.set(label, bucket);
  }
  return Array.from(groups.entries()).map(([label, list]) => ({ label, items: list }));
}

export function GalleryPanel({ peers, browse, download }: Props) {
  const [target, setTarget] = useState(() => peers.find(p => p.online)?.peer_id ?? peers[0]?.peer_id ?? "");
  const [search, setSearch] = useState("");
  const [album, setAlbum] = useState("");
  const [mediaType, setMediaType] = useState("");
  const [page, setPage] = useState<GalleryPage>();
  const [preview, setPreview] = useState<GalleryItem>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [status, setStatus] = useState("");
  const [selected, setSelected] = useState<GalleryItem[]>([]);
  const [loadedFilter, setLoadedFilter] = useState("");
  const currentFilter = JSON.stringify([target, search, album, mediaType]);
  const selectedPeer = peers.find(peer => peer.peer_id === target);

  const items = page?.items ?? [];
  const dateGroups = useMemo(() => groupByDate(items), [items]);
  const previewIndex = preview ? items.findIndex(entry => entry.item_id === preview.item_id) : -1;

  // Automatically load gallery when an online peer is selected.
  useEffect(() => {
    const peer = peers.find(p => p.peer_id === target);
    if (peer?.online && !page && !busy && !error) {
      void load(false);
    }
  }, [target, peers]);

  // Lightbox keyboard navigation.
  useEffect(() => {
    if (!preview) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setPreview(undefined);
      } else if (e.key === "ArrowLeft" && previewIndex > 0) {
        setPreview(items[previewIndex - 1]);
      } else if (e.key === "ArrowRight" && previewIndex >= 0 && previewIndex < items.length - 1) {
        setPreview(items[previewIndex + 1]);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [preview, previewIndex, items]);

  async function load(next = false, overrides?: { album?: string; mediaType?: string; search?: string }) {
    const peer = peers.find(p => p.peer_id === target);
    if (!peer || busy) return;
    const useAlbum = overrides?.album !== undefined ? overrides.album : album;
    const useType = overrides?.mediaType !== undefined ? overrides.mediaType : mediaType;
    const useSearch = overrides?.search !== undefined ? overrides.search : search;
    setBusy(true);
    setError("");
    setStatus("");
    const filterKey = JSON.stringify([target, useSearch, useAlbum, useType]);
    if (!next || filterKey !== loadedFilter) setSelected([]);
    setPreview(undefined);
    try {
      const response = await browse(target, next ? page?.next_offset ?? 0 : 0, useSearch, useAlbum, useType);
      setPage(response);
      setLoadedFilter(filterKey);
    } catch (failure) {
      setPage(undefined);
      setError(failure instanceof Error ? failure.message : String(failure));
    } finally {
      setBusy(false);
    }
  }

  async function downloadItems(list: GalleryItem[]) {
    if (!selectedPeer || busy || list.length === 0) return;
    setBusy(true);
    setError("");
    setStatus("");
    let accepted = 0;
    try {
      for (const item of list) {
        await download(target, item);
        accepted++;
      }
      setSelected([]);
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : String(failure));
    } finally {
      setStatus(`${accepted} original download request${accepted === 1 ? "" : "s"} queued. Track progress in Send Files.`);
      setBusy(false);
    }
  }

  function toggleSelect(item: GalleryItem) {
    setSelected(list =>
      list.some(entry => entry.item_id === item.item_id)
        ? list.filter(entry => entry.item_id !== item.item_id)
        : [...list, item],
    );
  }

  const albums = page?.albums ?? [];

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
      {/* Clean Top Toolbar */}
      <div
        className="card card-compact"
        style={{
          display: "flex",
          alignItems: "center",
          gap: 10,
          flexWrap: "wrap",
          background: "var(--surface, #141417)",
          borderColor: "var(--border, #26262b)",
        }}
      >
        <select
          className="select"
          aria-label="Gallery device"
          value={target}
          disabled={busy}
          onChange={e => {
            setTarget(e.target.value);
            setPage(undefined);
            setPreview(undefined);
            setError("");
            setStatus("");
            setSelected([]);
            setAlbum("");
          }}
        >
          <option value="">Select device…</option>
          {peers.map(peer => (
            <option key={peer.peer_id} value={peer.peer_id}>
              {peer.name} · {peer.online ? "Online" : "Offline"}
            </option>
          ))}
        </select>

        <div className="topbar-search" style={{ flex: 1, minWidth: 180, width: "auto" }}>
          <Search size={14} />
          <input
            aria-label="Search gallery"
            placeholder="Search photos and videos…"
            value={search}
            disabled={busy}
            maxLength={256}
            onChange={e => setSearch(e.target.value)}
            onKeyDown={e => { if (e.key === "Enter") void load(false); }}
          />
        </div>

        <div className="segmented" role="group" aria-label="Media type">
          <button
            type="button"
            className={mediaType === "" ? "active" : ""}
            onClick={() => { setMediaType(""); if (selectedPeer) void load(false, { mediaType: "" }); }}
          >
            All
          </button>
          <button
            type="button"
            className={mediaType === "image/" ? "active" : ""}
            onClick={() => { setMediaType("image/"); if (selectedPeer) void load(false, { mediaType: "image/" }); }}
          >
            Photos
          </button>
          <button
            type="button"
            className={mediaType === "video/" ? "active" : ""}
            onClick={() => { setMediaType("video/"); if (selectedPeer) void load(false, { mediaType: "video/" }); }}
          >
            Videos
          </button>
        </div>

        <button
          type="button"
          className="btn btn-primary"
          style={{ background: "var(--accent, #3B82F6)", borderColor: "var(--accent, #3B82F6)", color: "#fff" }}
          disabled={!selectedPeer || busy}
          onClick={() => void load(false)}
        >
          <RefreshCw size={14} />
          {busy ? "Loading…" : "Browse"}
        </button>

        {selected.length > 0 && (
          <button type="button" className="btn" disabled={busy} onClick={() => void downloadItems(selected)}>
            <Download size={14} />
            Download ({selected.length})
          </button>
        )}
      </div>

      {/* Horizontal Album Filter Pills */}
      {page && (
        <div
          role="group"
          aria-label="Album filters"
          style={{
            display: "flex",
            alignItems: "center",
            gap: 6,
            overflowX: "auto",
            paddingBottom: 2,
          }}
        >
          <button
            type="button"
            className={`preset-pill ${album === "" ? "active" : ""}`}
            style={{
              whiteSpace: "nowrap",
              background: album === "" ? "rgba(59, 130, 246, 0.14)" : "var(--surface, #141417)",
              borderColor: album === "" ? "rgba(59, 130, 246, 0.45)" : "var(--border, #26262b)",
              color: album === "" ? "#fff" : "var(--text-secondary)",
            }}
            onClick={() => { setAlbum(""); if (selectedPeer) void load(false, { album: "" }); }}
          >
            All media ({page.total})
          </button>
          {albums.map(name => {
            const active = album === name;
            return (
              <button
                key={name}
                type="button"
                className={`preset-pill ${active ? "active" : ""}`}
                style={{
                  whiteSpace: "nowrap",
                  background: active ? "rgba(59, 130, 246, 0.14)" : "var(--surface, #141417)",
                  borderColor: active ? "rgba(59, 130, 246, 0.45)" : "var(--border, #26262b)",
                  color: active ? "#fff" : "var(--text-secondary)",
                }}
                onClick={() => { setAlbum(name); if (selectedPeer) void load(false, { album: name }); }}
              >
                {name}
              </button>
            );
          })}
        </div>
      )}

      {error && <FriendlyErrorCard error={error} peerName={selectedPeer?.name} featureHint="Gallery access" />}
      {status && <div className="alert ok" role="status">{status}</div>}

      {/* Airy Edge-to-Edge Grid */}
      <div style={{ display: "flex", flexDirection: "column", gap: 16, minWidth: 0 }}>
        {!selectedPeer ? (
          <EmptyState
            icon={<ImageIcon size={32} strokeWidth={1.5} />}
            title="Select a device to browse its gallery"
            description="Authorize your accessible gallery or specific albums on your phone or tablet, then browse thumbnails and download originals here."
          />
        ) : !page && !busy ? (
          <EmptyState
            icon={<ImageIcon size={32} strokeWidth={1.5} />}
            title={`Ready to browse ${selectedPeer.name}`}
            description="Click Browse to load authorized photos and videos from this device."
            action={
              <button
                type="button"
                className="btn btn-primary"
                style={{ background: "var(--accent, #3B82F6)", borderColor: "var(--accent, #3B82F6)", color: "#fff" }}
                disabled={!selectedPeer.online}
                onClick={() => void load(false)}
              >
                Browse {selectedPeer.name}
              </button>
            }
          />
        ) : page && page.items.length === 0 ? (
          <EmptyState
            icon={<ImageIcon size={32} strokeWidth={1.5} />}
            title="No matching photos or videos"
            description="Try another album or search filter, or authorize media sharing on your device."
          />
        ) : page ? (
          <>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", fontSize: 12.5, color: "var(--text-secondary)", fontVariantNumeric: "tabular-nums" }}>
              <span>{page.photos} photos · {page.videos} videos · {page.total} total</span>
              <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
                {selected.length > 0 && (
                  <button type="button" className="btn btn-sm btn-ghost" onClick={() => setSelected([])}>
                    Clear selection
                  </button>
                )}
                <button type="button" className="btn btn-sm" disabled={busy} onClick={() => void load(false)}>
                  <ChevronLeft size={14} /> First
                </button>
                <button
                  type="button"
                  className="btn btn-sm"
                  disabled={busy || !page.has_more || currentFilter !== loadedFilter}
                  onClick={() => void load(true)}
                >
                  Next <ChevronRight size={14} />
                </button>
              </div>
            </div>

            {dateGroups.map(group => (
              <div key={group.label} style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                <div style={{ fontSize: 12.5, fontWeight: 600, color: "var(--text-secondary)", letterSpacing: "0.01em" }}>
                  {group.label}
                </div>
                <div
                  style={{
                    display: "grid",
                    gridTemplateColumns: "repeat(auto-fill, minmax(132px, 1fr))",
                    gap: 6,
                  }}
                >
                  {group.items.map(item => {
                    const isSelected = selected.some(entry => entry.item_id === item.item_id);
                    const isVideo = item.mime_type.startsWith("video/");
                    return (
                      <div
                        key={item.item_id}
                        style={{
                          aspectRatio: "1",
                          borderRadius: 6,
                          overflow: "hidden",
                          border: isSelected ? "2px solid var(--accent, #3B82F6)" : "1px solid var(--border-subtle, #202024)",
                          background: "var(--surface-elevated, #202024)",
                          position: "relative",
                          transition: "border-color 120ms ease, transform 120ms ease",
                        }}
                      >
                        <button
                          type="button"
                          onClick={() => setPreview(item)}
                          style={{ width: "100%", height: "100%", padding: 0, border: "none", background: "transparent", cursor: "pointer", display: "block" }}
                          aria-label={`Preview ${item.display_name}`}
                        >
                          {item.thumbnail_jpeg_base64 ? (
                            <img
                              alt={item.display_name}
                              src={`data:image/jpeg;base64,${item.thumbnail_jpeg_base64}`}
                              style={{ width: "100%", height: "100%", objectFit: "cover", display: "block" }}
                            />
                          ) : (
                            <div style={{ width: "100%", height: "100%", display: "grid", placeItems: "center", color: "var(--text-muted)" }}>
                              {isVideo ? <Film size={24} /> : <ImageIcon size={24} />}
                            </div>
                          )}
                        </button>
                        <button
                          type="button"
                          aria-label={isSelected ? `Deselect ${item.display_name}` : `Select ${item.display_name}`}
                          onClick={e => { e.stopPropagation(); toggleSelect(item); }}
                          style={{
                            position: "absolute",
                            top: 6,
                            left: 6,
                            width: 22,
                            height: 22,
                            borderRadius: 999,
                            border: `1.5px solid ${isSelected ? "var(--accent, #3B82F6)" : "rgba(255,255,255,0.75)"}`,
                            background: isSelected ? "var(--accent, #3B82F6)" : "rgba(9,9,11,0.58)",
                            color: "#fff",
                            display: "grid",
                            placeItems: "center",
                            cursor: "pointer",
                            padding: 0,
                            boxShadow: "0 1px 4px rgba(0,0,0,0.45)",
                          }}
                        >
                          {isSelected ? <Check size={12} strokeWidth={3} /> : null}
                        </button>
                        {isVideo && (
                          <span
                            style={{
                              position: "absolute",
                              bottom: 6,
                              right: 6,
                              display: "inline-flex",
                              alignItems: "center",
                              gap: 4,
                              padding: "2px 6px",
                              borderRadius: 4,
                              fontSize: 10,
                              fontWeight: 600,
                              background: "rgba(9,9,11,0.78)",
                              color: "#fff",
                            }}
                          >
                            <Film size={10} /> Video
                          </span>
                        )}
                      </div>
                    );
                  })}
                </div>
              </div>
            ))}
          </>
        ) : null}
      </div>

      {/* Sleek Lightbox Preview */}
      {preview && selectedPeer && (
        <div
          className="modal-backdrop"
          style={{ background: "rgba(9, 9, 11, 0.88)", backdropFilter: "blur(8px)" }}
          role="dialog"
          aria-modal="true"
          aria-label={preview.display_name}
          onClick={() => setPreview(undefined)}
        >
          <div
            className="modal-card"
            style={{
              width: "min(860px, 100%)",
              background: "var(--surface, #141417)",
              borderColor: "var(--border, #26262b)",
              padding: 18,
            }}
            onClick={e => e.stopPropagation()}
          >
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12 }}>
              <div style={{ minWidth: 0 }}>
                <div style={{ fontWeight: 600, fontSize: 15, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  {preview.display_name}
                </div>
                <div style={{ fontSize: 12.5, color: "var(--text-secondary)", fontVariantNumeric: "tabular-nums" }}>
                  {preview.album} · {formatBytes(preview.size_bytes)}
                  {preview.added_at_ms > 0 ? ` · ${new Date(preview.added_at_ms).toLocaleString()}` : ""}
                  {previewIndex >= 0 ? ` · ${previewIndex + 1} / ${items.length}` : ""}
                </div>
              </div>
              <div style={{ display: "flex", gap: 8 }}>
                <button
                  type="button"
                  className="btn btn-primary btn-sm"
                  style={{ background: "var(--accent, #3B82F6)", borderColor: "var(--accent, #3B82F6)", color: "#fff" }}
                  disabled={busy}
                  onClick={() => void downloadItems([preview])}
                >
                  <Download size={14} /> Download original
                </button>
                <button type="button" className="btn-icon" aria-label="Close preview" onClick={() => setPreview(undefined)}>
                  <X size={18} />
                </button>
              </div>
            </div>

            <div
              style={{
                position: "relative",
                background: "#09090B",
                borderRadius: 8,
                border: "1px solid var(--border-subtle, #202024)",
                display: "grid",
                placeItems: "center",
                overflow: "hidden",
                minHeight: 280,
                maxHeight: "68vh",
              }}
            >
              {previewIndex > 0 && (
                <button
                  type="button"
                  aria-label="Previous item"
                  onClick={() => setPreview(items[previewIndex - 1])}
                  style={{
                    position: "absolute",
                    left: 10,
                    width: 34,
                    height: 34,
                    borderRadius: 999,
                    border: "1px solid rgba(255,255,255,0.18)",
                    background: "rgba(9,9,11,0.7)",
                    color: "#fff",
                    display: "grid",
                    placeItems: "center",
                    cursor: "pointer",
                  }}
                >
                  <ChevronLeft size={18} />
                </button>
              )}

              {preview.thumbnail_jpeg_base64 ? (
                <img
                  alt={preview.display_name}
                  src={`data:image/jpeg;base64,${preview.thumbnail_jpeg_base64}`}
                  style={{ maxWidth: "100%", maxHeight: "68vh", objectFit: "contain", display: "block" }}
                />
              ) : (
                <div style={{ padding: 48, color: "var(--text-muted)", fontSize: 13 }}>
                  Preview thumbnail unavailable. Download original to open full file.
                </div>
              )}

              {previewIndex >= 0 && previewIndex < items.length - 1 && (
                <button
                  type="button"
                  aria-label="Next item"
                  onClick={() => setPreview(items[previewIndex + 1])}
                  style={{
                    position: "absolute",
                    right: 10,
                    width: 34,
                    height: 34,
                    borderRadius: 999,
                    border: "1px solid rgba(255,255,255,0.18)",
                    background: "rgba(9,9,11,0.7)",
                    color: "#fff",
                    display: "grid",
                    placeItems: "center",
                    cursor: "pointer",
                  }}
                >
                  <ChevronRight size={18} />
                </button>
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
