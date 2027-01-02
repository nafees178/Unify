//! Real Windows extended-monitor / desktop capture & hardware H.264 Annex-B encoder pipeline.
//!
//! Anti-flash / zero-idle-subprocess design:
//!   - `find_ffmpeg()` inspects `current_exe().parent()` and `PATH` in pure Rust (NO `where.exe`).
//!   - `probe_best_encoder_cached()` caches its result in `OnceLock` and uses `CREATE_NO_WINDOW`.
//!   - Capture subprocesses run with `CREATE_NO_WINDOW`, drain stderr on a background thread so
//!     pipes never deadlock, and are tracked by PID so `kill_all_capture_children()` guarantees
//!     zero orphans on Stop or application exit.

use crate::bitstream;
use crate::virtual_display;
use serde::Serialize;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use unify_core::PeerRuntime;

const MAX_VIDEO_PACKET: usize = 900_000;

#[derive(Clone, Debug, Default, Serialize)]
pub struct CaptureDiagnostics {
    pub session_id: String,
    pub phase: String,
    pub capture_backend: String,
    pub encoder: String,
    pub monitor_name: String,
    pub monitor_x: i32,
    pub monitor_y: i32,
    pub monitor_width: u32,
    pub monitor_height: u32,
    pub fps: u32,
    pub bitrate_kbps: u32,
    pub frames_encoded: u64,
    pub frames_transmitted: u64,
    pub packets_dropped_oversize: u64,
    pub bytes_transmitted: u64,
    pub exit_code: Option<i32>,
    pub ffmpeg_stderr: String,
    pub last_error: Option<String>,
}

static SESSION_DIAGNOSTICS: Mutex<Option<HashMap<String, CaptureDiagnostics>>> = Mutex::new(None);
static LAST_SESSION_ID: Mutex<Option<String>> = Mutex::new(None);

fn with_diags<R>(f: impl FnOnce(&mut HashMap<String, CaptureDiagnostics>) -> R) -> R {
    let mut guard = SESSION_DIAGNOSTICS.lock().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    f(map)
}

fn update_diag(session_id: &str, f: impl FnOnce(&mut CaptureDiagnostics)) {
    if let Ok(mut last) = LAST_SESSION_ID.lock() {
        *last = Some(session_id.to_string());
    }
    with_diags(|map| {
        let entry = map.entry(session_id.to_string()).or_insert_with(|| CaptureDiagnostics {
            session_id: session_id.to_string(),
            ..Default::default()
        });
        f(entry);
        // Bound history to keep memory tiny.
        if map.len() > 16 {
            let active_names = active_monitor_names();
            map.retain(|_, d| d.phase == "streaming" || d.phase == "starting_capture" || !active_names.is_empty());
        }
    });
}

#[allow(dead_code)]
pub fn get_diagnostics() -> Option<CaptureDiagnostics> {
    let last_id = LAST_SESSION_ID.lock().ok().and_then(|g| g.clone())?;
    with_diags(|map| map.get(&last_id).cloned())
}

pub fn get_diagnostics_for_session(session_id: Option<&str>) -> Option<CaptureDiagnostics> {
    if let Some(id) = session_id.filter(|s| !s.is_empty()) {
        return with_diags(|map| map.get(id).cloned());
    }
    // Without an explicit session id, only return diagnostics for an actively running capture
    // so stale counts/errors from a previous stopped session never leak into the UI.
    let active_ids: Vec<String> = with_captures(|m| m.keys().cloned().collect());
    if let Some(first) = active_ids.first() {
        return with_diags(|map| map.get(first).cloned());
    }
    None
}

pub fn mark_session_stopped(session_id: &str) {
    with_diags(|map| {
        if let Some(d) = map.get_mut(session_id) {
            if d.phase != "failed" {
                d.phase = "stopped".into();
                d.last_error = None;
            }
        }
    });
}

