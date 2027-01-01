import { useEffect, useState } from "react";

export interface ContactPage {
  entries: { display_name: string; phone_number: string }[];
  next_offset: number;
  has_more: boolean;
}

export interface GalleryItem {
  item_id: string;
  display_name: string;
  album: string;
  mime_type: string;
  size_bytes: number;
  added_at_ms: number;
  thumbnail_jpeg_base64: string;
}

export interface GalleryPage {
  items: GalleryItem[];
  total: number;
  next_offset: number;
  has_more: boolean;
  photos: number;
  videos: number;
  albums: string[];
}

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

export interface DiscoveredPeer {
  temp_id: string;
  display_name: string;
  device_type: string;
  host: string;
  port: number;
  last_seen_ms: number;
  protocol_major: number;
}

export interface PendingPairingView {
  request_id: string;
  direction: "Incoming" | "Outgoing";
  remote_peer_id: string;
  remote_name: string;
  remote_device_type: string;
  remote_addr: string;
  sas_code: string;
  expires_at_ms: number;
}

export interface RuntimeTrustedPeer {
  peer_id: string;
  short_id: string;
  name: string;
  device_type: string;
  online: boolean;
  last_endpoint: string | null;
  last_seen_ms: number | null;
  grant_epoch: number;
  allowed_native_actions: string[];
  health: { battery_percent: number | null; charging: boolean | null; storage_free_bytes: number | null; storage_total_bytes: number | null; sampled_at_ms: number; stale_after_ms: number } | null;
  rtt_ms: number | null;
  sync_destination: string | null;
}

export interface MediaSession {
  session_id: string;
  peer_id: string;
  direction: "viewer" | "source";
  state: "pending" | "active" | "stopped" | "failed";
  initiated_locally?: boolean;
  kind: string;
  codec: string;
  width: number;
  height: number;
  fps: number;
  bitrate_kbps: number;
  frames: number;
  dropped_frames: number;
  bytes_received: number;
  sample_rate_hz: number;
  channels: number;
  packet_ms: number;
  error?: string;
}

export interface RuntimeSnapshot {
  running: boolean;
  mode: "available" | "paused" | "offline";
  device_name: string;
  device_type: string;
  local_peer_id: string;
  local_short_id: string;
  local_port: number;
  discovered_peers: DiscoveredPeer[];
  pending_pairings: PendingPairingView[];
  media_sessions?: MediaSession[];
  transfers: { transfer_id: string; peer_name: string; direction: string; state: string; file_name: string; total_bytes: number; committed_bytes: number; updated_at_ms: number; saved_path: string | null }[];
  forwarded_notifications: { notification_id: string; from_peer: string; from_name: string; app_label: string; title: string; preview: string; posted_at_ms: number }[];
  pending_handoffs: { activity_id: string; from_peer: string; from_name: string; url: string; expires_at_ms: number }[];
  trusted_peers: RuntimeTrustedPeer[];
  connected_peer_ids: string[];
  clipboard_paused: boolean;
  last_error: string | null;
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
  const [runtimeState, setRuntimeState] = useState<RuntimeSnapshot | null>(null);
  const [peers, setPeers] = useState<TrustedPeer[]>([]);
  const [isTauri, setIsTauri] = useState(false);

