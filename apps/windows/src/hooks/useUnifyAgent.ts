import { useEffect, useState } from "react";

export interface AgentStatus {
  peer_id_short: string;
  schema_version: number;
  module_count: number;
}

export interface PersistedNote {
  id: string;
  text: string;
  created_at_ms: number;
}

export interface TrustedPeer {
  peer_id: string;
  peer_id_short: string;
  name: string;
  device_type: string;
  grant_epoch: number;
}

export interface AuditEvent {
  module_id: string;
  action_code: string;
  outcome: string;
  created_at_ms: number;
}

interface TauriCoreApi {
  invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T>;
}

function getTauriInvoke(): TauriCoreApi["invoke"] | null {
  const win = window as unknown as {
    __TAURI_INTERNALS__?: { invoke?: TauriCoreApi["invoke"] };
  };
  return typeof win.__TAURI_INTERNALS__?.invoke === "function"
    ? win.__TAURI_INTERNALS__.invoke.bind(win.__TAURI_INTERNALS__)
    : null;
}

export function useUnifyAgent() {
  const [status, setStatus] = useState<AgentStatus | null>(null);
  const [peers, setPeers] = useState<TrustedPeer[]>([]);
  const [isTauri, setIsTauri] = useState(false);

  const refreshPeers = async () => {
    const invoke = getTauriInvoke();
    if (!invoke) return;
    try {
      const list = await invoke<TrustedPeer[]>("list_trusted_peers");
      setPeers(list);
    } catch {
      // Ignore transient query errors.
    }
  };

  useEffect(() => {
    const invoke = getTauriInvoke();
    if (!invoke) return;
    setIsTauri(true);
    invoke<AgentStatus>("get_agent_status")
      .then((res) => setStatus(res))
      .catch(() => setStatus(null));
    void refreshPeers();
  }, []);

  const saveNote = async (body: string): Promise<string | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<string>("save_inbox_note", { body });
  };

  const listNotes = async (): Promise<PersistedNote[] | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<PersistedNote[]>("list_inbox_notes");
  };

  const deleteNote = async (idHex: string): Promise<number | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<number>("delete_inbox_note", { idHex });
  };

  const checkHandoffUrl = async (url: string): Promise<boolean> => {
    const invoke = getTauriInvoke();
    if (!invoke) return /^https?:\/\//i.test(url.trim());
    return invoke<boolean>("check_handoff_url", { url });
  };

  const generatePairingInvite = async (bindAddr: string): Promise<string | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<string>("generate_pairing_invite", { bindAddr });
  };

  const revokePeer = async (peerIdHex: string): Promise<number | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    const epoch = await invoke<number>("revoke_peer", { peerIdHex });
    await refreshPeers();
    return epoch;
  };

  const getHostStatus = async (): Promise<{
    running: boolean;
    invite_file: string;
    invite_json: string | null;
  } | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke("get_host_status");
  };

  const startHostAgent = async (bindAddr = "0.0.0.0:42420"): Promise<string | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<string>("start_host_agent", { bindAddr });
  };

  const stopHostAgent = async (): Promise<string | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<string>("stop_host_agent");
  };

  const listAuditEvents = async (): Promise<AuditEvent[] | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<AuditEvent[]>("list_audit_events");
  };

  const runOneWaySync = async (
    srcDir: string,
    dstDir: string
  ): Promise<{ copied_files: number; skipped_unchanged: number; copied_bytes: number } | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke("run_one_way_sync", { srcDir, dstDir });
  };

  const getLocalHealth = async (): Promise<{
    available: boolean;
    battery_percent?: number;
    charging?: boolean;
  } | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke("get_local_health");
  };

  const readClipboardText = async (): Promise<string | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<string | null>("read_clipboard_text");
  };

  const applyClipboardText = async (text: string): Promise<boolean | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<boolean>("apply_clipboard_text", { text });
  };

  const sendMediaKey = async (
    command: "play_pause" | "next" | "prev" | "vol_up" | "vol_down" | "mute"
  ): Promise<boolean | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<boolean>("send_media_key", { command });
  };

  const openReceivedFolder = async (): Promise<string | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<string>("open_received_folder");
  };

  return {
    isTauri,
    status,
    peers,
    refreshPeers,
    saveNote,
    listNotes,
    deleteNote,
    checkHandoffUrl,
    generatePairingInvite,
    revokePeer,
    getHostStatus,
    startHostAgent,
    stopHostAgent,
    listAuditEvents,
    runOneWaySync,
    getLocalHealth,
    readClipboardText,
    applyClipboardText,
    sendMediaKey,
    openReceivedFolder,
  };
}
