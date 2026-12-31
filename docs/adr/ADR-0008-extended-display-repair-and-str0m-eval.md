# ADR-0008 — P0 Extended Display Architectural Repair, Upstream Provenance Correction & `str0m` Evaluation

**Status:** Accepted  
**Supersedes:** Corrections to `ADR-0006` / `ADR-0007` claims regarding `SecondScrn` availability and `str0m` evaluation.

## 1. Provenance Corrections (Actual Cloned Repositories)
- **`niposch/SecondScrn`** — **Public, MIT License** (Copyright (c) 2026 SecondScrn contributors).  
  Cloned & inspected at commit **`b696529acbbee63832884865eff18857691852b1`**. Contains complete Rust 2024 + Windows (`WGC`, D3D11 NV12 shader, `Media Foundation` async HW MFT, `MttVDD` CCD control, `MAX_OWN_ENTRIES = 4`), `str0m` 0.24.1 WebRTC transport (`crates/transport`), Annex-B helpers (`crates/graphics/src/bitstream.rs`), and Android NDK `AMediaCodec` client (`crates/android-client`).
  - **Directly adapted into Unify:** `apps/windows/src-tauri/src/bitstream.rs` (`nal_units`, `is_h264_keyframe`, `has_h264_parameter_sets`, `extract_h264_parameter_sets`, `strip_h264_delimiters`, `ensure_h264_parameter_sets` — full MIT notice preserved).
  - **Target next phase:** Replace `ffmpeg.exe` capture pipe with `SecondScrn`'s zero-copy `WGC → D3D11 → MF async MFT` pipeline and adopt `str0m` DTLS-SRTP/UDP media plane alongside `PeerRuntime` pinned mutual-TLS 1.3 control plane.
- **`fahrulseptiana/android-virtual-display`** — **Public, MIT License** (Copyright (c) 2026 fahrulseptiana).  
  Cloned & inspected at commit **`b8372a46ec6ce9ccd41886c1d0ebfcdb22a72d5b`**. Contains DXGI Desktop Duplication (`crates/vd-host/src/dxgi.rs`), Media Foundation encoder activation (`crates/vd-host/src/encoder/media_foundation.rs`), and Android `MediaCodec` client (`crates/vd-client`).

## 2. Five Confirmed P0 Defects Fixed in Unify
1. **Clock-skew rejection (`crates/unify-core/src/peer_runtime/media.rs`):** `valid_request()` previously rejected any `expires_at_ms > receiver_now + 120_000`. If a phone's wall clock was even 1 ms ahead of the PC's, **every Android-initiated Extend Display request failed with `ERROR_CODE_INVALID_ARGUMENT`**. Fixed with `±5 min` `MAX_CLOCK_SKEW_MS` validation and immediate local expiry normalization (`receiver_now + 120_000`).
2. **Error classification & redacted reason loss (`crates/unify-core/src/peer_runtime.rs`):** `write_operation_result()` previously discarded `error.to_string()`, and `read_operation_result()` mapped `InvalidArgument`, `NotFound`, `Busy`, `Expired`, `Offline`, etc. into `TransientIo`. Fixed to preserve redacted diagnostic detail (220 char cap, control chars stripped) and map all 17 `v1::ErrorCode` variants faithfully.
3. **Premature virtual monitor & capture on `PendingApproval` (`apps/windows/src-tauri/src/main.rs`):** `start_extended_display()` previously extended Windows displays before Android approved or opened a `Surface`. Fixed with a coordinated state machine that sends `offer_extended_display()` first and **waits for authenticated `display_ready:<session_id>` from the owning viewer peer** (without bypassing `"input"` permission for real input) before activating the virtual monitor or starting capture.
4. **Silent capture/transmission failures (`apps/windows/src-tauri/src/display_capture.rs`):** Previously returned `Ok(())` on `stdout.read` EOF/error or send failure and discarded FFmpeg stderr/exit code. Now tracks `CaptureDiagnostics`, enforces `SecondScrn` SPS+PPS hygiene on every IDR frame, returns explicit errors with stderr/exit code/geometry, and exposes `get_display_session_diagnostics` + **Copy session diagnostics** UI button.
5. **Pre-first-frame Android hang (`apps/android/app/src/main/java/org/unify/app/media/UnifyDisplayViewerActivity.kt`):** Previously only detected inactive sessions when `framesRendered > 0`. Now implements explicit `PENDING → STARTING → BUFFERING → ACTIVE → FAILED | STOPPED` states, sends `display_ready:<session_id>` after `MediaCodec.start()`, polls `nativeMediaSessionState` / `nativeMediaSessionError` before the first frame, enforces a 25 s startup deadline, and offers **Retry / Close**.

## 3. Measured Comparative Media Transport Evidence (`str0m` WebRTC vs TCP/TLS)
The earlier rejection of `str0m` ("duplicates mutual TLS") is **retracted**. `SecondScrn` cleanly pairs pinned mutual-TLS 1.3 (control, identity, pairing, signaling) with **`str0m` WebRTC DTLS-SRTP/UDP** (real-time video). Running `SecondScrn`'s real `crates/transport` tests directly on this Windows 11 PC produced:
- `loopback` (`h264_frames_arrive_intact`, `keyframe_requests_reach_the_sender`, `closing_the_sender_closes_the_receiver`): **3/3 PASS** (`19.91s`).
- `impairment` (**6/6 PASS**, `20.33s`):
  - `baseline_without_impairment`: **299 frames**, **`0` sender queue drops**, **`17.77 ms` RTT**, `0.0%` loss, `1.53 MB`, `0` NACKs, `0` PLIs.
  - `random_loss_is_repaired`: **`0` sender queue drops**, NACK/RTX repairs packet loss without TCP head-of-line stalling.
  - `burst_loss_recovers_through_keyframes`: **267 frames**, `14` gaps, `19` NACKs, `3` PLIs, `7` keyframes, `2.17%` loss, **`0` sender queue drops**.
  - `delay_and_jitter_are_tolerated_and_visible_in_rtt`: **PASS**.
  - `bottleneck_shows_up_as_loss_or_delay`: **PASS**.
  - `temporary_outage_interrupts_and_resumes`: outage detected cleanly (`15.60s`) & resumed.

**Decision:** Adopt `str0m` DTLS-SRTP/UDP as the target real-time video transport for Unify's extended display and screen mirroring while keeping `PeerRuntime` pinned mutual-TLS 1.3 for identity, pairing, permissions, SDP signaling, and reliable file/clipboard/control traffic.
