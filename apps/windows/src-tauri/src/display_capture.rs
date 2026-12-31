//! Real Windows extended-monitor / desktop capture & hardware H.264 Annex-B encoder pipeline.
//!
//! Probes available hardware H.264 encoders in preference order:
//!   1. `h264_nvenc` (NVIDIA NVENC — zero/low CPU overhead)
//!   2. `h264_qsv` (Intel Quick Sync Video)
//!   3. `h264_mf` (Windows Media Foundation hardware/system MFT)
//!   4. `libx264` (low-latency software fallback: `-preset ultrafast -tune zerolatency`)
//!
//! Captures the exact monitor rectangle `(x, y, width, height)` via `gdigrab`, parses
//! Annex-B access units (splitting on IDR/SPS/PPS boundaries), and pushes them over the
//! authenticated `PeerRuntime` media channel. Safely tears down the encoder and restores
//! the original Windows display topology on stop, error, or disconnect.

use crate::virtual_display;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use unify_core::PeerRuntime;

static CAPTURE_RUNNING: AtomicBool = AtomicBool::new(false);

pub fn find_ffmpeg() -> Option<std::path::PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let bundled = dir.join("ffmpeg.exe");
            if bundled.exists() {
                return Some(bundled);
            }
        }
    }
    if let Ok(output) = Command::new("where").arg("ffmpeg").output() {
        if output.status.success() {
            let first = String::from_utf8_lossy(&output.stdout)
                .lines()
                .next()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(std::path::PathBuf::from);
            if first.is_some() {
                return first;
            }
        }
    }
    None
}

pub fn probe_best_encoder(ffmpeg: &std::path::Path) -> &'static str {
    let output = match Command::new(ffmpeg).args(["-hide_banner", "-encoders"]).output() {
        Ok(o) => o,
        Err(_) => return "libx264",
    };
    let list = String::from_utf8_lossy(&output.stdout);
    // Probe whether nvenc/qsv actually initialize on this GPU (quick 2-frame null test)
    for enc in ["h264_nvenc", "h264_qsv", "h264_mf", "libx264"] {
        if !list.contains(enc) {
            continue;
        }
        let ok = Command::new(ffmpeg)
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
            return enc;
        }
    }
    "libx264"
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

/// Starts a real Windows monitor capture + hardware H.264 stream to the paired Android device.
/// If `restore_topology_on_stop` is true, safely returns Windows to internal display on exit.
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
    let encoder = probe_best_encoder(&ffmpeg);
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
            CAPTURE_RUNNING.store(false, Ordering::Release);
        });

    if let Err(err) = spawn_res {
        CAPTURE_RUNNING.store(false, Ordering::Release);
        return Err(format!("Failed to launch capture thread: {err}"));
    }
    Ok(enc_label)
}

#[allow(clippy::too_many_arguments)]
fn run_capture_loop(
    ffmpeg: &std::path::Path,
    encoder: &str,
    runtime: &PeerRuntime,
    handle: &tokio::runtime::Handle,
    session_id: &str,
    monitor: &virtual_display::DisplayInfo,
    fps: u32,
    bitrate_kbps: u32,
) -> Result<(), String> {
    // Open the authenticated media stream first so the receiver is ready for keyframes.
    handle
        .block_on(runtime.start_screen_source(session_id, monitor.width, monitor.height))
        .map_err(|e| e.to_string())?;

    let mut args = vec![
        "-hide_banner".to_string(),
        "-loglevel".to_string(), "error".to_string(),
        "-fflags".to_string(), "nobuffer".to_string(),
        "-f".to_string(), "gdigrab".to_string(),
        "-framerate".to_string(), fps.to_string(),
        "-offset_x".to_string(), monitor.x.to_string(),
        "-offset_y".to_string(), monitor.y.to_string(),
        "-video_size".to_string(), format!("{}x{}", monitor.width, monitor.height),
        "-draw_mouse".to_string(), "1".to_string(),
        "-i".to_string(), "desktop".to_string(),
    ];
    args.extend(encoder_args(encoder, bitrate_kbps, fps));
    args.extend([
        "-f".to_string(), "h264".to_string(),
        "pipe:1".to_string(),
    ]);

    let mut child: Child = Command::new(ffmpeg)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to start {encoder}: {e}"))?;

    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Encoder stdout pipe unavailable".to_string())?;

    let mut pending = Vec::<u8>::with_capacity(256 * 1024);
    let mut chunk = [0u8; 65_536];
    let mut sequence = 0u64;
    let start_instant = std::time::Instant::now();
    let frame_period_us = 1_000_000u64 / u64::from(fps.max(1));

    while runtime.media_session_active(session_id) {
        let n = match stdout.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => break,
        };
        pending.extend_from_slice(&chunk[..n]);

        // Extract complete Annex-B access units when we see the next start code for a slice NAL
        while let Some((au, is_key)) = pop_access_unit(&mut pending) {
            let ts_us = start_instant
                .elapsed()
                .as_micros()
                .min(u128::from(u64::MAX)) as u64;
            let ts = ts_us.max(sequence * frame_period_us);
            if handle
                .block_on(runtime.send_screen_packet(session_id, sequence, ts, is_key, au))
                .is_err()
            {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(());
            }
            sequence += 1;
        }
        // Cap runaway buffer if stream lacks start codes
        if pending.len() > 2 * 1024 * 1024 {
            pending.clear();
        }
    }

    let _ = child.kill();
    let _ = child.wait();
    Ok(())
}

/// Scans an Annex-B byte buffer for NAL start codes (`00 00 01` or `00 00 00 01`),
/// groups SPS/PPS/SEI with their following IDR or non-IDR slice, and returns `(access_unit, is_keyframe)`.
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
        // SPS + PPS + IDR
        buf.extend_from_slice(&[0, 0, 0, 1, 0x67, 0x42, 0x00, 0x1F]);
        buf.extend_from_slice(&[0, 0, 0, 1, 0x68, 0xCE, 0x3C, 0x80]);
        buf.extend_from_slice(&[0, 0, 0, 1, 0x65, 0x88, 0x84, 0x00]);
        // Next delta frame + trailing boundary
        buf.extend_from_slice(&[0, 0, 0, 1, 0x41, 0x9A, 0x22, 0x11]);
        buf.extend_from_slice(&[0, 0, 0, 1, 0x41, 0x9A, 0x33, 0x22]);

        let (au1, key1) = pop_access_unit(&mut buf).expect("first AU");
        assert!(key1);
        assert_eq!(au1.len(), 24);
        let (au2, key2) = pop_access_unit(&mut buf).expect("second AU");
        assert!(!key2);
        assert_eq!(au2.len(), 8);
    }
}