pub fn set_diagnostic_phase(session_id: &str, phase: &str, error: Option<String>) {
    if let Ok(mut last) = LAST_SESSION_ID.lock() {
        *last = Some(session_id.to_string());
    }
    with_diags(|map| {
        let entry = map.entry(session_id.to_string()).or_insert_with(|| CaptureDiagnostics {
            session_id: session_id.to_string(),
            ..Default::default()
        });
        entry.phase = phase.to_string();
        if let Some(err) = error {
            entry.last_error = Some(err);
        } else if matches!(phase, "waiting_viewer_ready" | "activating_virtual_monitor" | "starting_capture" | "streaming") {
            entry.last_error = None;
        }
    });
}

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

struct ActiveCapture {
    pid: Option<u32>,
    stop_requested: Arc<AtomicBool>,
    monitor_name: String,
}

static ACTIVE_CAPTURES: Mutex<Option<HashMap<String, ActiveCapture>>> = Mutex::new(None);
static CACHED_ENCODER: OnceLock<String> = OnceLock::new();
static CACHED_DDAGRAB: OnceLock<bool> = OnceLock::new();
static TEARDOWN_LOCK: Mutex<()> = Mutex::new(());

fn with_captures<R>(f: impl FnOnce(&mut HashMap<String, ActiveCapture>) -> R) -> R {
    let mut guard = ACTIVE_CAPTURES.lock().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    f(map)
}

pub fn active_capture_count() -> usize {
    with_captures(|m| m.len())
}

pub fn active_monitor_names() -> Vec<String> {
    with_captures(|m| m.values().map(|c| c.monitor_name.clone()).collect())
}

fn set_session_pid(session_id: &str, pid: Option<u32>) {
    with_captures(|m| {
        if let Some(entry) = m.get_mut(session_id) {
            entry.pid = pid;
        }
    });
}

#[cfg(target_os = "windows")]
fn terminate_process_by_pid(pid: u32) {
    use std::ffi::c_void;
    const PROCESS_TERMINATE: u32 = 0x0001;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(desired_access: u32, inherit_handle: i32, process_id: u32) -> *mut c_void;
        fn TerminateProcess(process: *mut c_void, exit_code: u32) -> i32;
        fn CloseHandle(object: *mut c_void) -> i32;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if !handle.is_null() {
            let _ = TerminateProcess(handle, 1);
            let _ = CloseHandle(handle);
        }
    }
}

fn hidden_command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// Pure-Rust PATH lookup for `ffmpeg.exe` — zero subprocesses.
pub fn find_ffmpeg() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let bundled = dir.join("ffmpeg.exe");
            if bundled.is_file() {
                return Some(bundled);
            }
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join("ffmpeg.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Returns the cached best encoder without spawning a process if already probed.
pub fn get_cached_encoder() -> Option<String> {
    CACHED_ENCODER.get().cloned()
}

/// Probes available hardware H.264 encoders ONCE and caches the result forever.
/// Uses `CREATE_NO_WINDOW` so zero console flashes ever appear.
pub fn probe_best_encoder_cached(ffmpeg: &Path) -> &'static str {
    CACHED_ENCODER
        .get_or_init(|| {
            let output = match hidden_command(ffmpeg).args(["-hide_banner", "-encoders"]).output() {
                Ok(o) => o,
                Err(_) => return "libx264".into(),
            };
            let list = String::from_utf8_lossy(&output.stdout);
            for enc in ["h264_nvenc", "h264_qsv", "h264_mf", "libx264"] {
                if !list.contains(enc) {
                    continue;
                }
                let ok = hidden_command(ffmpeg)
                    .args([
                        "-hide_banner", "-loglevel", "error",
                        "-f", "lavfi", "-i", "color=c=black:s=256x256:d=0.05",
                        "-frames:v", "1", "-c:v", enc, "-f", "null", "-",
                    ])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .is_ok_and(|s| s.success());
                if ok {
                    return enc.into();
                }
            }
            "libx264".into()
        })
        .as_str()
}

