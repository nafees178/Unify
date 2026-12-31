import { useEffect, useMemo, useState } from "react";
import {
  Check,
  ChevronLeft,
  ChevronRight,
  Download,
  Film,
  Folder,
  Image as ImageIcon,
  RefreshCw,
  Search,
  X,
} from "lucide-react";
import type { GalleryItem, GalleryPage, RuntimeTrustedPeer } from "../hooks/useUnifyAgent";
import { EmptyState } from "./ui/Primitives";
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

  const dateGroups = useMemo(() => groupByDate(page?.items ?? []), [page?.items]);

  // Automatically load gallery when an online peer is selected (Phone Link UX).
  useEffect(() => {
    const peer = peers.find(p => p.peer_id === target);
    if (peer?.online && !page && !busy && !error) {
      void load(false);
    }
  }, [target, peers]);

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

  async function downloadItems(items: GalleryItem[]) {
    if (!selectedPeer || busy || items.length === 0) return;
    setBusy(true);
    setError("");
    setStatus("");
    let accepted = 0;
    try {
      for (const item of items) {
        await download(target, item);
        accepted++;
      }
      setSelected([]);
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : String(failure));
    } finally {
      setStatus(`${accepted} original download request${accepted === 1 ? "" : "s"} queued. Track progress in Files.`);
      setBusy(false);
    }
  }

  function toggleSelect(item: GalleryItem) {
    setSelected(items =>
      items.some(entry => entry.item_id === item.item_id)
        ? items.filter(entry => entry.item_id !== item.item_id)
        : [...items, item],
    );
  }

  const albums = page?.albums ?? [];

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      {/* Toolbar */}
      <div className="card card-compact" style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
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

        <button type="button" className="btn btn-primary" disabled={!selectedPeer || busy} onClick={() => void load(false)}>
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

      {error && <div className="alert danger" role="alert">{error}</div>}
      {status && <div className="alert ok" role="status">{status}</div>}

      {/* Main Gallery Layout */}
      <div className="gallery-layout">
        {/* Album Sidebar */}
        <aside className="card card-compact" style={{ display: "flex", flexDirection: "column", gap: 4, alignSelf: "start" }}>
          <div className="nav-section-label" style={{ paddingLeft: 6 }}>Library</div>
          <button
            type="button"
            className={`nav-item ${album === "" ? "active" : ""}`}
            onClick={() => { setAlbum(""); if (selectedPeer && page) void load(false, { album: "" }); }}
          >
            <ImageIcon size={15} />
            <span>All media</span>
            {page ? <span style={{ marginLeft: "auto", fontSize: 11.5, color: "var(--text-muted)" }}>{page.total}</span> : null}
          </button>
          <button
            type="button"
            className={`nav-item ${mediaType === "video/" ? "active" : ""}`}
            onClick={() => { setMediaType("video/"); if (selectedPeer) void load(false, { mediaType: "video/" }); }}
          >
            <Film size={15} />
            <span>Videos</span>
            {page ? <span style={{ marginLeft: "auto", fontSize: 11.5, color: "var(--text-muted)" }}>{page.videos}</span> : null}
          </button>

          {albums.length > 0 && (
            <>
              <div className="nav-section-label" style={{ paddingLeft: 6, marginTop: 12 }}>Albums</div>
              {albums.map(name => (
                <button
                  key={name}
                  type="button"
                  className={`nav-item ${album === name ? "active" : ""}`}
                  onClick={() => { setAlbum(name); if (selectedPeer) void load(false, { album: name }); }}
                >
                  <Folder size={15} />
                  <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{name}</span>
                </button>
              ))}
            </>
          )}
        </aside>

        {/* Thumbnail Grid */}
        <div style={{ display: "flex", flexDirection: "column", gap: 16, minWidth: 0 }}>
          {!selectedPeer ? (
            <EmptyState
              icon={<ImageIcon size={32} strokeWidth={1.5} />}
              title="Select a device to browse its gallery"
              description="Authorize your entire accessible gallery or specific albums on your phone or tablet, then browse thumbnails and download originals here."
            />
          ) : !page && !busy ? (
            <EmptyState
              icon={<ImageIcon size={32} strokeWidth={1.5} />}
              title={`Ready to browse ${selectedPeer.name}`}
              description="Click Browse to load authorized photos and videos from this device."
              action={
                <button type="button" className="btn btn-primary" disabled={!selectedPeer.online} onClick={() => void load(false)}>
                  Browse {selectedPeer.name}
                </button>
              }
            />
          ) : page && page.items.length === 0 ? (
            <EmptyState
              icon={<ImageIcon size={32} strokeWidth={1.5} />}
              title="No matching photos or videos"
              description="Try another filter, or authorize media sharing on your device under Gallery."
            />
          ) : page ? (
            <>
              <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", fontSize: 13, color: "var(--text-secondary)" }}>
                <span>{page.photos} photos · {page.videos} videos · {page.total} matching</span>
                <div style={{ display: "flex", gap: 6 }}>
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
                  <div style={{ fontSize: 13, fontWeight: 600, color: "var(--text-secondary)" }}>{group.label}</div>
                  <div className="gallery-grid">
                    {group.items.map(item => {
                      const isSelected = selected.some(entry => entry.item_id === item.item_id);
                      const isVideo = item.mime_type.startsWith("video/");
                      return (
                        <div
                          key={item.item_id}
                          className="gallery-tile"
                          style={{ borderColor: isSelected ? "var(--accent)" : undefined }}
                        >
                          <button
                            type="button"
                            onClick={() => setPreview(item)}
                            style={{ width: "100%", height: "100%", padding: 0, border: "none", background: "transparent", cursor: "pointer", display: "block" }}
                            aria-label={`Preview ${item.display_name}`}
                          >
                            {item.thumbnail_jpeg_base64 ? (
                              <img alt={item.display_name} src={`data:image/jpeg;base64,${item.thumbnail_jpeg_base64}`} />
                            ) : (
                              <div style={{ width: "100%", height: "100%", display: "grid", placeItems: "center", color: "var(--text-muted)" }}>
                                {isVideo ? <Film size={28} /> : <ImageIcon size={28} />}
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
                              border: `1.5px solid ${isSelected ? "var(--accent)" : "rgba(255,255,255,0.7)"}`,
                              background: isSelected ? "var(--accent)" : "rgba(16,19,24,0.55)",
                              color: isSelected ? "var(--accent-fg)" : "#fff",
                              display: "grid",
                              placeItems: "center",
                              cursor: "pointer",
                              padding: 0,
                            }}
                          >
                            {isSelected ? <Check size={12} strokeWidth={3} /> : null}
                          </button>
                          {isVideo && (
                            <span className="pill" style={{ position: "absolute", bottom: 6, right: 6, padding: "2px 6px", fontSize: 10, background: "rgba(16,19,24,0.75)", borderColor: "transparent", color: "#fff" }}>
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
      </div>

      {/* Fullscreen Preview Modal */}
      {preview && selectedPeer && (
        <div className="modal-backdrop" role="dialog" aria-modal="true" aria-label={preview.display_name} onClick={() => setPreview(undefined)}>
          <div className="modal-card" style={{ width: "min(760px, 100%)" }} onClick={e => e.stopPropagation()}>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12 }}>
              <div style={{ minWidth: 0 }}>
                <div style={{ fontWeight: 600, fontSize: 15, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  {preview.display_name}
                </div>
                <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                  {preview.album} · {formatBytes(preview.size_bytes)}
                  {preview.added_at_ms > 0 ? ` · ${new Date(preview.added_at_ms).toLocaleString()}` : ""}
                </div>
              </div>
              <div style={{ display: "flex", gap: 8 }}>
                <button type="button" className="btn btn-primary btn-sm" disabled={busy} onClick={() => void downloadItems([preview])}>
                  <Download size={14} /> Download original
                </button>
                <button type="button" className="btn-icon" aria-label="Close preview" onClick={() => setPreview(undefined)}>
                  <X size={18} />
                </button>
              </div>
            </div>
            <div style={{ background: "var(--sidebar)", borderRadius: "var(--radius-sm)", display: "grid", placeItems: "center", overflow: "hidden", maxHeight: "62vh" }}>
              {preview.thumbnail_jpeg_base64 ? (
                <img
                  alt={preview.display_name}
                  src={`data:image/jpeg;base64,${preview.thumbnail_jpeg_base64}`}
                  style={{ maxWidth: "100%", maxHeight: "62vh", objectFit: "contain" }}
                />
              ) : (
                <div style={{ padding: 48, color: "var(--text-muted)" }}>
                  Preview thumbnail unavailable. Download original to open full file.
                </div>
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