  const refreshRuntime = async () => {
    const invoke = getTauriInvoke();
    if (!invoke) return;
    try {
      const snap = await invoke<RuntimeSnapshot>("get_runtime_state");
      setRuntimeState(snap);
    } catch {
      // Ignore transient query errors.
    }
  };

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
    let cancelled = false;
    let inFlight = false;
    const tick = async () => {
      if (cancelled || inFlight || document.hidden) return;
      inFlight = true;
      try {
        await Promise.allSettled([refreshRuntime(), refreshPeers()]);
      } finally {
        inFlight = false;
      }
    };
    const onVisibility = () => {
      if (!document.hidden) void tick();
    };
    document.addEventListener("visibilitychange", onVisibility);
    void tick();
    const timer = window.setInterval(() => void tick(), 2000);
    return () => {
      cancelled = true;
      document.removeEventListener("visibilitychange", onVisibility);
      window.clearInterval(timer);
    };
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
  ): Promise<{ copied_files: number; skipped_unchanged: number; copied_bytes: number; conflict_copies: number } | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke("run_one_way_sync", { srcDir, dstDir });
  };

  const chooseSyncFolder = async (destination: boolean): Promise<string | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    return invoke<string | null>("choose_sync_folder", { destination });
  };

  const choosePeerSyncDestination = async (peerIdHex: string) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    const result = await invoke<boolean>("choose_peer_sync_destination", { peerIdHex });
    await refreshRuntime();
    return result;
  };

  const clearPeerSyncDestination = async (peerIdHex: string) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    await invoke<void>("clear_peer_sync_destination", { peerIdHex });
    await refreshRuntime();
  };

  const syncFolderToPeer = async (peerIdHex: string, sourceDir: string) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    return invoke<{ copied_files: number; skipped_unchanged: number; copied_bytes: number; conflict_copies: number }>("sync_folder_to_peer", { peerIdHex, sourceDir });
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

  const getVirtualDisplayStatus = async (): Promise<{
    driver_pipe_present: boolean;
    pipe_path: string;
    status: string;
    displays: Array<{
      id: string;
      name: string;
      width: number;
      height: number;
      refresh_hz: number;
      x: number;
      y: number;
      primary: boolean;
      is_virtual: boolean;
    }>;
  } | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke("get_virtual_display_status");
  };

  const checkSystemComponents = async (): Promise<{
    components?: Array<{
      id: string;
      name: string;
      role: string;
      installed: boolean;
      ready: boolean;
      status: string;
      version: string | null;
      signature: string;
      compatibility: string;
      details: string;
      installable: boolean;
      removable: boolean;
    }>;
    virtual_display_driver: string;
    virtual_display_pipe: string;
    virtual_microphone: string;
    virtual_camera: string;
    virtual_gamepad: string;
    video_encoder?: string | null;
  } | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke("check_system_components");
  };

  const refreshSystemComponents = async () => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<ReturnType<typeof checkSystemComponents> extends Promise<infer T> ? T : never>("refresh_system_components");
  };

  const installSystemComponent = async (componentId: string): Promise<string> => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    return invoke<string>("install_system_component", { componentId });
  };

  const uninstallSystemComponent = async (componentId: string): Promise<string> => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    return invoke<string>("uninstall_system_component", { componentId });
  };

  const startExtendedDisplay = async (
    peerIdHex: string,
    width: number,
    height: number,
    fps: number,
    bitrateKbps: number,
    orientation: number,
  ) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    return invoke<{
      session_id: string;
      encoder: string;
      monitor: {
        id: string;
        device_name?: string;
        name: string;
        width: number;
        height: number;
        refresh_hz: number;
        x: number;
        y: number;
        primary: boolean;
        is_virtual: boolean;
      };
    }>("start_extended_display", { peerIdHex, width, height, fps, bitrateKbps, orientation });
  };

  const stopExtendedDisplay = async (sessionId?: string) => {
    const invoke = getTauriInvoke();
    if (!invoke) return;
    await invoke<void>("stop_extended_display", { sessionId: sessionId ?? null });
  };

  const getInputLeaseStatus = async () => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<{ active: boolean; expires_at_ms: number; left_held: boolean; right_held: boolean; pen_down: boolean }>("get_input_lease_status");
  };

  const grantInputLease = async (durationSeconds: number) => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<{ active: boolean; expires_at_ms: number; left_held: boolean; right_held: boolean; pen_down: boolean }>("grant_input_lease", { durationSeconds });
  };

  const revokeInputLease = async () => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<{ active: boolean; expires_at_ms: number; left_held: boolean; right_held: boolean; pen_down: boolean }>("revoke_input_lease");
  };

  const setStylusPressureCurve = async (curve: "soft" | "balanced" | "firm") => {
    const invoke = getTauriInvoke();
    if (!invoke) return curve;
    return invoke<string>("set_stylus_pressure_curve", { curve });
  };

  const sendInputToPeer = async (peerIdHex: string, action: string, dx: number, dy: number) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    await invoke<void>("send_input_to_peer", { peerIdHex, action, dx, dy });
  };

  const listPlugins = async () => {
    const invoke = getTauriInvoke();
    if (!invoke) return [];
    return invoke<Array<{
      id: string;
      name: string;
      version: string;
      description: string;
      author: string;
      permissions: string[];
      rejected_permissions: string[];
      enabled: boolean;
      manifest_path: string;
      valid: boolean;
      status: string;
    }>>("list_plugins");
  };

  const setPluginEnabled = async (pluginId: string, enabled: boolean) => {
    const invoke = getTauriInvoke();
    if (!invoke) return;
    await invoke<void>("set_plugin_enabled", { pluginId, enabled });
  };

  const getSecurityStatus = async () => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<{ dpapi_available: boolean; plugins_dir: string; tls_resumption_disabled: boolean }>("get_security_status");
  };

  const getAutomationState = async () => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<{
      proximity: { enabled: boolean; peer_id: string | null; debounce_seconds: number; cooldown_seconds: number; last_locked_ms: number | null; warning_active: boolean; status: string };
      rules: Array<{ id: string; name: string; trigger: string; action: string; enabled: boolean; cooldown_seconds: number; last_run_ms: number | null; run_count: number }>;
      history: Array<{ rule_id: string; rule_name: string; outcome: string; timestamp_ms: number }>;
    }>("get_automation_state");
  };

  const toggleAutomationRule = async (ruleId: string, enabled: boolean) => {
    const invoke = getTauriInvoke();
    if (!invoke) return;
    await invoke<void>("toggle_automation_rule", { ruleId, enabled });
  };

  const dryRunAutomationRule = async (ruleId: string) => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<{ rule_id: string; rule_name: string; outcome: string; timestamp_ms: number }>("dry_run_automation_rule", { ruleId });
  };

  const configureProximityLock = async (enabled: boolean, peerId: string | null, debounceSeconds: number, cooldownSeconds: number) => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<{ enabled: boolean; peer_id: string | null; debounce_seconds: number; cooldown_seconds: number; last_locked_ms: number | null; warning_active: boolean; status: string }>("configure_proximity_lock", { enabled, peerId, debounceSeconds, cooldownSeconds });
  };

  const getClipboardSequence = async (): Promise<number | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<number>("get_clipboard_sequence");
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

  const pickAndSendFiles = async (peerIdHex: string) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    return invoke<string>("pick_and_send_files", { peerIdHex });
  };
  const openReceivedFile = async (transferId: string, showFolder: boolean) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    await invoke<void>("open_received_file", { transferId, showFolder });
  };

  const openReceivedFolder = async (): Promise<string | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<string>("open_received_folder");
  };

  const setAvailability = async (mode: "available" | "paused" | "offline") => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    const res = await invoke<string>("set_availability", { mode });
    await refreshRuntime();
    return res;
  };

  const requestPairing = async (host: string, port: number) => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    const res = await invoke<PendingPairingView>("request_pairing", { host, port });
    await refreshRuntime();
    return res;
  };

  const acceptPairing = async (reqId: string) => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    const res = await invoke<string>("accept_pairing", { reqId });
    await refreshRuntime();
    return res;
  };

  const rejectPairing = async (reqId: string) => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    const res = await invoke<string>("reject_pairing", { reqId });
    await refreshRuntime();
    return res;
  };

  const sendNoteToPeer = async (peerIdHex: string, body: string) => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<string>("send_note_to_peer", { peerIdHex, body });
  };

  const sendClipToPeer = async (peerIdHex: string, text: string) => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<string>("send_clip_to_peer", { peerIdHex, text });
  };

  const publishHealth = async (peerIdHex: string) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    return invoke<string>("publish_health", { peerIdHex });
  };

  const requestWirelessMicrophone = async (peerIdHex: string) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    return invoke<string>("request_wireless_microphone", { peerIdHex });
  };

  const approveWindowsAudio = async (sessionId: string) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    return invoke<void>("approve_windows_audio", { sessionId });
  };

  const approveWindowsDisplay = async (
    sessionId: string,
    width: number,
    height: number,
    fps: number,
    bitrateKbps: number,
  ) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    return invoke<string>("approve_windows_display", { sessionId, width, height, fps, bitrateKbps });
  };

  const requestContinuityCamera = async (peerIdHex: string, width: number, height: number, fps: number, bitrateKbps: number) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    return invoke<string>("request_continuity_camera", { peerIdHex, width, height, fps, bitrateKbps });
  };

  const requestScreenMirror = async (peerIdHex: string, width: number, height: number, fps: number, bitrateKbps: number) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    return invoke<string>("request_screen_mirror", { peerIdHex, width, height, fps, bitrateKbps });
  };

  const takeScreenPackets = async (sessionId: string) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    return invoke<ArrayBuffer>("take_screen_packets", { sessionId });
  };

  const stopMediaSession = async (sessionId: string) => {
    const invoke = getTauriInvoke();
    if (invoke) await invoke<void>("stop_media_session", { sessionId });
  };

  const browseContacts = async (peerIdHex: string, offset: number, search: string) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    return invoke<ContactPage>("browse_contacts", { peerIdHex, offset, search });
  };

  const offerCommunication = async (peerIdHex: string, action: "dial" | "message", phoneNumber: string, body: string) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    return invoke<void>("offer_communication", { peerIdHex, action, phoneNumber, body });
  };

  const browseGallery = async (peerIdHex: string, offset: number, search: string, album: string, mediaType: string) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    return invoke<GalleryPage>("browse_gallery", { peerIdHex, offset, search, album, mediaType });
  };

  const downloadGalleryItem = async (peerIdHex: string, item: GalleryItem) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    await invoke<void>("download_gallery_item", { peerIdHex, item });
  };

  const sendMediaToPeer = async (peerIdHex: string, command: string) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    return invoke<string>("send_media_to_peer", { peerIdHex, command });
  };

  const sendHandoffToPeer = async (peerIdHex: string, url: string) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    return invoke<string>("send_handoff_to_peer", { peerIdHex, url });
  };
  const resolveHandoff = async (activityId: string, open: boolean) => {
    const invoke = getTauriInvoke();
    if (!invoke) throw new Error("Unify desktop runtime unavailable");
    await invoke<void>("resolve_handoff", { activityId, open });
    await refreshRuntime();
  };

  const setClipboardPaused = async (paused: boolean) => {
    const invoke = getTauriInvoke();
    if (!invoke) return;
    await invoke<void>("set_clipboard_paused", { paused });
    await refreshRuntime();
  };

  const setNativePermission = async (peerIdHex: string, feature: string, enabled: boolean) => {
    const invoke = getTauriInvoke();
    if (!invoke) return;
    await invoke<void>("set_native_permission", { peerIdHex, feature, enabled });
    await refreshRuntime();
  };

  const sendRingToPeer = async (peerIdHex: string, start: boolean) => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<string>("send_ring_to_peer", { peerIdHex, start });
  };

  const listLocalInterfaces = async (): Promise<string[]> => {
    const invoke = getTauriInvoke();
    if (!invoke) return [];
    return invoke<string[]>("list_local_interfaces");
  };

  const getConnectionDetails = async () => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<{
      device_name: string;
      runtime_running: boolean;
      local_ip: string | null;
      local_port: number;
      interfaces: Array<{ name: string; ip: string; kind: string; preferred: boolean }>;
      local_short_id: string;
      protocol_version: string;
      discovered_count: number;
      trusted_count: number;
      online_count: number;
      last_error: string | null;
    }>("get_connection_details");
  };

  const restartListener = async () => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<number>("restart_listener");
  };

  const diagnoseEndpoint = async (host: string, port: number) => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<{ reachable: boolean; status: string; detail: string; elapsed_ms: number }>("diagnose_endpoint", { host, port });
  };

  const getQrBootstrap = async (): Promise<string | null> => {
    const invoke = getTauriInvoke();
    if (!invoke) return null;
    return invoke<string>("get_qr_bootstrap");
  };

  return {
    isTauri,
    status,
    runtimeState,
    peers,
    refreshPeers,
    refreshRuntime,
    setAvailability,
    requestPairing,
    acceptPairing,
    rejectPairing,
    sendNoteToPeer,
    sendClipToPeer,
    sendRingToPeer,
    setNativePermission,
    setClipboardPaused,
    sendHandoffToPeer,
    publishHealth,
    requestWirelessMicrophone,
    approveWindowsAudio,
    approveWindowsDisplay,
    requestScreenMirror,
    requestContinuityCamera,
    takeScreenPackets,
    stopMediaSession,
    browseContacts,
    offerCommunication,
    browseGallery,
    downloadGalleryItem,
    sendMediaToPeer,
    resolveHandoff,
    listLocalInterfaces,
    getConnectionDetails,
    restartListener,
    diagnoseEndpoint,
    getQrBootstrap,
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
    chooseSyncFolder,
    choosePeerSyncDestination,
    clearPeerSyncDestination,
    syncFolderToPeer,
    getLocalHealth,
    getVirtualDisplayStatus,
    startExtendedDisplay,
    stopExtendedDisplay,
    checkSystemComponents,
    refreshSystemComponents,
    installSystemComponent,
    uninstallSystemComponent,
    getInputLeaseStatus,
    grantInputLease,
    revokeInputLease,
    setStylusPressureCurve,
    sendInputToPeer,
    getAutomationState,
    toggleAutomationRule,
    dryRunAutomationRule,
    configureProximityLock,
    listPlugins,
    setPluginEnabled,
    getSecurityStatus,
    getClipboardSequence,
    readClipboardText,
    applyClipboardText,
    sendMediaKey,
    openReceivedFolder,
    pickAndSendFiles,
    openReceivedFile,
  };
}
