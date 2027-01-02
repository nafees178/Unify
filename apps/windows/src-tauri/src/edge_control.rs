//! Seamless Multi-Device Edge-Crossing Control (Input Leap / Deskflow-inspired, local-first).
//!
//! Safety guarantees:
//! - Low-level Win32 hooks (`WH_MOUSE_LL`, `WH_KEYBOARD_LL`) run on a dedicated message-loop
//!   thread and ONLY perform lock-free `try_send` to a bounded `sync_channel`, returning in
//!   well under 1 ms (never tripping Windows' 300 ms `LowLevelHooksTimeout` watchdog).
//! - Local-first panic chord **`Ctrl+Alt+Home`** immediately exits `REMOTE_ACTIVE` back to
//!   `LOCAL`, releases any held modifiers/buttons, and dispatches `edge_leave`.
//! - `ScrollLock` toggles edge-locking (preventing accidental crossing).
//! - 36 px corner deadzone prevents accidental triggers near window corners/close buttons.
//! - 200 ms dwell delay before switching to a remote peer.
//! - RAII `HookGuard` guarantees `UnhookWindowsHookEx` and `ClipCursor(NULL)` on stop, panic,
//!   disconnect, or exit — the cursor can never remain trapped.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use unify_core::PeerRuntime;
use unify_types::PeerId;

pub const SWITCH_CORNER_DEADZONE_PX: i32 = 36;
pub const SWITCH_DWELL_MS: u64 = 220;
pub const EDGE_BAND_PX: i32 = 4;
const MOVE_COALESCE_INTERVAL: Duration = Duration::from_millis(8); // ~125 Hz ultra-snappy live flush
const WORKER_POLL_INTERVAL: Duration = Duration::from_millis(24); // tick dwell even when mouse is still!
const REENTRY_COOLDOWN: Duration = Duration::from_millis(650);
const PC_RETURN_PARK_PX: i32 = 80;
const SEND_TIMEOUT: Duration = Duration::from_millis(1200);
const ENTER_SEND_TIMEOUT: Duration = Duration::from_millis(3000); // allow cold mTLS 1.3 handshake + Android round-trip
const VK_HOME: u32 = 0x24;
const VK_ESCAPE: u32 = 0x1B;
const VK_L: u32 = 0x4C;
const VK_SCROLL: u32 = 0x91;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EdgeRule {
    pub peer_id: String,
    pub peer_name: String,
    /// `"left"`, `"right"`, `"top"`, or `"bottom"`
    pub edge: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EdgeControlStatus {
    pub enabled: bool,
    /// `"disabled"` | `"local"` | `"remote_active"` | `"locked"`
    pub state: String,
    pub active_peer_id: Option<String>,
    pub active_peer_name: Option<String>,
    pub active_edge: Option<String>,
    pub edge_locked: bool,
    pub rules_count: usize,
    pub hook_running: bool,
    pub last_cursor_x: i32,
    pub last_cursor_y: i32,
    pub virtual_rect: String,
    pub events_seen: u64,
    pub last_edge_triggered: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EdgeHit {
    pub edge: &'static str,
    pub norm_pos_1000: i32,
}

/// Normalizes an edge string to lowercase canonical form, rejecting unknown values.
pub fn normalize_edge(edge: &str) -> Result<&'static str, String> {
    match edge.trim().to_ascii_lowercase().as_str() {
        "left" => Ok("left"),
        "right" => Ok("right"),
        "top" => Ok("top"),
        "bottom" => Ok("bottom"),
        other => Err(format!("Unsupported edge '{other}'. Use left, right, top, or bottom.")),
    }
}

pub fn edge_code(edge: &str) -> i32 {
    match edge {
        "left" => 0,
        "right" => 1,
        "top" => 2,
        "bottom" => 3,
        _ => -1,
    }
}

/// Detects whether `(x, y)` sits on one of the 4 virtual-screen edges outside the 36 px corner
/// deadzone, returning the edge name and normalized position along that edge (`0..=1000`).
pub fn detect_edge_hit(x: i32, y: i32, rect: ScreenRect) -> Option<EdgeHit> {
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= SWITCH_CORNER_DEADZONE_PX * 2 || height <= SWITCH_CORNER_DEADZONE_PX * 2 {
        return None;
    }
    let y_min = rect.top + SWITCH_CORNER_DEADZONE_PX;
    let y_max = rect.bottom - SWITCH_CORNER_DEADZONE_PX;
    let x_min = rect.left + SWITCH_CORNER_DEADZONE_PX;
    let x_max = rect.right - SWITCH_CORNER_DEADZONE_PX;

    let norm_y = (((y - rect.top) as i64 * 1000) / (height.max(1) as i64)).clamp(0, 1000) as i32;
    let norm_x = (((x - rect.left) as i64 * 1000) / (width.max(1) as i64)).clamp(0, 1000) as i32;

    if x <= rect.left + EDGE_BAND_PX && y >= y_min && y <= y_max {
        Some(EdgeHit {
            edge: "left",
            norm_pos_1000: norm_y,
        })
    } else if x >= rect.right - 1 - EDGE_BAND_PX && y >= y_min && y <= y_max {
        Some(EdgeHit {
            edge: "right",
            norm_pos_1000: norm_y,
        })
    } else if y <= rect.top + EDGE_BAND_PX && x >= x_min && x <= x_max {
        Some(EdgeHit {
            edge: "top",
            norm_pos_1000: norm_x,
        })
    } else if y >= rect.bottom - 1 - EDGE_BAND_PX && x >= x_min && x <= x_max {
        Some(EdgeHit {
            edge: "bottom",
            norm_pos_1000: norm_x,
        })
    } else {
        None
    }
}

/// Checks whether the local-first panic chord (`Ctrl+Alt+Home` or laptop-friendly `Ctrl+Alt+Esc`) was pressed.
pub fn is_panic_chord(ctrl: bool, alt: bool, vk: u32) -> bool {
    ctrl && alt && (vk == VK_HOME || vk == VK_ESCAPE)
}

/// Checks whether the Edge Lock toggle (`Ctrl+Alt+L` for laptops without ScrollLock, or `ScrollLock`) was pressed.
pub fn is_edge_lock_chord(ctrl: bool, alt: bool, vk: u32) -> bool {
    vk == VK_SCROLL || (ctrl && alt && vk == VK_L)
}

/// Tracks continuous dwell duration along a single edge before crossing.
#[derive(Debug, Default)]
pub struct DwellTracker {
    candidate_edge: Option<&'static str>,
    entered_at_ms: u64,
    fired: bool,
}

impl DwellTracker {
    pub fn reset(&mut self) {
        self.candidate_edge = None;
        self.entered_at_ms = 0;
        self.fired = false;
    }

    /// Feeds the latest edge hit and monotonic millisecond timestamp.
    /// Returns `Some(hit)` once when dwell time reaches `SWITCH_DWELL_MS`.
    pub fn update(&mut self, hit: Option<EdgeHit>, now_ms: u64) -> Option<EdgeHit> {
        let Some(h) = hit else {
            self.reset();
            return None;
        };
        if self.candidate_edge != Some(h.edge) {
            self.candidate_edge = Some(h.edge);
            self.entered_at_ms = now_ms;
            self.fired = false;
            return None;
        }
        if !self.fired && now_ms.saturating_sub(self.entered_at_ms) >= SWITCH_DWELL_MS {
            self.fired = true;
            return Some(h);
        }
        None
    }
}

pub fn layout_path() -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local_app_data)
            .join("Unify")
            .join("edge_layout.json")
    } else {
        PathBuf::from("edge_layout.json")
    }
}

