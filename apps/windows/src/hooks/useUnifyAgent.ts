import { useEffect, useState } from "react";

export interface AgentStatus {
  peer_id_short: string;
  schema_version: number;
  module_count: number;
}

export interface PersistedNote {
  text: string;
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
  const [isTauri, setIsTauri] = useState(false);

  useEffect(() => {
    const invoke = getTauriInvoke();
    if (!invoke) return;
    setIsTauri(true);
    invoke<AgentStatus>("get_agent_status")
      .then((res) => setStatus(res))
      .catch(() => setStatus(null));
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

  const checkHandoffUrl = async (url: string): Promise<boolean> => {
    const invoke = getTauriInvoke();
    if (!invoke) return /^https?:\/\//i.test(url.trim());
    return invoke<boolean>("check_handoff_url", { url });
  };

  return { isTauri, status, saveNote, listNotes, checkHandoffUrl };
}
