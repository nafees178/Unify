import { useEffect, useState } from "react";
import type { ContactPage, RuntimeTrustedPeer } from "../hooks/useUnifyAgent";

interface Props {
  peers: RuntimeTrustedPeer[];
  browse: (peerId: string, offset: number, search: string) => Promise<ContactPage>;
  offer: (peerId: string, action: "dial" | "message", phoneNumber: string, body: string) => Promise<void>;
}

export function CommunicationsPanel({ peers, browse, offer }: Props) {
  const phones = peers.filter(peer => ["phone", "tablet", "android"].includes(peer.device_type));
  const [target, setTarget] = useState("");
  const [search, setSearch] = useState("");
  const [page, setPage] = useState<ContactPage>();
  const [phone, setPhone] = useState("");
  const [body, setBody] = useState("");
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("");
  const selected = phones.find(peer => peer.peer_id === target);
  const online = selected?.online === true;

  useEffect(() => {
    if (!online) { setPage(undefined); setPhone(""); setBody(""); }
  }, [online, target]);

  async function load(offset = 0) {
    if (!online || busy) return;
    setBusy(true); setStatus("");
    try { setPage(await browse(target, offset, search)); }
    catch (error) { setPage(undefined); setStatus(String(error)); }
    finally { setBusy(false); }
  }

  async function send(action: "dial" | "message") {
    if (!online || busy) return;
    setBusy(true); setStatus("");
    try {
      await offer(target, action, phone.trim(), action === "message" ? body : "");
      setStatus(`Request sent to ${selected?.name}. Confirm there to open ${action === "dial" ? "the dialer" : "the message composer"}.`);
    } catch (error) { setStatus(String(error)); }
    finally { setBusy(false); }
  }

  return <section className="card" aria-live="polite">
    <h2>Contacts, calls and messages</h2>
    <p>Choose a phone, then allow contact browsing and communication requests from its Unify Tools screen.</p>
    <select aria-label="Source phone" value={target} disabled={busy} onChange={event => { setTarget(event.target.value); setStatus(""); setPage(undefined); setPhone(""); setBody(""); }}>
      <option value="">Select a phone</option>
      {phones.map(peer => <option key={peer.peer_id} value={peer.peer_id}>{peer.name} · {peer.online ? "Online" : "Offline"}</option>)}
    </select>
    <div style={{ display: "flex", gap: 8, flexWrap: "wrap", margin: "16px 0" }}>
      <input aria-label="Search contacts" placeholder="Search contacts" value={search} maxLength={60} disabled={busy} onChange={event => { setSearch(event.target.value); setPage(undefined); }} />
      <button disabled={!online || busy} onClick={() => void load()}>Browse contacts</button>
    </div>
    {page && online && <>
      {page.entries.length === 0 && <p>No matching contacts.</p>}
      <div style={{ display: "grid", gap: 8 }}>
        {page.entries.map((contact, index) => <button key={`${contact.phone_number}-${index}`} disabled={busy} onClick={() => setPhone(contact.phone_number)} style={{ textAlign: "left" }}>
          <strong>{contact.display_name}</strong> · {contact.phone_number}
        </button>)}
      </div>
      <div style={{ display: "flex", gap: 8, margin: "12px 0" }}>
        <button disabled={busy} onClick={() => void load()}>First page</button>
        <button disabled={busy || !page.has_more} onClick={() => void load(page.next_offset)}>Next page</button>
        <button disabled={busy} onClick={() => { setPage(undefined); setPhone(""); }}>Clear contacts</button>
      </div>
    </>}
    <div style={{ display: "grid", gap: 8, marginTop: 16 }}>
      <label>Phone number <input value={phone} disabled={busy || !online} onChange={event => setPhone(event.target.value)} maxLength={64} type="tel" /></label>
      <label>Message draft <textarea value={body} disabled={busy || !online} maxLength={1000} onChange={event => setBody(event.target.value)} /></label>
      <div style={{ display: "flex", gap: 8 }}>
        <button disabled={!online || busy || !phone.trim()} onClick={() => void send("dial")}>Call</button>
        <button disabled={!online || busy || !phone.trim()} onClick={() => void send("message")}>Message</button>
      </div>
    </div>
    {busy && <p>Waiting for the phone…</p>}
    {status && <p role="status">{status}</p>}
    <p style={{ color: "var(--text-muted)" }}>Calls and SMS are placed using the phone's native apps after local confirmation. Cellular audio and SMS history require additional platform integrations.</p>
  </section>;
}
