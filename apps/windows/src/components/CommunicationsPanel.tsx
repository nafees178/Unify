import { useEffect, useState } from "react";
import { ChevronLeft, ChevronRight, MessageSquare, Phone, Search, Users } from "lucide-react";
import type { ContactPage, RuntimeTrustedPeer } from "../hooks/useUnifyAgent";
import { EmptyState, FriendlyErrorCard } from "./ui/Primitives";

interface Props {
  peers: RuntimeTrustedPeer[];
  browse: (peerId: string, offset: number, search: string) => Promise<ContactPage>;
  offer: (peerId: string, action: "dial" | "message", phoneNumber: string, body: string) => Promise<void>;
}

export function CommunicationsPanel({ peers, browse, offer }: Props) {
  const phones = peers.filter(peer => ["phone", "tablet", "android"].includes(peer.device_type));
  const [target, setTarget] = useState(() => phones.find(p => p.online)?.peer_id ?? phones[0]?.peer_id ?? "");
  const [tab, setTab] = useState<"contacts" | "calls" | "messages">("contacts");
  const [search, setSearch] = useState("");
  const [page, setPage] = useState<ContactPage>();
  const [phone, setPhone] = useState("");
  const [body, setBody] = useState("");
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("");
  const [error, setError] = useState("");
  const selected = phones.find(peer => peer.peer_id === target);
  const online = selected?.online === true;

  useEffect(() => {
    if (!online) { setPage(undefined); }
  }, [online, target]);

  async function load(offset = 0) {
    if (!online || busy) return;
    setBusy(true); setStatus(""); setError("");
    try { setPage(await browse(target, offset, search)); }
    catch (err) { setPage(undefined); setError(err instanceof Error ? err.message : String(err)); }
    finally { setBusy(false); }
  }

  async function send(action: "dial" | "message") {
    if (!online || busy || !phone.trim()) return;
    setBusy(true); setStatus(""); setError("");
    try {
      await offer(target, action, phone.trim(), action === "message" ? body : "");
      setStatus(`Offer sent to ${selected?.name}. Confirm on your phone to open ${action === "dial" ? "the dialer" : "Messages"}.`);
      if (action === "message") setBody("");
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <div className="card card-compact" style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
        <div className="segmented" role="tablist" aria-label="Communications view">
          <button type="button" role="tab" aria-selected={tab === "contacts"} className={tab === "contacts" ? "active" : ""} onClick={() => setTab("contacts")}>
            <Users size={13} style={{ verticalAlign: "-2px", marginRight: 5 }} />Contacts
          </button>
          <button type="button" role="tab" aria-selected={tab === "calls"} className={tab === "calls" ? "active" : ""} onClick={() => setTab("calls")}>
            <Phone size={13} style={{ verticalAlign: "-2px", marginRight: 5 }} />Calls
          </button>
          <button type="button" role="tab" aria-selected={tab === "messages"} className={tab === "messages" ? "active" : ""} onClick={() => setTab("messages")}>
            <MessageSquare size={13} style={{ verticalAlign: "-2px", marginRight: 5 }} />Messages
          </button>
        </div>
        <select
          className="select"
          aria-label="Source phone"
          value={target}
          disabled={busy}
          onChange={e => { setTarget(e.target.value); setStatus(""); setError(""); setPage(undefined); }}
        >
          <option value="">Select phone…</option>
          {phones.map(peer => (
            <option key={peer.peer_id} value={peer.peer_id}>{peer.name} · {peer.online ? "Online" : "Offline"}</option>
          ))}
        </select>
      </div>

      {error && <FriendlyErrorCard error={error} peerName={selected?.name} featureHint="Contacts & calls" />}
      {status && <div className="alert ok" role="status">{status}</div>}

      {tab === "contacts" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <div style={{ display: "flex", gap: 8 }}>
            <div className="topbar-search" style={{ flex: 1, width: "auto" }}>
              <Search size={14} />
              <input
                aria-label="Search contacts"
                placeholder="Search contacts by name or number…"
                value={search}
                maxLength={60}
                disabled={busy}
                onChange={e => setSearch(e.target.value)}
                onKeyDown={e => { if (e.key === "Enter") void load(0); }}
              />
            </div>
            <button type="button" className="btn btn-primary" disabled={!online || busy} onClick={() => void load(0)}>
              {busy ? "Loading…" : "Load contacts"}
            </button>
          </div>

          {!online ? (
            <EmptyState
              icon={<Users size={30} strokeWidth={1.5} />}
              title="No phone connected"
              description="Connect your Android phone to browse authorized contacts and send call or message offers."
            />
          ) : !page ? (
            <EmptyState
              icon={<Users size={30} strokeWidth={1.5} />}
              title={`Browse contacts from ${selected?.name}`}
              description="Requires contact access approval on your phone."
              action={<button type="button" className="btn btn-primary" disabled={busy} onClick={() => void load(0)}>Browse contacts</button>}
            />
          ) : page.entries.length === 0 ? (
            <EmptyState
              icon={<Users size={30} strokeWidth={1.5} />}
              title="No matching contacts"
              description="Try a different search term or check contact permissions on your phone."
            />
          ) : (
            <>
              <div className="list-stack">
                {page.entries.map((contact, idx) => (
                  <div key={`${contact.phone_number}-${idx}`} className="list-row">
                    <div className="row-icon">{contact.display_name.slice(0, 1).toUpperCase() || "?"}</div>
                    <div className="row-body">
                      <div className="row-title">{contact.display_name}</div>
                      <div className="row-subtitle">{contact.phone_number}</div>
                    </div>
                    <button type="button" className="btn btn-sm" onClick={() => { setPhone(contact.phone_number); setTab("calls"); }}>
                      <Phone size={13} /> Call
                    </button>
                    <button type="button" className="btn btn-sm" onClick={() => { setPhone(contact.phone_number); setTab("messages"); }}>
                      <MessageSquare size={13} /> Message
                    </button>
                  </div>
                ))}
              </div>
              <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
                <button type="button" className="btn btn-sm" disabled={busy} onClick={() => void load(0)}><ChevronLeft size={14} /> First</button>
                <button type="button" className="btn btn-sm" disabled={busy || !page.has_more} onClick={() => void load(page.next_offset)}>Next <ChevronRight size={14} /></button>
              </div>
            </>
          )}
        </div>
      )}

      {tab === "calls" && (
        <div className="card" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
          <div>
            <h3 className="section-heading">Place a call via your phone</h3>
            <p className="page-subtitle" style={{ fontSize: 13 }}>
              Opens the native dialer on {selected?.name ?? "your selected phone"} after your confirmation.
            </p>
          </div>
          <input
            className="input"
            type="tel"
            aria-label="Phone number"
            placeholder="+1 555 010 2000"
            value={phone}
            maxLength={64}
            disabled={busy || !online}
            onChange={e => setPhone(e.target.value)}
          />
          <div style={{ display: "flex", gap: 8 }}>
            <button type="button" className="btn btn-primary" disabled={!online || busy || !phone.trim()} onClick={() => void send("dial")}>
              <Phone size={14} /> Send dial offer
            </button>
          </div>
          <div className="alert">
            Cellular audio routing over PC speakers (Bluetooth HFP) is not yet available on Windows; calls stay on your phone.
          </div>
        </div>
      )}

      {tab === "messages" && (
        <div className="card" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
          <div>
            <h3 className="section-heading">Compose a message</h3>
            <p className="page-subtitle" style={{ fontSize: 13 }}>
              Draft here and confirm on {selected?.name ?? "your selected phone"} to open its Messages app.
            </p>
          </div>
          <input
            className="input"
            type="tel"
            aria-label="Recipient phone number"
            placeholder="Recipient phone number"
            value={phone}
            maxLength={64}
            disabled={busy || !online}
            onChange={e => setPhone(e.target.value)}
          />
          <textarea
            className="textarea"
            aria-label="Message draft"
            placeholder="Write a message…"
            value={body}
            maxLength={1000}
            disabled={busy || !online}
            onChange={e => setBody(e.target.value)}
          />
          <div style={{ display: "flex", gap: 8 }}>
            <button type="button" className="btn btn-primary" disabled={!online || busy || !phone.trim()} onClick={() => void send("message")}>
              <MessageSquare size={14} /> Send message offer
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