pub fn kill_capture_session(session_id: &str) -> bool {
    let pid = with_captures(|m| {
        if let Some(entry) = m.get_mut(session_id) {
            entry.stop_requested.store(true, Ordering::Release);
            entry.pid.take()
        } else {
            None
        }
    });
    if let Some(p) = pid {
        #[cfg(target_os = "windows")]
        terminate_process_by_pid(p);
        #[cfg(not(target_os = "windows"))]
        let _ = p;
        mark_session_stopped(session_id);
        return true;
    }
    mark_session_stopped(session_id);
    false
}

pub fn kill_active_capture() {
    let entries: Vec<(String, Option<u32>)> = with_captures(|m| {
        let mut out = Vec::new();
        for (id, entry) in m.iter_mut() {
            entry.stop_requested.store(true, Ordering::Release);
            out.push((id.clone(), entry.pid.take()));
        }
        out
    });
    for (id, pid) in entries {
        if let Some(p) = pid {
            #[cfg(target_os = "windows")]
            terminate_process_by_pid(p);
            #[cfg(not(target_os = "windows"))]
            let _ = p;
        }
        mark_session_stopped(&id);
    }
}

fn encoder_args(encoder: &str, bitrate_kbps: u32, fps: u32) -> Vec<String> {
    let br_val = bitrate_kbps.clamp(500, 12_000);
    let max_br_val = br_val.saturating_mul(11) / 10;
    // Keep VBV buffer bounded so IDR frames stay comfortably below the 900 KB packet cap.
    let buf_val = (br_val / 4).clamp(250, 3_200);
    let br = format!("{br_val}k");
    let max_br = format!("{max_br_val}k");
    let buf = format!("{buf_val}k");
    let gop = fps.clamp(15, 60).to_string();
    match encoder {
        "h264_nvenc" => vec![
            "-c:v".into(), "h264_nvenc".into(),
            "-preset".into(), "p1".into(),
            "-tune".into(), "ull".into(),
            "-zerolatency".into(), "1".into(),
            "-rc".into(), "cbr".into(),
            "-b:v".into(), br,
            "-maxrate".into(), max_br,
            "-bufsize".into(), buf,
            "-g".into(), gop,
            "-bf".into(), "0".into(),
            "-pix_fmt".into(), "yuv420p".into(),
        ],
        "h264_qsv" => vec![
            "-c:v".into(), "h264_qsv".into(),
            "-preset".into(), "veryfast".into(),
            "-b:v".into(), br,
            "-maxrate".into(), max_br,
            "-bufsize".into(), buf,
            "-g".into(), gop,
            "-bf".into(), "0".into(),
            "-repeat_pps".into(), "1".into(),
            "-pix_fmt".into(), "nv12".into(),
        ],
        "h264_mf" => vec![
            "-c:v".into(), "h264_mf".into(),
            "-rate_control".into(), "cbr".into(),
            "-b:v".into(), br,
            "-maxrate".into(), max_br,
            "-bufsize".into(), buf,
            "-g".into(), gop,
            "-bf".into(), "0".into(),
            "-pix_fmt".into(), "nv12".into(),
        ],
        _ => vec![
            "-c:v".into(), "libx264".into(),
            "-preset".into(), "ultrafast".into(),
            "-tune".into(), "zerolatency".into(),
            "-b:v".into(), br,
            "-maxrate".into(), max_br,
            "-bufsize".into(), buf,
            "-g".into(), gop,
            "-bf".into(), "0".into(),
            "-pix_fmt".into(), "yuv420p".into(),
            "-x264-params".into(), "repeat-headers=1:annexb=1:scenecut=0".into(),
        ],
    }
}

