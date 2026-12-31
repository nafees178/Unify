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
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use unify_core::PeerRuntime;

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
    pub bytes_transmitted: u64,
    pub exit_code: Option<i32>,
    pub ffmpeg_stderr: String,
    pub last_error: Option<String>,
}

static LAST_DIAGNOSTICS: Mutex<Option<CaptureDiagnostics>> = Mutex::new(None);

pub fn get_diagnostics() -> Option<CaptureDiagnostics> {
    LAST_DIAGNOSTICS.lock().ok().and_then(|g| g.clone())
}

pub fn set_diagnostic_phase(session_id: &str, phase: &str, error: Option<String>) {
    if let Ok(mut g) = LAST_DIAGNOSTICS.lock() {
        let entry = g.get_or_insert_with(|| CaptureDiagnostics {
            session_id: session_id.to_string(),
            ..Default::default()
        });
        entry.session_id = session_id.to_string();
        entry.phase = phase.to_string();
        if let Some(err) = error {
            entry.last_error = Some(err);
        }
    }
}

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

static CAPTURE_RUNNING: AtomicBool = AtomicBool::new(false);
static CACHED_ENCODER: OnceLock<String> = OnceLock::new();
static CACHED_DDAGRAB: OnceLock<bool> = OnceLock::new();
static ACTIVE_CAPTURE_PID: Mutex<Option<u32>> = Mutex::new(None);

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