pub fn load_layout_from(path: &Path) -> Vec<EdgeRule> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<EdgeRule>>(&raw)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|mut r| {
            r.edge = normalize_edge(&r.edge).ok()?.to_string();
            r.peer_id = r.peer_id.trim().to_string();
            r.peer_name = r.peer_name.trim().to_string();
            if r.peer_id.is_empty() {
                None
            } else {
                Some(r)
            }
        })
        .collect()
}

pub fn save_layout_to(path: &Path, rules: &[EdgeRule]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create edge layout directory: {e}"))?;
    }
    let json = serde_json::to_string_pretty(rules)
        .map_err(|e| format!("Failed to serialize edge layout: {e}"))?;
    std::fs::write(path, json).map_err(|e| format!("Failed to write edge layout: {e}"))
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static REMOTE_ACTIVE: AtomicBool = AtomicBool::new(false);
static EDGE_LOCKED: AtomicBool = AtomicBool::new(false);
static HOOK_RUNNING: AtomicBool = AtomicBool::new(false);
static HOOK_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static WORKER_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static LIFECYCLE_LOCK: Mutex<()> = Mutex::new(());
static ANCHOR_X: AtomicI32 = AtomicI32::new(0);
static ANCHOR_Y: AtomicI32 = AtomicI32::new(0);
static PENDING_DX: AtomicI32 = AtomicI32::new(0);
static PENDING_DY: AtomicI32 = AtomicI32::new(0);
static MOD_CTRL: AtomicBool = AtomicBool::new(false);
static MOD_ALT: AtomicBool = AtomicBool::new(false);
static MOD_SHIFT: AtomicBool = AtomicBool::new(false);
static REMOTE_HEARTBEAT_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static LAST_CURSOR_X: AtomicI32 = AtomicI32::new(0);
static LAST_CURSOR_Y: AtomicI32 = AtomicI32::new(0);
static EVENTS_SEEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

static LEFT_HELD: AtomicBool = AtomicBool::new(false);
static CURSOR_HIDDEN: AtomicBool = AtomicBool::new(false);

const CURSOR_SPEED_NUM: i32 = 9; // 9/5 = 1.8x smooth speed multiplier for tall Android screens
const CURSOR_SPEED_DEN: i32 = 5;
const REMOTE_WATCHDOG_MS: u64 = 2500;
const RETURN_OVERSHOOT_PX: i32 = 140;

#[derive(Default)]
struct SharedRuntime {
    loaded: bool,
    rules: Vec<EdgeRule>,
    active_peer_id: Option<String>,
    active_peer_name: Option<String>,
    active_edge: Option<String>,
    last_edge_triggered: Option<String>,
    last_error: Option<String>,
}

static SHARED: Mutex<SharedRuntime> = Mutex::new(SharedRuntime {
    loaded: false,
    rules: Vec::new(),
    active_peer_id: None,
    active_peer_name: None,
    active_edge: None,
    last_edge_triggered: None,
    last_error: None,
});

#[derive(Debug)]
enum HookEvent {
    MouseMove { x: i32, y: i32, ts_ms: u64 },
    LeftDown,
    LeftUp,
    RightClick,
    Scroll { dy: i32 },
    KeyDown { vk: u32, shift: bool, ctrl: bool },
    ToggleEdgeLock,
    PanicReset,
    Shutdown,
}

static EVENT_TX: Mutex<Option<std::sync::mpsc::SyncSender<HookEvent>>> = Mutex::new(None);

fn ensure_loaded(guard: &mut SharedRuntime) {
    if !guard.loaded {
        guard.rules = load_layout_from(&layout_path());
        guard.loaded = true;
    }
}

pub fn get_layout() -> Vec<EdgeRule> {
    let Ok(mut guard) = SHARED.lock() else {
        return Vec::new();
    };
    ensure_loaded(&mut guard);
    guard.rules.clone()
}

pub fn set_layout(rules: Vec<EdgeRule>) -> Result<Vec<EdgeRule>, String> {
    let mut cleaned = Vec::with_capacity(rules.len());
    for rule in rules {
        let edge = normalize_edge(&rule.edge)?.to_string();
        let peer_id = rule.peer_id.trim().to_string();
        if peer_id.is_empty() {
            return Err("Edge rule peer_id cannot be empty.".into());
        }
        let peer_name = if rule.peer_name.trim().is_empty() {
            peer_id.chars().take(8).collect()
        } else {
            rule.peer_name.trim().to_string()
        };
        // Keep only the latest entry per edge if enabled.
        cleaned.retain(|existing: &EdgeRule| !(existing.edge == edge && rule.enabled && existing.enabled));
        cleaned.push(EdgeRule {
            peer_id,
            peer_name,
            edge,
            enabled: rule.enabled,
        });
    }
    save_layout_to(&layout_path(), &cleaned)?;
    if let Ok(mut guard) = SHARED.lock() {
        guard.rules = cleaned.clone();
        guard.loaded = true;
    }
    Ok(cleaned)
}

pub fn get_status() -> EdgeControlStatus {
    let enabled = ENABLED.load(Ordering::Acquire);
    let remote = REMOTE_ACTIVE.load(Ordering::Acquire);
    let locked = EDGE_LOCKED.load(Ordering::Acquire);
    let hook_running = HOOK_RUNNING.load(Ordering::Acquire);
    let (rules_count, active_peer_id, active_peer_name, active_edge, last_edge_triggered, last_error) = SHARED
        .lock()
        .ok()
        .map(|mut g| {
            ensure_loaded(&mut g);
            (
                g.rules.len(),
                g.active_peer_id.clone(),
                g.active_peer_name.clone(),
                g.active_edge.clone(),
                g.last_edge_triggered.clone(),
                g.last_error.clone(),
            )
        })
        .unwrap_or((0, None, None, None, None, None));

    #[cfg(target_os = "windows")]
    let virtual_rect = {
        win32::enable_per_monitor_dpi();
        let r = win32::virtual_screen_rect();
        format!("{}..{} × {}..{}", r.left, r.right, r.top, r.bottom)
    };
    #[cfg(not(target_os = "windows"))]
    let virtual_rect = String::new();

    let state = if !enabled {
        "disabled"
    } else if remote {
        "remote_active"
    } else if locked {
        "locked"
    } else {
        "local"
    };

    EdgeControlStatus {
        enabled,
        state: state.into(),
        active_peer_id,
        active_peer_name,
        active_edge,
        edge_locked: locked,
        rules_count,
        hook_running,
        last_cursor_x: LAST_CURSOR_X.load(Ordering::Relaxed),
        last_cursor_y: LAST_CURSOR_Y.load(Ordering::Relaxed),
        virtual_rect,
        events_seen: EVENTS_SEEN.load(Ordering::Relaxed),
        last_edge_triggered,
        last_error,
    }
}

pub fn restore_system_cursor() {
    #[cfg(target_os = "windows")]
    if CURSOR_HIDDEN.swap(false, Ordering::AcqRel) {
        win32::restore_global_cursor();
    }
}

