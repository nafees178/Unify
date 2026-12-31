# ADR-0005: Reuse-First Strategy for Virtual Drivers and Realtime Media

## Status
Accepted (evaluation complete; integration gated on user authorization for system-wide driver install)

## Context
Custom IddCx virtual display, SysVAD virtual microphone, and VHF virtual gamepad drivers require WDK development, HLK testing, EV code signing, and WHCP certification. Implementing these from scratch slows delivery of core ecosystem functionality.

## Verified Upstream Candidates

| Project | License | Role | Signing / Status | Decision |
|---|---|---|---|---|
| `VirtualDrivers/Virtual-Display-Driver` | MIT | Windows virtual monitor (IddCx) | Signed via SignPath.io (not WHQL); controlled via named pipe `\\.\pipe\MTTVirtualDisplayPipe` | **Adopt as optional unmodified component** once user authorizes installation and package integrity is verified on target Windows 11/10 builds |
| `VirtualDrivers/Virtual-Driver-Control` | MIT (repo) / check binary notices | Companion UI / topology helper | Wraps named-pipe & XML config | **Reference only** — Unify should speak directly to the named pipe from `apps/windows/src-tauri` |
| `niposch/SecondScrn` | Check repo license before copying | Shared Rust + WinUI/Compose extended display | Reference architecture | **Architectural reference** for WGC + Media Foundation + MediaCodec + pen return path |
| `algesten/str0m` | MIT | Sans I/O Rust WebRTC stack | Pure Rust, actively maintained, no `libwebrtc` binary bloat | **Preferred upgrade path** over raw TLS packets to eliminate head-of-line blocking for video/audio |

## Security & Licensing Rules
- Never disable Windows Driver Signature Enforcement, Secure Boot, or HVCI.
- Never install untrusted certificates or modify signed upstream binaries.
- Never copy code without verifying its exact license compatibility with AGPL-3.0-or-later.
- Keep all signaling, identity, and per-peer authorization inside the existing authenticated `PeerRuntime`.
- Gate any system-wide driver installation behind explicit user confirmation in **Settings > System Components**.