pub fn start_display_stream(
    runtime: PeerRuntime,
    handle: tokio::runtime::Handle,
    session_id: String,
    monitor: virtual_display::DisplayInfo,
    fps: u32,
    bitrate_kbps: u32,
    restore_topology_on_stop: bool,
) -> Result<String, String> {
    let stop_flag = Arc::new(AtomicBool::new(false));
    let reserve = with_captures(|m| {
        if m.contains_key(&session_id) {
            return Err("This display session is already running.".to_string());
        }
        if m.values().any(|c| c.monitor_name.eq_ignore_ascii_case(&monitor.device_name)) {
            return Err(format!("Monitor {} is already streaming to another device.", monitor.device_name));
        }
        m.insert(
            session_id.clone(),
            ActiveCapture {
                pid: None,
                stop_requested: stop_flag.clone(),
                monitor_name: monitor.device_name.clone(),
            },
        );
        Ok(())
    });
    if let Err(err) = reserve {
        return Err(err);
    }
    let Some(ffmpeg) = find_ffmpeg() else {
        with_captures(|m| { m.remove(&session_id); });
        return Err(
            "Video encoder (ffmpeg.exe) was not found. Bundle ffmpeg.exe next to unify-desktop.exe or add it to PATH."
                .into(),
        );
    };
    let encoder = probe_best_encoder_cached(&ffmpeg);
    let session_clone = session_id.clone();
    let enc_label = encoder.to_string();

    let spawn_res = std::thread::Builder::new()
        .name(format!("unify-disp-{}", &session_id[..session_id.len().min(8)]))
        .spawn(move || {
            let result = run_capture_loop(
                &ffmpeg,
                encoder,
                &runtime,
                &handle,
                &session_clone,
                &monitor,
                fps,
                bitrate_kbps,
            );
            if let Err(err) = result {
                if !stop_flag.load(Ordering::Acquire) {
                    runtime.fail_media_session(&session_clone, format!("Display stream error: {err}"));
                }
            }
            handle.block_on(runtime.cancel_media_session(&session_clone));
            let remaining = with_captures(|m| {
                m.remove(&session_clone);
                m.len()
            });
            if restore_topology_on_stop && remaining == 0 {
                if let Ok(_teardown_guard) = TEARDOWN_LOCK.lock() {
                    if active_capture_count() == 0 {
                        let _ = virtual_display::deactivate_extended_display();
                    }
                }
            }
        });

    if let Err(err) = spawn_res {
        with_captures(|m| { m.remove(&session_id); });
        return Err(format!("Failed to launch capture thread: {err}"));
    }
    Ok(enc_label)
}

/// Checks ONCE whether `ffmpeg.exe` supports DXGI Desktop Duplication (`ddagrab`)
/// for GPU-native extended-display capture (same backend class as Sunshine/Parsec).
pub fn probe_ddagrab_cached(ffmpeg: &Path) -> bool {
    *CACHED_DDAGRAB.get_or_init(|| {
        hidden_command(ffmpeg)
            .args(["-hide_banner", "-filters"])
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("ddagrab"))
    })
}

fn build_capture_args(
    ffmpeg: &Path,
    encoder: &str,
    monitor: &virtual_display::DisplayInfo,
    fps: u32,
    bitrate_kbps: u32,
    use_ddagrab: bool,
) -> Vec<String> {
    let mut args = vec![
        "-hide_banner".to_string(),
        "-loglevel".to_string(), "error".to_string(),
        "-fflags".to_string(), "nobuffer".to_string(),
    ];
    if use_ddagrab && probe_ddagrab_cached(ffmpeg) {
        // DXGI Desktop Duplication via ffmpeg's built-in `ddagrab` filter (GPU-native, far faster than GDI bitblt)
        let filter = format!(
            "ddagrab=output_idx=0:offset_x={}:offset_y={}:video_size={}x{}:framerate={}:draw_mouse=1:dup_frames=1,hwdownload,format=bgra",
            monitor.x, monitor.y, monitor.width, monitor.height, fps
        );
        args.extend(["-f".to_string(), "lavfi".to_string(), "-i".to_string(), filter]);
    } else {
        args.extend([
            "-f".to_string(), "gdigrab".to_string(),
            "-framerate".to_string(), fps.to_string(),
            "-offset_x".to_string(), monitor.x.to_string(),
            "-offset_y".to_string(), monitor.y.to_string(),
            "-video_size".to_string(), format!("{}x{}", monitor.width, monitor.height),
            "-draw_mouse".to_string(), "1".to_string(),
            "-i".to_string(), "desktop".to_string(),
        ]);
    }
    args.extend(encoder_args(encoder, bitrate_kbps, fps));
    args.extend(["-f".to_string(), "h264".to_string(), "pipe:1".to_string()]);
    args
}