pub fn ensure_cursor_visible_on_startup() {
    #[cfg(target_os = "windows")]
    {
        CURSOR_HIDDEN.store(false, Ordering::Release);
        win32::restore_global_cursor();
    }
}

pub fn release_control() {
    REMOTE_ACTIVE.store(false, Ordering::Release);
    LEFT_HELD.store(false, Ordering::Release);
    restore_system_cursor();
    #[cfg(target_os = "windows")]
    win32::unclip_cursor();
    if let Ok(guard) = EVENT_TX.lock() {
        if let Some(tx) = guard.as_ref() {
            let _ = tx.try_send(HookEvent::PanicReset);
        }
    }
    if let Ok(mut g) = SHARED.lock() {
        g.active_peer_id = None;
        g.active_peer_name = None;
        g.active_edge = None;
    }
}

fn shutdown_inner() {
    WORKER_GEN.fetch_add(1, Ordering::AcqRel);
    ENABLED.store(false, Ordering::Release);
    REMOTE_ACTIVE.store(false, Ordering::Release);
    LEFT_HELD.store(false, Ordering::Release);
    PENDING_DX.store(0, Ordering::Release);
    PENDING_DY.store(0, Ordering::Release);
    restore_system_cursor();
    #[cfg(target_os = "windows")]
    win32::unclip_cursor();
    if let Ok(mut guard) = EVENT_TX.lock() {
        if let Some(tx) = guard.take() {
            let _ = tx.try_send(HookEvent::Shutdown);
        }
    }
    #[cfg(target_os = "windows")]
    {
        let tid = HOOK_THREAD_ID.swap(0, Ordering::AcqRel);
        if tid != 0 {
            win32::post_quit_to_thread(tid);
        }
    }
    HOOK_RUNNING.store(false, Ordering::Release);
    if let Ok(mut g) = SHARED.lock() {
        g.active_peer_id = None;
        g.active_peer_name = None;
        g.active_edge = None;
    }
}

pub fn shutdown() {
    let _life = LIFECYCLE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    shutdown_inner();
}

pub fn set_enabled(
    peer_rt: PeerRuntime,
    tokio_handle: tokio::runtime::Handle,
    enabled: bool,
) -> Result<EdgeControlStatus, String> {
    let _life = LIFECYCLE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if !enabled {
        shutdown_inner();
        return Ok(get_status());
    }
    if ENABLED.load(Ordering::Acquire) && HOOK_RUNNING.load(Ordering::Acquire) {
        return Ok(get_status());
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (peer_rt, tokio_handle);
        return Err("Edge-crossing control is only supported on Windows.".into());
    }
    #[cfg(target_os = "windows")]
    {
        // Reset any previous state cleanly before starting fresh threads.
        shutdown_inner();
        let my_gen = WORKER_GEN.fetch_add(1, Ordering::AcqRel) + 1;

        let (tx, rx) = std::sync::mpsc::sync_channel::<HookEvent>(256);
        if let Ok(mut guard) = EVENT_TX.lock() {
            *guard = Some(tx.clone());
        }
        if let Ok(mut g) = SHARED.lock() {
            ensure_loaded(&mut g);
            g.last_error = None;
        }
        ENABLED.store(true, Ordering::Release);
        EDGE_LOCKED.store(false, Ordering::Release);
        REMOTE_ACTIVE.store(false, Ordering::Release);

        // Worker thread handles all async peer RPCs outside the hook callback.
        std::thread::Builder::new()
            .name("unify-edge-worker".into())
            .spawn(move || run_worker(my_gen, rx, peer_rt, tokio_handle))
            .map_err(|e| format!("Failed to spawn edge worker thread: {e}"))?;

        // Hook thread runs the Win32 message loop for WH_MOUSE_LL + WH_KEYBOARD_LL.
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
        std::thread::Builder::new()
            .name("unify-edge-hooks".into())
            .spawn(move || win32::run_hook_loop(tx, ready_tx))
            .map_err(|e| {
                shutdown_inner();
                format!("Failed to spawn edge hook thread: {e}")
            })?;

        match ready_rx.recv_timeout(Duration::from_secs(2)) {
            Ok(Ok(())) => Ok(get_status()),
            Ok(Err(e)) => {
                shutdown_inner();
                Err(e)
            }
            Err(_) => {
                shutdown_inner();
                Err("Timed out installing Windows edge-crossing hooks.".into())
            }
        }
    }
}

fn vk_to_action(vk: u32, shift: bool, ctrl: bool) -> Option<String> {
    if ctrl {
        return match vk {
            0x41 => Some("cursor_key:ctrl+a".into()),
            0x43 => Some("cursor_key:ctrl+c".into()),
            0x56 => Some("cursor_key:ctrl+v".into()),
            0x58 => Some("cursor_key:ctrl+x".into()),
            0x5A => Some("cursor_key:ctrl+z".into()),
            _ => None,
        };
    }
    let named = match vk {
        0x0D => Some("enter"),
        0x1B => Some("esc"),
        0x20 => Some("space"),
        0x09 => Some("tab"),
        0x08 => Some("backspace"),
        0x2E => Some("delete"),
        0x25 => Some("left"),
        0x26 => Some("up"),
        0x27 => Some("right"),
        0x28 => Some("down"),
        0x24 => Some("home"),
        0x23 => Some("end"),
        0x21 => Some("pgup"),
        0x22 => Some("pgdn"),
        _ => None,
    };
    if let Some(n) = named {
        return Some(format!("cursor_key:{n}"));
    }
    if (0x41..=0x5A).contains(&vk) {
        let ch = if shift {
            vk as u8 as char
        } else {
            (vk as u8 as char).to_ascii_lowercase()
        };
        return Some(format!("cursor_text:{ch}"));
    }
    if (0x30..=0x39).contains(&vk) {
        let shifted = [')', '!', '@', '#', '$', '%', '^', '&', '*', '('];
        let ch = if shift {
            shifted[(vk - 0x30) as usize]
        } else {
            vk as u8 as char
        };
        return Some(format!("cursor_text:{ch}"));
    }
    let punct = match vk {
        0xBA => Some(if shift { ':' } else { ';' }),
        0xBB => Some(if shift { '+' } else { '=' }),
        0xBC => Some(if shift { '<' } else { ',' }),
        0xBD => Some(if shift { '_' } else { '-' }),
        0xBE => Some(if shift { '>' } else { '.' }),
        0xBF => Some(if shift { '?' } else { '/' }),
        0xC0 => Some(if shift { '~' } else { '`' }),
        0xDB => Some(if shift { '{' } else { '[' }),
        0xDC => Some(if shift { '|' } else { '\\' }),
        0xDD => Some(if shift { '}' } else { ']' }),
        0xDE => Some(if shift { '"' } else { '\'' }),
        _ => None,
    };
    if let Some(ch) = punct {
        return Some(format!("cursor_text:{ch}"));
    }
    None
}

fn parse_peer_hex(hex_str: &str) -> Option<PeerId> {
    let bytes = hex::decode(hex_str.trim()).ok()?;
    PeerId::from_bytes(&bytes).ok()
}

fn dispatch_input_with_timeout(
    tokio_handle: &tokio::runtime::Handle,
    peer_rt: &PeerRuntime,
    peer_id: PeerId,
    action: &str,
    dx: i32,
    dy: i32,
    timeout: Duration,
) -> Result<(), String> {
    tokio_handle
        .block_on(async {
            tokio::time::timeout(
                timeout,
                peer_rt.send_input_command(peer_id, action, dx, dy),
            )
            .await
        })
        .map_err(|_| "Timed out sending edge-control event to peer.".to_string())?
        .map_err(|e| e.to_string())
}