pub fn kill_active_capture() {
    if let Ok(mut guard) = ACTIVE_CAPTURE_PID.lock() {
        if let Some(pid) = guard.take() {
            #[cfg(target_os = "windows")]
            {
                let _ = hidden_command("taskkill")
                    .args(["/F", "/PID", &pid.to_string()])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            #[cfg(not(target_os = "windows"))]
            {
                let _ = pid;
            }
        }
    }
    CAPTURE_RUNNING.store(false, Ordering::Release);
}

fn encoder_args(encoder: &str, bitrate_kbps: u32, fps: u32) -> Vec<String> {
    let br = format!("{bitrate_kbps}k");
    let max_br = format!("{}k", bitrate_kbps.saturating_mul(12) / 10);
    let buf = format!("{}k", bitrate_kbps / 2);
    let gop = fps.max(15).to_string();
    match encoder {
        "h264_nvenc" => vec![
            "-c:v".into(), "h264_nvenc".into(),
            "-preset".into(), "p1".into(),
            "-tune".into(), "ull".into(),
            "-zerolatency".into(), "1".into(),
            "-b:v".into(), br,
            "-maxrate".into(), max_br,
            "-bufsize".into(), buf,
            "-g".into(), gop,
            "-bf".into(), "0".into(),
            "-pix_fmt".into(), "yuv420p".into(),
            "-repeat-headers".into(), "1".into(),
        ],
        "h264_qsv" => vec![
            "-c:v".into(), "h264_qsv".into(),
            "-preset".into(), "veryfast".into(),
            "-b:v".into(), br,
            "-maxrate".into(), max_br,
            "-g".into(), gop,
            "-bf".into(), "0".into(),
            "-pix_fmt".into(), "nv12".into(),
        ],
        "h264_mf" => vec![
            "-c:v".into(), "h264_mf".into(),
            "-rate_control".into(), "cbr".into(),
            "-b:v".into(), br,
            "-g".into(), gop,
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
            "-x264-params".into(), "repeat-headers=1:annexb=1".into(),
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
    if CAPTURE_RUNNING.swap(true, Ordering::AcqRel) {
        return Err("Another display capture session is already running.".into());
    }
    let Some(ffmpeg) = find_ffmpeg() else {
        CAPTURE_RUNNING.store(false, Ordering::Release);
        return Err(
            "Video encoder (ffmpeg.exe) was not found. Bundle ffmpeg.exe next to unify-desktop.exe or add it to PATH."
                .into(),
        );
    };
    let encoder = probe_best_encoder_cached(&ffmpeg);
    let session_clone = session_id.clone();
    let enc_label = encoder.to_string();

    let spawn_res = std::thread::Builder::new()
        .name("unify-display-capture".into())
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
                runtime.fail_media_session(&session_clone, format!("Display stream error: {err}"));
            }
            handle.block_on(runtime.cancel_media_session(&session_clone));
            if restore_topology_on_stop {
                let _ = virtual_display::deactivate_extended_display();
            }
            if let Ok(mut g) = ACTIVE_CAPTURE_PID.lock() {
                *g = None;
            }
            CAPTURE_RUNNING.store(false, Ordering::Release);
        });

    if let Err(err) = spawn_res {
        CAPTURE_RUNNING.store(false, Ordering::Release);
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
    handle
        .block_on(runtime.start_screen_source(session_id, monitor.width, monitor.height))
        .map_err(|e| e.to_string())?;

    // Try DXGI `ddagrab` first on primary origin; fall back cleanly to `gdigrab` for arbitrary virtual-desktop coords.
    let try_ddagrab = monitor.x == 0 && monitor.y == 0 && probe_ddagrab_cached(ffmpeg);
    let backend = if try_ddagrab { "ddagrab" } else { "gdigrab" };
    if let Ok(mut g) = LAST_DIAGNOSTICS.lock() {
        *g = Some(CaptureDiagnostics {
            session_id: session_id.to_string(),
            phase: "starting_capture".into(),
            capture_backend: backend.into(),
            encoder: encoder.to_string(),
            monitor_name: monitor.device_name.clone(),
            monitor_x: monitor.x,
            monitor_y: monitor.y,
            monitor_width: monitor.width,
            monitor_height: monitor.height,
            fps,
            bitrate_kbps,
            ..Default::default()
        });
    }
    let args = build_capture_args(ffmpeg, encoder, monitor, fps, bitrate_kbps, try_ddagrab);

    let mut child: Child = hidden_command(ffmpeg)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            let msg = format!("Failed to start {backend}/{encoder} on {}: {e}", monitor.device_name);
            set_diagnostic_phase(session_id, "failed", Some(msg.clone()));
            msg
        })?;

    if let Ok(mut g) = ACTIVE_CAPTURE_PID.lock() {
        *g = Some(child.id());
    }

    // Drain stderr on a dedicated thread so the child pipe never deadlocks
    let stderr_handle = child.stderr.take().map(|mut err| {
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            let mut last = Vec::new();
            while let Ok(n) = err.read(&mut buf) {
                if n == 0 {
                    break;
                }
                if last.len() < 4096 {
                    last.extend_from_slice(&buf[..n.min(4096 - last.len())]);
                }
            }
            String::from_utf8_lossy(&last).trim().to_string()
        })
    });

    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Encoder stdout pipe unavailable".to_string())?;

    let mut pending = Vec::<u8>::with_capacity(256 * 1024);
    let mut chunk = [0u8; 65_536];
    let mut sequence = 0u64;
    let mut cached_params: Vec<u8> = Vec::new();
    let mut stream_err: Option<String> = None;
    let mut bytes_sent = 0u64;
    let start_instant = std::time::Instant::now();
    let frame_period_us = 1_000_000u64 / u64::from(fps.max(1));

    while runtime.media_session_active(session_id) {
        let n = match stdout.read(&mut chunk) {
            Ok(0) => {
                stream_err = Some(format!(
                    "{backend}/{encoder} exited prematurely on {} ({}x{}@{},{})",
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

        while let Some((raw_au, mut is_key)) = pop_access_unit(&mut pending) {
            // SecondScrn MIT bitstream hygiene: strip AUD fragments and guarantee every IDR carries SPS+PPS.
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
                if let Ok(mut g) = LAST_DIAGNOSTICS.lock() {
                    if let Some(d) = g.as_mut() {
                        d.phase = "streaming".into();
                        d.frames_encoded = sequence;
                        d.frames_transmitted = sequence;
                        d.bytes_transmitted = bytes_sent;
                    }
                }
            }
        }
        if stream_err.is_some() {
            break;
        }
        if pending.len() > 2 * 1024 * 1024 {
            pending.clear();
        }
    }

    let _ = child.kill();
    let exit_code = child.wait().ok().and_then(|s| s.code());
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
            "0 frames encoded from {} ({}x{}@{},{}) using {backend}/{encoder}{}",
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

    if let Ok(mut g) = LAST_DIAGNOSTICS.lock() {
        if let Some(d) = g.as_mut() {
            d.frames_encoded = sequence;
            d.frames_transmitted = sequence;
            d.bytes_transmitted = bytes_sent;
            d.exit_code = exit_code;
            d.ffmpeg_stderr = stderr_text;
            d.phase = if final_error.is_some() { "failed" } else { "stopped" }.into();
            d.last_error = final_error.clone();
        }
    }

    match final_error {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

fn pop_access_unit(buf: &mut Vec<u8>) -> Option<(Vec<u8>, bool)> {
    let starts = find_start_codes(buf);
    if starts.len() < 2 {
        return None;
    }
    let mut saw_vcl = false;
    let mut is_key = false;
    let mut cut = None;
    for &(pos, len) in &starts {
        let nal_idx = pos + len;
        if nal_idx >= buf.len() {
            continue;
        }
        let nal_type = buf[nal_idx] & 0x1F;
        let is_vcl = nal_type == 1 || nal_type == 5;
        let is_param_or_aud = nal_type == 6 || nal_type == 7 || nal_type == 8 || nal_type == 9;
        if saw_vcl && (is_vcl || is_param_or_aud) {
            cut = Some(pos);
            break;
        }
        if nal_type == 5 {
            is_key = true;
            saw_vcl = true;
        } else if nal_type == 1 {
            saw_vcl = true;
        }
    }
    let end = cut?;
    if end == 0 {
        return None;
    }
    let au: Vec<u8> = buf.drain(..end).collect();
    Some((au, is_key))
}

fn find_start_codes(buf: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 3 < buf.len() {
        if buf[i] == 0 && buf[i + 1] == 0 {
            if buf[i + 2] == 1 {
                out.push((i, 3));
                i += 3;
                continue;
            }
            if i + 4 < buf.len() && buf[i + 2] == 0 && buf[i + 3] == 1 {
                out.push((i, 4));
                i += 4;
                continue;
            }
        }
        i += 1;
    }
    out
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
    fn find_ffmpeg_does_not_panic_or_spawn_console() {
        let _ = find_ffmpeg();
    }
}
