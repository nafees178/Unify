import { useState } from "react";
import type { GalleryItem, GalleryPage, RuntimeTrustedPeer } from "../hooks/useUnifyAgent";

interface Props {
  peers: RuntimeTrustedPeer[];
  browse: (peerId: string, offset: number, search: string, album: string, mediaType: string) => Promise<GalleryPage>;
  download: (peerId: string, item: GalleryItem) => Promise<void>;
}

export function GalleryPanel({ peers, browse, download }: Props) {
  const [target, setTarget] = useState("");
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

  async function load(next = false) {
    if (!selectedPeer || busy) return;
    setBusy(true);
    setError("");
    setStatus("");
    if (!next || currentFilter !== loadedFilter) setSelected([]);
    setPreview(undefined);
    try {
      const response = await browse(target, next ? page?.next_offset ?? 0 : 0, search, album, mediaType);
      setPage(response);
      setLoadedFilter(currentFilter);
    } catch (failure) {
      setPage(undefined);
      setError(String(failure));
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
    } catch (failure) {
      setError(String(failure));
    } finally {
      setStatus(`${accepted} original download request${accepted === 1 ? "" : "s"} accepted. See Transfers for delivery progress.`);
      setBusy(false);
    }
  }

  return (
    <section className="card" aria-live="polite">
      <h2>Remote Gallery</h2>
      <p>Choose a connected device. On its Gallery screen, select the photos and videos you want to share with this computer.</p>
      <div style={{ display: "flex", gap: 8, flexWrap: "wrap", marginBottom: 14 }}>
        <select aria-label="Gallery device" value={target} disabled={busy} onChange={e => { setTarget(e.target.value); setPage(undefined); setPreview(undefined); setError(""); setStatus(""); setSelected([]); setAlbum(""); }}>
          <option value="">Select a device</option>
          {peers.map(peer => <option key={peer.peer_id} value={peer.peer_id}>{peer.name} · {peer.online ? "Online" : "Offline"}</option>)}
        </select>
        <input aria-label="Search gallery" placeholder="Search photos and videos" value={search} disabled={busy} onChange={e => setSearch(e.target.value)} maxLength={256} />
        <select aria-label="Media type" value={mediaType} disabled={busy} onChange={e => setMediaType(e.target.value)}>
          <option value="">All media</option><option value="image/">Photos</option><option value="video/">Videos</option>
        </select>
        <select aria-label="Album" value={album} disabled={busy} onChange={e => setAlbum(e.target.value)}>
          <option value="">All albums</option>{page?.albums.map(name => <option key={name} value={name}>{name}</option>)}
        </select>
        <button disabled={!selectedPeer || busy} onClick={() => void load()}>{busy ? "Loading…" : "Browse"}</button>
      </div>
      {error && <p role="alert">{error}</p>}
      {status && <p>{status}</p>}
      {page && selectedPeer && <>
        <p>{page.photos} photos · {page.videos} videos · {page.total} matching items</p>
        {page.items.length === 0 && <p>No matching items have been shared with this device.</p>}
        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(130px, 1fr))", gap: 12 }}>
          {page.items.map(item => <div key={item.item_id} className="card" style={{ overflow: "hidden", padding: 8 }}>
            <label><input type="checkbox" disabled={busy} checked={selected.some(entry => entry.item_id === item.item_id)} onChange={e => setSelected(items => e.target.checked ? [...items, item] : items.filter(entry => entry.item_id !== item.item_id))} /> Select</label>
            <button onClick={() => setPreview(item)} style={{ width: "100%", textAlign: "left", padding: 0 }}>
            {item.thumbnail_jpeg_base64 ? <img alt={item.display_name} src={`data:image/jpeg;base64,${item.thumbnail_jpeg_base64}`} style={{ width: "100%", aspectRatio: "4 / 3", objectFit: "cover", borderRadius: 6 }} /> : <div style={{ padding: 24, background: "var(--bg)" }}>{item.mime_type.startsWith("video/") ? "Video" : "Photo"}</div>}
            <div style={{ overflowWrap: "anywhere" }}>{item.display_name}</div>
            <small>{item.album} · {Math.round(item.size_bytes / 1024)} KB</small>
            </button>
          </div>)}
        </div>
        <div style={{ display: "flex", gap: 8, marginTop: 12 }}>
          <button disabled={busy} onClick={() => void load()}>First page</button>
          <button disabled={busy || !page.has_more || currentFilter !== loadedFilter} onClick={() => void load(true)}>Next page</button>
          <button disabled={busy || selected.length === 0} onClick={() => void downloadItems(selected)}>Download selected ({selected.length})</button>
        </div>
      </>}
      {preview && selectedPeer && <div className="card" style={{ marginTop: 16 }}>
        <button onClick={() => setPreview(undefined)}>Close preview</button>
        <button disabled={busy} onClick={() => void downloadItems([preview])}>Download original</button>
        <h3>{preview.display_name}</h3>
        {preview.thumbnail_jpeg_base64 && <img alt={preview.display_name} src={`data:image/jpeg;base64,${preview.thumbnail_jpeg_base64}`} style={{ maxWidth: "100%", maxHeight: 360 }} />}
        <p>{preview.mime_type} · {preview.size_bytes.toLocaleString()} bytes {preview.added_at_ms > 0 && ` · ${new Date(preview.added_at_ms).toLocaleDateString()}`}</p>
      </div>}
    </section>
  );
}