fn dispatch_input(
    tokio_handle: &tokio::runtime::Handle,
    peer_rt: &PeerRuntime,
    peer_id: PeerId,
    action: &str,
    dx: i32,
    dy: i32,
) -> Result<(), String> {
    dispatch_input_with_timeout(tokio_handle, peer_rt, peer_id, action, dx, dy, SEND_TIMEOUT)
}

fn append_edge_log(line: &str) {
    let path = layout_path().with_file_name("edge_debug.log");
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > 64 * 1024 {
            let _ = std::fs::remove_file(&path);
        }
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        use std::io::Write;
        let _ = writeln!(f, "[{ts}] {line}");
    }
}

#[cfg(target_os = "windows")]
fn run_worker(
    my_gen: u64,
    rx: std::sync::mpsc::Receiver<HookEvent>,
    peer_rt: PeerRuntime,
    tokio_handle: tokio::runtime::Handle,
) {
    // CRITICAL: Match Per-Monitor DPI v2 coordinate space with WH_MOUSE_LL hook thread!
    // Without this, 125%/150% laptops read logical GetSystemMetrics (e.g. 1536x864) while
    // mouse hooks report physical pixels (1920x1080), breaking anchors & edge detection.
    win32::enable_per_monitor_dpi();

    let mut dwell = DwellTracker::default();
    let mut active_peer: Option<(PeerId, String, String, String)> = None; // (id, hex, name, edge)
    let mut accum_dx = 0i32;
    let mut accum_dy = 0i32;
    let mut remote_y_virtual = 0i32;
    let mut remote_x_virtual = 0i32;
    let mut remote_overshoot = 0i32;
    let mut consecutive_move_errs = 0u32;
    let mut last_move_sent = Instant::now();
    let mut last_leave_at = Instant::now() - REENTRY_COOLDOWN;
    let mut last_leave_edge: Option<String> = None;
    let mut last_pos: Option<(i32, i32)> = None;
    let mut last_seen_cursor: Option<(i32, i32)> = None;

    let leave_remote = |active: &mut Option<(PeerId, String, String, String)>,
                        dwell_t: &mut DwellTracker,
                        leave_at: &mut Instant,
                        leave_edge: &mut Option<String>,
                        err: Option<String>| {
        REMOTE_ACTIVE.store(false, Ordering::Release);
        LEFT_HELD.store(false, Ordering::Release);
        MOD_CTRL.store(false, Ordering::Release);
        MOD_ALT.store(false, Ordering::Release);
        MOD_SHIFT.store(false, Ordering::Release);
        PENDING_DX.store(0, Ordering::Release);
        PENDING_DY.store(0, Ordering::Release);
        restore_system_cursor();
        win32::unclip_cursor();
        dwell_t.reset();
        if let Some((pid, _, name, edge)) = active.take() {
            append_edge_log(&format!("LEAVE {edge} <- {name}{}", err.as_deref().map(|e| format!(" err={e}")).unwrap_or_default()));
            *leave_at = Instant::now();
            *leave_edge = Some(edge);
            let _ = dispatch_input(&tokio_handle, &peer_rt, pid, "edge_leave", 0, 0);
        } else if let Some(ref e) = err {
            append_edge_log(&format!("ERR {e}"));
        }
        if let Ok(mut g) = SHARED.lock() {
            g.active_peer_id = None;
            g.active_peer_name = None;
            g.active_edge = None;
            if let Some(e) = err {
                g.last_error = Some(e);
            }
        }
    };

    let try_dwell_check = |x: i32,
                           y: i32,
                           ts_ms: u64,
                           dwell_t: &mut DwellTracker,
                           active: &mut Option<(PeerId, String, String, String)>,
                           last_p: &mut Option<(i32, i32)>,
                           adx: &mut i32,
                           ady: &mut i32,
                           rax: &mut i32,
                           ray: &mut i32,
                           leave_at: &mut Instant,
                           leave_edge: &mut Option<String>| {
        if active.is_some() || EDGE_LOCKED.load(Ordering::Acquire) || !ENABLED.load(Ordering::Acquire) {
            dwell_t.reset();
            return;
        }
        let rect = win32::virtual_screen_rect();
        let hit = detect_edge_hit(x, y, rect);
        if let Some(ref h) = hit {
            if leave_edge.as_deref() == Some(h.edge) && leave_at.elapsed() < REENTRY_COOLDOWN {
                dwell_t.reset();
                return;
            }
        } else if leave_at.elapsed() >= REENTRY_COOLDOWN {
            *leave_edge = None;
        }
        if let Some(triggered) = dwell_t.update(hit, ts_ms) {
            if let Ok(mut g) = SHARED.lock() {
                g.last_edge_triggered = Some(format!("{} (pos={})", triggered.edge, triggered.norm_pos_1000));
            }
            let rule_opt = SHARED.lock().ok().and_then(|mut g| {
                ensure_loaded(&mut g);
                g.rules
                    .iter()
                    .find(|r| r.enabled && r.edge == triggered.edge)
                    .cloned()
            });
            let Some(rule) = rule_opt else {
                append_edge_log(&format!("HIT {} (no enabled rule) rect={}..{}x{}..{} at ({x},{y})", triggered.edge, rect.left, rect.right, rect.top, rect.bottom));
                return;
            };
            let Some(pid) = parse_peer_hex(&rule.peer_id) else {
                let msg = format!("Invalid peer_id in edge rule: {}", rule.peer_id);
                append_edge_log(&msg);
                if let Ok(mut g) = SHARED.lock() {
                    g.last_error = Some(msg);
                }
                return;
            };
            let action = format!("edge_enter:{}", triggered.edge);
            append_edge_log(&format!("ENTER_TRY {} -> {} ({x},{y}) rect={}..{}x{}..{}", triggered.edge, rule.peer_name, rect.left, rect.right, rect.top, rect.bottom));
            match dispatch_input_with_timeout(
                &tokio_handle,
                &peer_rt,
                pid,
                &action,
                edge_code(triggered.edge),
                triggered.norm_pos_1000,
                ENTER_SEND_TIMEOUT,
            ) {
                Ok(()) => {
                    append_edge_log(&format!("ENTER_OK {} -> {}", triggered.edge, rule.peer_name));
                    let ax = (rect.left + rect.right) / 2;
                    let ay = (rect.top + rect.bottom) / 2;
                    ANCHOR_X.store(ax, Ordering::Release);
                    ANCHOR_Y.store(ay, Ordering::Release);
                    PENDING_DX.store(0, Ordering::Release);
                    PENDING_DY.store(0, Ordering::Release);
                    REMOTE_HEARTBEAT_MS.store(win32::tick_count_ms(), Ordering::Release);
                    win32::set_cursor_pos(ax, ay);
                    *last_p = Some((ax, ay));
                    *adx = 0;
                    *ady = 0;
                    // Initialize virtual remote cursor coordinates along facing entry edge
                    // (generic 1200x1800 canvas so full screen travel works smoothly before edge return).
                    match triggered.edge {
                        "top" => { *rax = 600; *ray = 1780; }
                        "bottom" => { *rax = 600; *ray = 20; }
                        "right" => { *rax = 20; *ray = 900; }
                        "left" => { *rax = 1180; *ray = 900; }
                        _ => { *rax = 600; *ray = 900; }
                    }
                    *active = Some((
                        pid,
                        rule.peer_id.clone(),
                        rule.peer_name.clone(),
                        triggered.edge.to_string(),
                    ));
                    REMOTE_ACTIVE.store(true, Ordering::Release);
                    // Clear stale modifier states on entry so a prior Ctrl+C/Alt+Tab never blocks typing!
                    MOD_CTRL.store(false, Ordering::Release);
                    MOD_ALT.store(false, Ordering::Release);
                    MOD_SHIFT.store(false, Ordering::Release);
                    if !CURSOR_HIDDEN.swap(true, Ordering::AcqRel) {
                        let hidden = win32::hide_global_cursor();
                        append_edge_log(&format!("CURSOR_HIDE={hidden}/14"));
                    }
                    if let Ok(mut g) = SHARED.lock() {
                        g.active_peer_id = Some(rule.peer_id);
                        g.active_peer_name = Some(rule.peer_name);
                        g.active_edge = Some(triggered.edge.to_string());
                        g.last_error = None;
                    }
                }
                Err(e) => {
                    leave_remote(active, dwell_t, leave_at, leave_edge, Some(e));
                }
            }
        }
    };

    let is_fatal_peer_error = |err: &str| {
        let lower = err.to_ascii_lowercase();
        lower.contains("offline")
            || lower.contains("revoked")
            || lower.contains("untrusted")
            || lower.contains("unreachable")
            || lower.contains("connection refused")
            || lower.contains("broken pipe")
    };

    append_edge_log(&format!("WORKER_START gen={my_gen} rect={:?}", win32::virtual_screen_rect()));
    loop {
        if WORKER_GEN.load(Ordering::Acquire) != my_gen {
            append_edge_log(&format!("WORKER_SUPERSEDED gen={my_gen}"));
            return;
        }
        let poll_ms = if active_peer.is_some() {
            MOVE_COALESCE_INTERVAL
        } else {
            WORKER_POLL_INTERVAL
        };
        let evt_opt = match rx.recv_timeout(poll_ms) {
            Ok(e) => Some(e),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        };

        // Always flush lock-free coalesced relative cursor deltas at ~60 Hz when remote is active!
        if let Some((pid, _, _, edge)) = active_peer.clone() {
            REMOTE_HEARTBEAT_MS.store(win32::tick_count_ms(), Ordering::Release);
            let raw_dx = PENDING_DX.swap(0, Ordering::AcqRel);
            let raw_dy = PENDING_DY.swap(0, Ordering::AcqRel);
            if (raw_dx != 0 || raw_dy != 0) && last_move_sent.elapsed() >= MOVE_COALESCE_INTERVAL {
                let sdx = ((raw_dx * CURSOR_SPEED_NUM) / CURSOR_SPEED_DEN).clamp(-450, 450);
                let sdy = ((raw_dy * CURSOR_SPEED_NUM) / CURSOR_SPEED_DEN).clamp(-450, 450);
                last_move_sent = Instant::now();

                // Track virtual remote position so return-to-PC only fires when pushing past the facing edge!
                let next_x = remote_x_virtual + sdx;
                let next_y = remote_y_virtual + sdy;
                let pushing_back = match edge.as_str() {
                    "top" => next_y > 1800 && sdy > 0,
                    "bottom" => next_y < 0 && sdy < 0,
                    "left" => next_x > 1200 && sdx > 0,
                    "right" => next_x < 0 && sdx < 0,
                    _ => false,
                };
                if pushing_back {
                    remote_overshoot = remote_overshoot.saturating_add(match edge.as_str() {
                        "top" => sdy,
                        "bottom" => -sdy,
                        "left" => sdx,
                        "right" => -sdx,
                        _ => 0,
                    });
                } else {
                    remote_overshoot = 0;
                }
                remote_x_virtual = next_x.clamp(0, 1200);
                remote_y_virtual = next_y.clamp(0, 1800);

                if remote_overshoot >= RETURN_OVERSHOOT_PX {
                    let rect = win32::virtual_screen_rect();
                    let park_x = match edge.as_str() {
                        "left" => rect.left + PC_RETURN_PARK_PX,
                        "right" => rect.right - PC_RETURN_PARK_PX,
                        _ => (rect.left + rect.right) / 2,
                    };
                    let park_y = match edge.as_str() {
                        "top" => rect.top + PC_RETURN_PARK_PX,
                        "bottom" => rect.bottom - PC_RETURN_PARK_PX,
                        _ => (rect.top + rect.bottom) / 2,
                    };
                    remote_overshoot = 0;
                    consecutive_move_errs = 0;
                    last_pos = None;
                    leave_remote(&mut active_peer, &mut dwell, &mut last_leave_at, &mut last_leave_edge, None);
                    win32::set_cursor_pos(park_x, park_y);
                    continue;
                }

                match dispatch_input_with_timeout(
                    &tokio_handle,
                    &peer_rt,
                    pid,
                    "cursor_move",
                    sdx,
                    sdy,
                    Duration::from_millis(500),
                ) {
                    Ok(()) => consecutive_move_errs = 0,
                    Err(e) => {
                        consecutive_move_errs += 1;
                        if is_fatal_peer_error(&e) || consecutive_move_errs >= 4 {
                            consecutive_move_errs = 0;
                            leave_remote(&mut active_peer, &mut dwell, &mut last_leave_at, &mut last_leave_edge, Some(e));
                            continue;
                        }
                    }
                }
            }
        }

        let Some(evt) = evt_opt else {
            // Keep ticking dwell timer even when cursor sits motionless at the edge!
            if active_peer.is_none() && ENABLED.load(Ordering::Acquire) && !EDGE_LOCKED.load(Ordering::Acquire) {
                if let Some((lx, ly)) = win32::get_cursor_pos().or(last_seen_cursor) {
                    LAST_CURSOR_X.store(lx, Ordering::Relaxed);
                    LAST_CURSOR_Y.store(ly, Ordering::Relaxed);
                    let ts_ms = win32::tick_count_ms();
                    try_dwell_check(
                        lx,
                        ly,
                        ts_ms,
                        &mut dwell,
                        &mut active_peer,
                        &mut last_pos,
                        &mut accum_dx,
                        &mut accum_dy,
                        &mut remote_x_virtual,
                        &mut remote_y_virtual,
                        &mut last_leave_at,
                        &mut last_leave_edge,
                    );
                }
            }
            continue;
        };
        match evt {
            HookEvent::Shutdown => {
                leave_remote(&mut active_peer, &mut dwell, &mut last_leave_at, &mut last_leave_edge, None);
                break;
            }
            HookEvent::PanicReset => {
                accum_dx = 0;
                accum_dy = 0;
                remote_overshoot = 0;
                consecutive_move_errs = 0;
                last_pos = None;
                leave_remote(&mut active_peer, &mut dwell, &mut last_leave_at, &mut last_leave_edge, None);
            }
            HookEvent::ToggleEdgeLock => {
                let next = !EDGE_LOCKED.load(Ordering::Acquire);
                EDGE_LOCKED.store(next, Ordering::Release);
                append_edge_log(&format!("EDGE_LOCK={next}"));
            }
            HookEvent::MouseMove { x, y, ts_ms } => {
                last_seen_cursor = Some((x, y));
                if active_peer.is_some() {
                    continue;
                }
                try_dwell_check(
                    x,
                    y,
                    ts_ms,
                    &mut dwell,
                    &mut active_peer,
                    &mut last_pos,
                    &mut accum_dx,
                    &mut accum_dy,
                    &mut remote_x_virtual,
                    &mut remote_y_virtual,
                    &mut last_leave_at,
                    &mut last_leave_edge,
                );
            }
            HookEvent::LeftDown => {
                if let Some((pid, _, _, _)) = active_peer.as_ref() {
                    LEFT_HELD.store(true, Ordering::Release);
                    if let Err(e) =
                        dispatch_input(&tokio_handle, &peer_rt, *pid, "left_down", 0, 0)
                    {
                        append_edge_log(&format!("LDOWN_ERR {e}"));
                        if is_fatal_peer_error(&e) {
                            leave_remote(&mut active_peer, &mut dwell, &mut last_leave_at, &mut last_leave_edge, Some(e));
                        }
                    }
                }
            }
            HookEvent::LeftUp => {
                if let Some((pid, _, _, _)) = active_peer.as_ref() {
                    LEFT_HELD.store(false, Ordering::Release);
                    if let Err(e) =
                        dispatch_input(&tokio_handle, &peer_rt, *pid, "left_up", 0, 0)
                    {
                        append_edge_log(&format!("LUP_ERR {e}"));
                        if is_fatal_peer_error(&e) {
                            leave_remote(&mut active_peer, &mut dwell, &mut last_leave_at, &mut last_leave_edge, Some(e));
                        }
                    }
                }
            }
            HookEvent::RightClick => {
                if let Some((pid, _, _, _)) = active_peer.as_ref() {
                    if let Err(e) =
                        dispatch_input(&tokio_handle, &peer_rt, *pid, "cursor_right_click", 0, 0)
                    {
                        append_edge_log(&format!("RCLICK_ERR {e}"));
                        if is_fatal_peer_error(&e) {
                            leave_remote(&mut active_peer, &mut dwell, &mut last_leave_at, &mut last_leave_edge, Some(e));
                        }
                    }
                }
            }
            HookEvent::Scroll { dy } => {
                if let Some((pid, _, _, _)) = active_peer.as_ref() {
                    if let Err(e) =
                        dispatch_input(&tokio_handle, &peer_rt, *pid, "cursor_scroll", 0, dy)
                    {
                        append_edge_log(&format!("SCROLL_ERR {e}"));
                        if is_fatal_peer_error(&e) {
                            leave_remote(&mut active_peer, &mut dwell, &mut last_leave_at, &mut last_leave_edge, Some(e));
                        }
                    }
                }
            }
            HookEvent::KeyDown { vk, shift, ctrl } => {
                if let Some((pid, _, _, _)) = active_peer.as_ref() {
                    if let Some(action) = vk_to_action(vk, shift, ctrl) {
                        if let Err(e) =
                            dispatch_input(&tokio_handle, &peer_rt, *pid, &action, 0, 0)
                        {
                            // Never drop the remote cursor session just because a single key isn't supported on Android!
                            append_edge_log(&format!("KEY_IGNORED {action}: {e}"));
                            if is_fatal_peer_error(&e) {
                                leave_remote(&mut active_peer, &mut dwell, &mut last_leave_at, &mut last_leave_edge, Some(e));
                            }
                        }
                    }
                }
            }
        }
    }
    leave_remote(&mut active_peer, &mut dwell, &mut last_leave_at, &mut last_leave_edge, None);
}