#[allow(clippy::too_many_arguments)]
fn run_capture_loop(
    ffmpeg: &Path,
    encoder: &str,
    runtime: &PeerRuntime,
    handle: &tokio::runtime::Handle,
    session_id: &str,
    monitor: &virtual_display::DisplayInfo,
    fps: u32,
    bitrate_kbps: u32,
) -> Result<(), String> {
    // Build ordered fallback attempts:
    // 1) preferred backend + probed encoder
    // 2) gdigrab + probed encoder (if ddagrab was tried)
    // 3) gdigrab + libx264 (if hardware encoder was tried and emitted 0 frames)
    let try_ddagrab = monitor.x == 0 && monitor.y == 0 && probe_ddagrab_cached(ffmpeg);
    let mut attempts: Vec<(bool, &str)> = vec![(try_ddagrab, encoder)];
    if try_ddagrab {
        attempts.push((false, encoder));
    }
    if encoder != "libx264" {
        attempts.push((false, "libx264"));
    }

    let mut source_started = false;
    let mut last_err = None;
    for (idx, &(use_ddagrab, enc)) in attempts.iter().enumerate() {
        let has_fallback = idx + 1 < attempts.len();
        let backend = if use_ddagrab { "ddagrab" } else { "gdigrab" };
        update_diag(session_id, |d| {
            *d = CaptureDiagnostics {
                session_id: session_id.to_string(),
                phase: "starting_capture".into(),
                capture_backend: backend.into(),
                encoder: enc.to_string(),
                monitor_name: monitor.device_name.clone(),
                monitor_x: monitor.x,
                monitor_y: monitor.y,
                monitor_width: monitor.width,
                monitor_height: monitor.height,
                fps,
                bitrate_kbps,
                ..Default::default()
            };
        });
        let args = build_capture_args(ffmpeg, enc, monitor, fps, bitrate_kbps, use_ddagrab);

        let mut child: Child = match hidden_command(ffmpeg)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                let msg = format!("Failed to start {backend}/{enc} on {}: {e}", monitor.device_name);
                set_diagnostic_phase(session_id, if has_fallback { "retrying" } else { "failed" }, Some(msg.clone()));
                last_err = Some(msg);
                if has_fallback {
                    continue;
                }
                return Err(last_err.unwrap());
            }
        };

        set_session_pid(session_id, Some(child.id()));

        // Only open the media stream to Android AFTER ffmpeg has spawned cleanly.
        if !source_started {
            if let Err(e) = handle.block_on(runtime.start_screen_source(session_id, monitor.width, monitor.height)) {
                let _ = child.kill();
                let _ = child.wait();
                set_session_pid(session_id, None);
                let msg = e.to_string();
                set_diagnostic_phase(session_id, "failed", Some(msg.clone()));
                return Err(msg);
            }
            source_started = true;
        }

        // Drain stderr on a dedicated thread keeping the LAST 4096 bytes (tail ring buffer).
        let stderr_handle = child.stderr.take().map(|mut err| {
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                let mut tail = Vec::with_capacity(4096);
                while let Ok(n) = err.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    tail.extend_from_slice(&buf[..n]);
                    if tail.len() > 4096 {
                        let excess = tail.len() - 4096;
                        tail.drain(..excess);
                    }
                }
                String::from_utf8_lossy(&tail).trim().to_string()
            })
        });

        let Some(mut stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            set_session_pid(session_id, None);
            return Err("Encoder stdout pipe unavailable".to_string());
        };

        let mut pending = Vec::<u8>::with_capacity(256 * 1024);
        let mut scanner = AuScanner::default();
        let mut chunk = [0u8; 65_536];
        let mut sequence = 0u64;
        let mut dropped_oversize = 0u64;
        let mut cached_params: Vec<u8> = Vec::new();
        let mut stream_err: Option<String> = None;
        let mut bytes_sent = 0u64;
        let start_instant = std::time::Instant::now();
        let frame_period_us = 1_000_000u64 / u64::from(fps.max(1));

        while runtime.media_session_active(session_id) {
            let n = match stdout.read(&mut chunk) {
                Ok(0) => {
                    stream_err = Some(format!(
                        "{backend}/{enc} exited prematurely on {} ({}x{}@{},{})",
                        monitor.device_name, monitor.width, monitor.height, monitor.x, monitor.y
                    ));
                    break;
                }
                Ok(n) => n,
                Err(e) => {
                    stream_err = Some(format!("capture stdout read failed: {e}"));
                    break;
                }
            };
            pending.extend_from_slice(&chunk[..n]);

            while let Some((raw_au, mut is_key)) = pop_access_unit_with_scanner(&mut pending, &mut scanner) {
                let cleaned = bitstream::strip_h264_delimiters(&raw_au);
                if cleaned.is_empty() {
                    continue;
                }
                if let Some(params) = bitstream::extract_h264_parameter_sets(&cleaned) {
                    cached_params = params;
                }
                if bitstream::is_h264_keyframe(&cleaned) {
                    is_key = true;
                }
                let au = bitstream::ensure_h264_parameter_sets(cleaned, &cached_params);
                if au.len() > MAX_VIDEO_PACKET {
                    dropped_oversize += 1;
                    update_diag(session_id, |d| {
                        d.packets_dropped_oversize = dropped_oversize;
                    });
                    continue;
                }
                let au_len = au.len() as u64;
                let ts_us = start_instant
                    .elapsed()
                    .as_micros()
                    .min(u128::from(u64::MAX)) as u64;
                let ts = ts_us.max(sequence * frame_period_us);
                if let Err(e) = handle.block_on(runtime.send_screen_packet(session_id, sequence, ts, is_key, au)) {
                    stream_err = Some(format!("video transport send failed at frame {sequence}: {e}"));
                    break;
                }
                sequence += 1;
                bytes_sent += au_len;
                if sequence == 1 || sequence % 30 == 0 {
                    update_diag(session_id, |d| {
                        d.phase = "streaming".into();
                        d.frames_encoded = sequence;
                        d.frames_transmitted = sequence;
                        d.packets_dropped_oversize = dropped_oversize;
                        d.bytes_transmitted = bytes_sent;
                    });
                }
            }
            if stream_err.is_some() {
                break;
            }
            if pending.len() > 2 * 1024 * 1024 {
                trim_to_last_start_code(&mut pending);
                scanner = AuScanner::default();
            }
        }

        let _ = child.kill();
        let exit_code = child.wait().ok().and_then(|s| s.code());
        set_session_pid(session_id, None);
        let stderr_text = stderr_handle.and_then(|h| h.join().ok()).unwrap_or_default();

        let final_error = if let Some(err) = stream_err {
            if !stderr_text.is_empty() {
                Some(format!("{err} | ffmpeg stderr: {stderr_text}"))
            } else if let Some(code) = exit_code {
                Some(format!("{err} | exit={code}"))
            } else {
                Some(err)
            }
        } else if sequence == 0 && runtime.media_session_active(session_id) {
            Some(format!(
                "0 frames encoded from {} ({}x{}@{},{}) using {backend}/{enc}{}",
                monitor.device_name,
                monitor.width,
                monitor.height,
                monitor.x,
                monitor.y,
                if stderr_text.is_empty() { String::new() } else { format!(" | stderr: {stderr_text}") }
            ))
        } else {
            None
        };

        update_diag(session_id, |d| {
            d.frames_encoded = sequence;
            d.frames_transmitted = sequence;
            d.packets_dropped_oversize = dropped_oversize;
            d.bytes_transmitted = bytes_sent;
            d.exit_code = exit_code;
            d.ffmpeg_stderr = stderr_text;
            d.phase = if final_error.is_some() { "failed" } else { "stopped" }.into();
            d.last_error = final_error.clone();
        });

        if sequence == 0 && final_error.is_some() && has_fallback && runtime.media_session_active(session_id) {
            last_err = final_error;
            continue;
        }

        return match final_error {
            Some(err) => Err(err),
            None => Ok(()),
        };
    }

    match last_err {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

/// Parses `first_mb_in_slice` (unsigned Exp-Golomb `ue(v)`) immediately following the
/// 1-byte H.264 NAL header, skipping emulation prevention bytes (`0x00 0x00 0x03`).
fn read_first_mb_in_slice(slice_payload: &[u8]) -> Option<u32> {
    if slice_payload.is_empty() {
        return None;
    }
    // Fast path: MSB == 1 means `ue(v) == 0` (start of a new coded picture).
    if (slice_payload[0] & 0x80) != 0 {
        return Some(0);
    }
    // Unescape up to 8 RBSP bytes for Exp-Golomb parsing.
    let mut rbsp = [0u8; 8];
    let mut rbsp_len = 0usize;
    let mut zero_run = 0u8;
    for &b in slice_payload.iter().take(12) {
        if zero_run >= 2 && b == 3 {
            zero_run = 0;
            continue;
        }
        rbsp[rbsp_len] = b;
        rbsp_len += 1;
        if rbsp_len == rbsp.len() {
            break;
        }
        zero_run = if b == 0 { zero_run.saturating_add(1) } else { 0 };
    }
    let total_bits = rbsp_len * 8;
    let get_bit = |idx: usize| -> u32 {
        u32::from((rbsp[idx / 8] >> (7 - (idx % 8))) & 1)
    };
    let mut bit_pos = 0usize;
    let mut leading_zeros = 0usize;
    while bit_pos < total_bits && get_bit(bit_pos) == 0 {
        leading_zeros += 1;
        bit_pos += 1;
        if leading_zeros > 16 {
            return None;
        }
    }
    if bit_pos >= total_bits {
        return None;
    }
    bit_pos += 1; // skip terminating '1'
    if bit_pos + leading_zeros > total_bits {
        return None;
    }
    let mut suffix = 0u32;
    for _ in 0..leading_zeros {
        suffix = (suffix << 1) | get_bit(bit_pos);
        bit_pos += 1;
    }
    Some(((1u32 << leading_zeros) - 1) + suffix)
}

fn trim_to_last_start_code(buf: &mut Vec<u8>) {
    let mut i = buf.len().saturating_sub(4);
    while i > 0 {
        if buf[i] == 0 && buf[i + 1] == 0 && buf[i + 2] == 1 {
            let cut = if i > 0 && buf[i - 1] == 0 { i - 1 } else { i };
            buf.drain(..cut);
            return;
        }
        i -= 1;
    }
    if buf.len() > 4 {
        let keep_from = buf.len() - 4;
        buf.drain(..keep_from);
    }
}

#[derive(Default)]
struct AuScanner {
    cursor: usize,
    saw_vcl: bool,
    is_key: bool,
}

#[cfg(test)]
fn pop_access_unit(buf: &mut Vec<u8>) -> Option<(Vec<u8>, bool)> {
    let mut scanner = AuScanner::default();
    pop_access_unit_with_scanner(buf, &mut scanner)
}

fn pop_access_unit_with_scanner(buf: &mut Vec<u8>, scanner: &mut AuScanner) -> Option<(Vec<u8>, bool)> {
    let mut i = scanner.cursor.min(buf.len());
    let mut cut = None;
    let mut paused_at_incomplete_nal = false;
    while i + 3 < buf.len() {
        if buf[i] == 0 && buf[i + 1] == 0 {
            let sc_len = if buf[i + 2] == 1 {
                Some(3usize)
            } else if i + 4 < buf.len() && buf[i + 2] == 0 && buf[i + 3] == 1 {
                Some(4usize)
            } else {
                None
            };
            if let Some(len) = sc_len {
                let nal_idx = i + len;
                if nal_idx >= buf.len() {
                    paused_at_incomplete_nal = true;
                    break;
                }
                let nal_type = buf[nal_idx] & 0x1F;
                let is_vcl = nal_type == 1 || nal_type == 5;
                let is_param_or_aud = nal_type == 6 || nal_type == 7 || nal_type == 8 || nal_type == 9;
                if scanner.saw_vcl && is_param_or_aud {
                    cut = Some(i);
                    break;
                }
                if scanner.saw_vcl && is_vcl {
                    if let Some(first_mb) = read_first_mb_in_slice(&buf[nal_idx + 1..]) {
                        if first_mb == 0 {
                            cut = Some(i);
                            break;
                        }
                    } else {
                        // Incomplete slice header at tail of buffer; resume at this start code.
                        paused_at_incomplete_nal = true;
                        break;
                    }
                }
                if nal_type == 5 {
                    scanner.is_key = true;
                    scanner.saw_vcl = true;
                } else if nal_type == 1 {
                    scanner.saw_vcl = true;
                }
                i += len;
                continue;
            }
        }
        i += 1;
    }
    let Some(end) = cut else {
        scanner.cursor = if paused_at_incomplete_nal {
            i
        } else {
            buf.len().saturating_sub(4).max(scanner.cursor)
        };
        return None;
    };
    if end == 0 {
        return None;
    }
    let was_key = scanner.is_key;
    let au: Vec<u8> = buf.drain(..end).collect();
    *scanner = AuScanner::default();
    Some((au, was_key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_annexb_idr_and_delta_access_units() {
        let mut buf = Vec::new();
        buf.extend_from_slice(&[0, 0, 0, 1, 0x67, 0x42, 0x00, 0x1F]);
        buf.extend_from_slice(&[0, 0, 0, 1, 0x68, 0xCE, 0x3C, 0x80]);
        buf.extend_from_slice(&[0, 0, 0, 1, 0x65, 0x88, 0x84, 0x00]);
        buf.extend_from_slice(&[0, 0, 0, 1, 0x41, 0x9A, 0x22, 0x11]);
        buf.extend_from_slice(&[0, 0, 0, 1, 0x41, 0x9A, 0x33, 0x22]);

        let (au1, key1) = pop_access_unit(&mut buf).expect("first AU");
        assert!(key1);
        assert_eq!(au1.len(), 24);
        let (au2, key2) = pop_access_unit(&mut buf).expect("second AU");
        assert!(!key2);
        assert_eq!(au2.len(), 8);
    }

    #[test]
    fn merges_multi_slice_access_units_until_first_mb_zero() {
        let mut buf = Vec::new();
        // IDR slice 1: first_mb_in_slice = 0 (0x80 => leading '1')
        buf.extend_from_slice(&[0, 0, 0, 1, 0x65, 0x80, 0x11]);
        // IDR slice 2: first_mb_in_slice = 1 (0x40 => 0 1 0 => 2-1+0 = 1)
        buf.extend_from_slice(&[0, 0, 0, 1, 0x65, 0x40, 0x22]);
        // Next P-frame slice 1: first_mb_in_slice = 0 (0x80)
        buf.extend_from_slice(&[0, 0, 0, 1, 0x41, 0x80, 0x33]);
        // Terminator start code
        buf.extend_from_slice(&[0, 0, 0, 1, 0x41, 0x80, 0x44]);

        let (au1, key1) = pop_access_unit(&mut buf).expect("multi-slice IDR AU");
        assert!(key1);
        assert_eq!(au1.len(), 14);
        let (au2, key2) = pop_access_unit(&mut buf).expect("delta AU");
        assert!(!key2);
        assert_eq!(au2.len(), 7);
    }

    #[test]
    fn trim_to_last_start_code_preserves_tail_nal() {
        let mut buf = vec![0xAA; 100];
        buf.extend_from_slice(&[0, 0, 0, 1, 0x65, 0x80, 0x55]);
        trim_to_last_start_code(&mut buf);
        assert_eq!(buf, vec![0, 0, 0, 1, 0x65, 0x80, 0x55]);
    }

    #[test]
    fn find_ffmpeg_does_not_panic_or_spawn_console() {
        let _ = find_ffmpeg();
    }
}