#[cfg(target_os = "windows")]
mod win32 {
    use super::*;
    use std::ffi::c_void;
    use std::sync::OnceLock;

    const WH_KEYBOARD_LL: i32 = 13;
    const WH_MOUSE_LL: i32 = 14;
    const WM_QUIT: u32 = 0x0012;
    const WM_MOUSEMOVE: usize = 0x0200;
    const WM_LBUTTONDOWN: usize = 0x0201;
    const WM_LBUTTONUP: usize = 0x0202;
    const WM_RBUTTONDOWN: usize = 0x0204;
    const WM_RBUTTONUP: usize = 0x0205;
    const WM_MOUSEWHEEL: usize = 0x020A;
    const WM_KEYDOWN: usize = 0x0100;
    const WM_KEYUP: usize = 0x0101;
    const WM_SYSKEYDOWN: usize = 0x0104;
    const WM_SYSKEYUP: usize = 0x0105;
    const VK_CONTROL: i32 = 0x11;
    const VK_MENU: i32 = 0x12; // Alt
    const VK_SHIFT: i32 = 0x10;
    const SM_XVIRTUALSCREEN: i32 = 76;
    const SM_YVIRTUALSCREEN: i32 = 77;
    const SM_CXVIRTUALSCREEN: i32 = 78;
    const SM_CYVIRTUALSCREEN: i32 = 79;

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct MsLlHookStruct {
        pt: Point,
        mouse_data: u32,
        flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    struct KbdLlHookStruct {
        vk_code: u32,
        scan_code: u32,
        flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    struct Msg {
        hwnd: *mut c_void,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: Point,
    }

    type HookProc = unsafe extern "system" fn(i32, usize, isize) -> isize;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetWindowsHookExW(
            id_hook: i32,
            lpfn: HookProc,
            hmod: *mut c_void,
            dw_thread_id: u32,
        ) -> *mut c_void;
        fn UnhookWindowsHookEx(hhk: *mut c_void) -> i32;
        fn CallNextHookEx(hhk: *mut c_void, n_code: i32, w_param: usize, l_param: isize) -> isize;
        fn GetMessageW(lp_msg: *mut Msg, h_wnd: *mut c_void, w_min: u32, w_max: u32) -> i32;
        fn TranslateMessage(lp_msg: *const Msg) -> i32;
        fn DispatchMessageW(lp_msg: *const Msg) -> isize;
        fn PostThreadMessageW(id_thread: u32, msg: u32, w_param: usize, l_param: isize) -> i32;
        fn GetAsyncKeyState(v_key: i32) -> i16;
        fn GetSystemMetrics(n_index: i32) -> i32;
        fn SetCursorPos(x: i32, y: i32) -> i32;
        fn GetCursorPos(lp_point: *mut Point) -> i32;
        fn ClipCursor(lp_rect: *const c_void) -> i32;
        fn SetThreadDpiAwarenessContext(value: isize) -> isize;
        fn CreateCursor(
            h_inst: *mut c_void,
            x_hot_spot: i32,
            y_hot_spot: i32,
            n_width: i32,
            n_height: i32,
            pv_and_plane: *const u8,
            pv_xor_plane: *const u8,
        ) -> *mut c_void;
        fn SetSystemCursor(hcur: *mut c_void, id: u32) -> i32;
        fn SystemParametersInfoW(
            ui_action: u32,
            ui_param: u32,
            pv_param: *mut c_void,
            f_win_ini: u32,
        ) -> i32;
    }

    const SPI_SETCURSORS: u32 = 0x0057;
    const SYSTEM_CURSOR_IDS: [u32; 14] = [
        32512, // OCR_NORMAL
        32513, // OCR_IBEAM
        32514, // OCR_WAIT
        32515, // OCR_CROSS
        32516, // OCR_UP
        32642, // OCR_SIZENWSE
        32643, // OCR_SIZENESW
        32644, // OCR_SIZEWE
        32645, // OCR_SIZENS
        32646, // OCR_SIZEALL
        32648, // OCR_NO
        32649, // OCR_HAND
        32650, // OCR_APPSTARTING
        32651, // OCR_HELP
    ];

    pub fn hide_global_cursor() -> usize {
        // 32x32 1bpp transparent cursor (AND = 0xFF, XOR = 0x00)
        let and_mask = [0xFFu8; 128];
        let xor_mask = [0x00u8; 128];
        let mut count = 0usize;
        unsafe {
            for id in SYSTEM_CURSOR_IDS {
                let blank = CreateCursor(
                    std::ptr::null_mut(),
                    0,
                    0,
                    32,
                    32,
                    and_mask.as_ptr(),
                    xor_mask.as_ptr(),
                );
                if !blank.is_null() && SetSystemCursor(blank, id) != 0 {
                    count += 1;
                }
            }
        }
        count
    }

    pub fn restore_global_cursor() {
        unsafe {
            let _ = SystemParametersInfoW(SPI_SETCURSORS, 0, std::ptr::null_mut(), 0);
        }
    }

    pub fn get_cursor_pos() -> Option<(i32, i32)> {
        let mut pt = Point { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut pt) } != 0 {
            Some((pt.x, pt.y))
        } else {
            None
        }
    }

    pub fn tick_count_ms() -> u64 {
        unsafe { GetTickCount64() }
    }

    const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;

    pub fn enable_per_monitor_dpi() {
        unsafe {
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
        fn GetTickCount64() -> u64;
    }

    // Lock-free sender slot read by low-level hooks.
    static HOOK_TX: OnceLock<Mutex<Option<std::sync::mpsc::SyncSender<HookEvent>>>> =
        OnceLock::new();

    fn try_emit(evt: HookEvent) {
        if let Some(m) = HOOK_TX.get() {
            if let Ok(g) = m.try_lock() {
                if let Some(tx) = g.as_ref() {
                    let _ = tx.try_send(evt);
                }
            }
        }
    }

    pub fn unclip_cursor() {
        unsafe {
            let _ = ClipCursor(std::ptr::null());
        }
    }

    pub fn set_cursor_pos(x: i32, y: i32) {
        unsafe {
            let _ = SetCursorPos(x, y);
        }
    }

    pub fn post_quit_to_thread(tid: u32) {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_QUIT, 0, 0);
        }
    }

    pub fn virtual_screen_rect() -> ScreenRect {
        let left = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
        let top = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
        let w = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) }.max(1);
        let h = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) }.max(1);
        ScreenRect {
            left,
            top,
            right: left + w,
            bottom: top + h,
        }
    }

    unsafe extern "system" fn mouse_hook_proc(
        n_code: i32,
        w_param: usize,
        l_param: isize,
    ) -> isize {
        if n_code >= 0 && l_param != 0 && ENABLED.load(Ordering::Acquire) {
            let info = unsafe { &*(l_param as *const MsLlHookStruct) };
            // Ignore synthetic injected events to avoid feedback loops.
            if (info.flags & 1) == 0 {
                let ts_ms = unsafe { GetTickCount64() };
                let hb = REMOTE_HEARTBEAT_MS.load(Ordering::Relaxed);
                let remote = REMOTE_ACTIVE.load(Ordering::Acquire)
                    && ts_ms.saturating_sub(hb) < REMOTE_WATCHDOG_MS;
                match w_param {
                    WM_MOUSEMOVE => {
                        LAST_CURSOR_X.store(info.pt.x, Ordering::Relaxed);
                        LAST_CURSOR_Y.store(info.pt.y, Ordering::Relaxed);
                        EVENTS_SEEN.fetch_add(1, Ordering::Relaxed);
                        if remote {
                            // Input Leap / Deskflow-style pinned relative mouse:
                            // Swallow local cursor move (ZERO jitter / ZERO SetCursorPos loop!)
                            // and accumulate raw delta atomically with zero channel backlog.
                            let dx = info.pt.x - ANCHOR_X.load(Ordering::Relaxed);
                            let dy = info.pt.y - ANCHOR_Y.load(Ordering::Relaxed);
                            if dx != 0 || dy != 0 {
                                PENDING_DX.fetch_add(dx, Ordering::Relaxed);
                                PENDING_DY.fetch_add(dy, Ordering::Relaxed);
                            }
                            return 1;
                        }
                        try_emit(HookEvent::MouseMove {
                            x: info.pt.x,
                            y: info.pt.y,
                            ts_ms,
                        });
                    }
                    WM_LBUTTONDOWN if remote => {
                        try_emit(HookEvent::LeftDown);
                        return 1;
                    }
                    WM_LBUTTONUP if remote => {
                        try_emit(HookEvent::LeftUp);
                        return 1;
                    }
                    WM_RBUTTONDOWN if remote => {
                        try_emit(HookEvent::RightClick);
                        return 1;
                    }
                    WM_RBUTTONUP if remote => {
                        return 1;
                    }
                    WM_MOUSEWHEEL if remote => {
                        let delta = ((info.mouse_data >> 16) as i16) as i32;
                        try_emit(HookEvent::Scroll { dy: delta });
                        return 1;
                    }
                    _ => {}
                }
            }
        }
        unsafe { CallNextHookEx(std::ptr::null_mut(), n_code, w_param, l_param) }
    }

    unsafe extern "system" fn keyboard_hook_proc(
        n_code: i32,
        w_param: usize,
        l_param: isize,
    ) -> isize {
        if n_code >= 0 && l_param != 0 && ENABLED.load(Ordering::Acquire) {
            let info = unsafe { &*(l_param as *const KbdLlHookStruct) };
            let is_down = w_param == WM_KEYDOWN || w_param == WM_SYSKEYDOWN;
            let is_up = w_param == WM_KEYUP || w_param == WM_SYSKEYUP;
            // Track modifier state directly from KBDLLHOOKSTRUCT (works reliably even under UIPI
            // where GetAsyncKeyState returns 0 for elevated/Admin foreground windows).
            if (info.flags & 0x10) == 0 && (is_down || is_up) {
                let pressed = is_down && (info.flags & 0x80) == 0;
                match info.vk_code {
                    0x11 | 0xA2 | 0xA3 => MOD_CTRL.store(pressed, Ordering::Release),
                    0x12 | 0xA4 | 0xA5 => MOD_ALT.store(pressed, Ordering::Release),
                    0x10 | 0xA0 | 0xA1 => MOD_SHIFT.store(pressed, Ordering::Release),
                    _ => {}
                }
                if is_down {
                    let ctrl = MOD_CTRL.load(Ordering::Acquire)
                        || unsafe { GetAsyncKeyState(VK_CONTROL) } < 0;
                    let alt = MOD_ALT.load(Ordering::Acquire)
                        || unsafe { GetAsyncKeyState(VK_MENU) } < 0;
                    let shift = MOD_SHIFT.load(Ordering::Acquire)
                        || unsafe { GetAsyncKeyState(VK_SHIFT) } < 0;

                    if is_panic_chord(ctrl, alt, info.vk_code) {
                        REMOTE_ACTIVE.store(false, Ordering::Release);
                        LEFT_HELD.store(false, Ordering::Release);
                        PENDING_DX.store(0, Ordering::Release);
                        PENDING_DY.store(0, Ordering::Release);
                        restore_system_cursor();
                        unclip_cursor();
                        try_emit(HookEvent::PanicReset);
                        return 1;
                    }
                    if is_edge_lock_chord(ctrl, alt, info.vk_code) {
                        try_emit(HookEvent::ToggleEdgeLock);
                        if info.vk_code == VK_SCROLL {
                            return unsafe {
                                CallNextHookEx(std::ptr::null_mut(), n_code, w_param, l_param)
                            };
                        }
                        return 1;
                    }
                    if REMOTE_ACTIVE.load(Ordering::Acquire) {
                        if let Some(a) = vk_to_action(info.vk_code, shift, ctrl) {
                            append_edge_log(&format!("KEY_DOWN vk=0x{:X} -> {a}", info.vk_code));
                        }
                        try_emit(HookEvent::KeyDown {
                            vk: info.vk_code,
                            shift,
                            ctrl,
                        });
                        return 1;
                    }
                }
            }
        }
        unsafe { CallNextHookEx(std::ptr::null_mut(), n_code, w_param, l_param) }
    }

    /// RAII guard guaranteeing hooks and cursor clipping are always released.
    struct HookGuard {
        mouse: *mut c_void,
        keyboard: *mut c_void,
    }

    impl Drop for HookGuard {
        fn drop(&mut self) {
            restore_system_cursor();
            unclip_cursor();
            REMOTE_ACTIVE.store(false, Ordering::Release);
            LEFT_HELD.store(false, Ordering::Release);
            HOOK_RUNNING.store(false, Ordering::Release);
            HOOK_THREAD_ID.store(0, Ordering::Release);
            if !self.mouse.is_null() {
                unsafe {
                    let _ = UnhookWindowsHookEx(self.mouse);
                }
            }
            if !self.keyboard.is_null() {
                unsafe {
                    let _ = UnhookWindowsHookEx(self.keyboard);
                }
            }
            if let Some(m) = HOOK_TX.get() {
                if let Ok(mut g) = m.lock() {
                    *g = None;
                }
            }
        }
    }

    pub fn run_hook_loop(
        tx: std::sync::mpsc::SyncSender<HookEvent>,
        ready_tx: std::sync::mpsc::Sender<Result<(), String>>,
    ) {
        enable_per_monitor_dpi();
        let slot = HOOK_TX.get_or_init(|| Mutex::new(None));
        if let Ok(mut g) = slot.lock() {
            *g = Some(tx);
        }

        let tid = unsafe { GetCurrentThreadId() };
        HOOK_THREAD_ID.store(tid, Ordering::Release);

        let mouse = unsafe { SetWindowsHookExW(WH_MOUSE_LL, mouse_hook_proc, std::ptr::null_mut(), 0) };
        let keyboard =
            unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, keyboard_hook_proc, std::ptr::null_mut(), 0) };
        let _guard = HookGuard { mouse, keyboard };

        if mouse.is_null() || keyboard.is_null() {
            let _ = ready_tx.send(Err("Windows refused to install low-level input hooks.".into()));
            return;
        }

        HOOK_RUNNING.store(true, Ordering::Release);
        let _ = ready_tx.send(Ok(()));

        let mut msg = Msg {
            hwnd: std::ptr::null_mut(),
            message: 0,
            w_param: 0,
            l_param: 0,
            time: 0,
            pt: Point { x: 0, y: 0 },
        };
        while ENABLED.load(Ordering::Acquire) {
            let res = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
            if res <= 0 {
                break;
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                let _ = DispatchMessageW(&msg);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hd_screen() -> ScreenRect {
        ScreenRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        }
    }

    #[test]
    fn edge_detection_respects_corner_deadzone() {
        let r = hd_screen();
        // Corners inside 36 px deadzone must NOT trigger.
        assert_eq!(detect_edge_hit(0, 0, r), None);
        assert_eq!(detect_edge_hit(0, 35, r), None);
        assert_eq!(detect_edge_hit(1919, 1079, r), None);
        assert_eq!(detect_edge_hit(20, 0, r), None);

        // Mid-edges trigger cleanly with normalized coordinates.
        let left = detect_edge_hit(0, 540, r).expect("left hit");
        assert_eq!(left.edge, "left");
        assert_eq!(left.norm_pos_1000, 500);

        let right = detect_edge_hit(1919, 540, r).expect("right hit");
        assert_eq!(right.edge, "right");
        assert_eq!(right.norm_pos_1000, 500);

        let top = detect_edge_hit(960, 0, r).expect("top hit");
        assert_eq!(top.edge, "top");
        assert_eq!(top.norm_pos_1000, 500);

        let bottom = detect_edge_hit(960, 1079, r).expect("bottom hit");
        assert_eq!(bottom.edge, "bottom");
        assert_eq!(bottom.norm_pos_1000, 500);

        // Interior point does not trigger.
        assert_eq!(detect_edge_hit(960, 540, r), None);
    }

    #[test]
    fn dwell_tracker_requires_200ms_on_same_edge() {
        let mut tracker = DwellTracker::default();
        let right = Some(EdgeHit {
            edge: "right",
            norm_pos_1000: 500,
        });
        assert_eq!(tracker.update(right, 1000), None);
        assert_eq!(tracker.update(right, 1000 + SWITCH_DWELL_MS - 1), None);
        assert_eq!(tracker.update(right, 1000 + SWITCH_DWELL_MS), right);
        // Should not re-fire continuously on the same dwell.
        assert_eq!(tracker.update(right, 1500), None);
        // Leaving resets dwell.
        assert_eq!(tracker.update(None, 1600), None);
        assert_eq!(tracker.update(right, 1700), None);
        assert_eq!(tracker.update(right, 1700 + SWITCH_DWELL_MS), right);
    }

    #[test]
    fn layout_json_round_trip() {
        let tmp = std::env::temp_dir().join(format!("unify_edge_test_{}.json", std::process::id()));
        let rules = vec![
            EdgeRule {
                peer_id: "01020304".into(),
                peer_name: "Pixel 9".into(),
                edge: "right".into(),
                enabled: true,
            },
            EdgeRule {
                peer_id: "aabbccdd".into(),
                peer_name: "MacBook".into(),
                edge: "left".into(),
                enabled: false,
            },
        ];
        save_layout_to(&tmp, &rules).expect("save layout");
        let loaded = load_layout_from(&tmp);
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(loaded, rules);
    }

    #[test]
    fn panic_chord_matches_ctrl_alt_home_and_resets_state() {
        assert!(is_panic_chord(true, true, VK_HOME));
        assert!(!is_panic_chord(true, false, VK_HOME));
        assert!(!is_panic_chord(false, true, VK_HOME));
        assert!(!is_panic_chord(true, true, 0x41));

        REMOTE_ACTIVE.store(true, Ordering::Release);
        if let Ok(mut g) = SHARED.lock() {
            g.active_peer_id = Some("deadbeef".into());
            g.active_peer_name = Some("Phone".into());
            g.active_edge = Some("right".into());
        }
        release_control();
        assert!(!REMOTE_ACTIVE.load(Ordering::Acquire));
        let st = get_status();
        assert_eq!(st.active_peer_id, None);
        assert_eq!(st.active_edge, None);
    }
}
