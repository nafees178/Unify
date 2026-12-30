# Unify — Master implementation plan

**Engineering design baseline · 30 December 2026 · Draft 1.0**  
**Source of truth:** `Unify-Product-Specification(1).md`, §§1–11 (24 modules).  
**Status:** proposed design, not implemented software; official documentation reviewed, no hardware, driver, performance, packaging or store-approval tests have been performed.

## 1. Executive summary and recommended MVP

Unify is a local-first personal-device ecosystem, not a transfer utility with unrelated add-ons. Its stable product boundary is a trusted peer network with reusable storage, transfer, realtime media, input, permission and event services. Windows and Android are equal peers; a phone can communicate with a tablet while the PC is off. The same connection can support documents, state replication, a live display and approved workflows without creating separate trust systems. All capture and remote interaction are visible, time-bounded and owner-approved. Core features need neither an account nor internet.

**Decision:** use a Rust shared domain/network core, Windows Tauri 2 desktop UI with React/TypeScript and a per-user Rust agent, native Kotlin/Jetpack Compose Android UI and services, small native C++ Windows media/driver components, SQLite, TLS 1.3, and versioned Protobuf. Initially ship TLS/TCP with physically separate control and bulk sockets; use WebRTC for realtime media and consider QUIC after benchmarks. Build a genuine IddCx virtual monitor as a parallel flagship workstream, not a stretched version of screen mirroring. Keep the driver an independently installed and independently released component. Never require root, ADB, unsigned drivers, disabling security, or broad unreviewed access for consumers.

### 1.1 Scope and assumptions

| Area | Initial decision / assumption | Release criterion |
|---|---|---|
| Windows | Windows 11 x64, currently serviced editions/builds; baseline test 24H2 and newer if still serviced at release; ARM64 later. | Test current servicing matrix. Windows 10 22H2 is legacy: general updates ended 14 Oct 2025 [W01]; only optional compatibility for appropriately supported/ESU/LTSC machines after testing, no security-support promise. |
| Android | minSdk 29 (Android 10), initially certify API 33–37 as hardware permits; compile/target API 37 if stable toolchain verified; otherwise target at least API 36 as required for current Play submissions [A01]. | Test minimum API as well; Android 17 LAN permission support is mandatory at target 37 [A02]. Do not artificially hold old target SDK for permissions. |
| Hardware | Assumption: Windows PC, Android phone, Android tablet, routable Wi-Fi; access to a dedicated driver test PC/VM and hardware GPU later. | Inventory exact OS build, OEM, GPU, Wi-Fi, Bluetooth, codecs, storage providers, stylus. No hardware is assumed to have been obtained. |
| Team | Unknown; assume intermediate programming and novice native/driver skills. | Solo part-time 12–20 h/week, or small team of 3–4 at 15–25 h/week each, planning scenarios only. |
| Distribution | GitHub source/releases; Android signed APK, Play if policy-compliant; Windows signed desktop installer and optional separately signed drivers. | Verify signing eligibility and budget before committing driver dates. No budget or team is invented. |
| Data | Local peer-specific data and explicitly selected resources only. | Offline smoke test, privacy audit, export/clear/revoke. |
| Other OS | Linux/macOS future; iOS/iPadOS conditional. | Platform adapter feasibility review, not feature parity promises. |

### 1.2 First release: useful ecosystem, not a demo

- Foundation: secure onboarding, pairing, QR/manual address, network diagnostics, capabilities/permissions, reconnect, tray, Android share target, settings, offline state and update-safe persistence.
- M01: file/text/link sharing, resumable multi-GB transfer, transfer queue and safe destinations; phone↔tablet without PC. Directory picker and multi-recipient jobs included if release gates pass; remote browsing and advanced tuning in next iteration.
- M03: manual text/link clipboard both ways; Windows auto-send optionally when unlocked and explicitly allowed; Android foreground/manual receive. Never advertise unrestricted Android auto-read.
- M05: allowlisted notification mirror, updates/removal and supported reply prototype; keep sensitive fields out, default no retained content. Ship reply only after validation.
- M16: availability, battery/charging and basic connection quality; M20: durable personal notes/inbox with offline delivery; optional M13 URL handoff uses same primitive.
- Stretch vertical slice: genuine IddCx monitor prototype with 720p/30 video, optional touch if signed/tested. If driver distribution is not ready, keep this clearly labeled lab work, not shipped. A separate consented mirror demo is useful but not the flagship claim.

**Release gate:** 2 GB interruption/restart/hash, 1,000-file mixed transfer, three-device P2P topology, revocation and permission-denial tests, signed install/uninstall, no unexpected sensitive sessions, repeatable build, accessibility and documented limitations. A solo beginner should narrow optional subfeatures rather than waive gates.

### 1.3 Status vocabulary and traceability

`Planned` = supported design, no implementation; `Conditional` = documented API but environment/permission/consumer dependent; `Experimental` = unresolved integration or distribution, disabled/not advertised until gate; `Unsupported` = no approved route in initial product; `Future` = explicitly deferred. P0–P3 retain PRD priority, R0–R6 are proposed delivery stages, not evidence of support. The catalogue in §8 covers each module, and Appendix A maps individual PRD requirements to work packages and preserves every settings list. Every item must receive an issue and acceptance evidence before a supported claim.

## 2. Verified platform feasibility and decisions

Official references [Axx], [Wxx], [Lxx] are linked in §12. The documentation establishes available interfaces and restrictions; it cannot establish device-specific compatibility, actual license compliance or store acceptance. The following decisions deliberately separate documented fact from proposed design.

| Capability | Documentation finding | Unify route, fallback and ship decision |
|---|---|---|
| LAN/discovery | Android 17 target 37 requires runtime ACCESS_LOCAL_NETWORK for broad LAN access or system-mediated selection; Android 16 introduced opt-in protection [A02]. | NsdManager/DNS-SD or platform mDNS, explicit permission, foreground discovery, manual address with authentication; blocked LAN/isolation cannot be fixed by address. Strong conditional on network/permission. |
| Android background | FGS types have specific prerequisites; background start and while-in-use limits apply; target 35+ dataSync/mediaProcessing background budgets (6h/24h each), Android 16 job quotas [A03–A05]. | User-started visible connected-device service only for genuine eligible interactions; UIDT jobs API 34+ for long user-initiated transfers; WorkManager deferrable backup; checkpoint on timeout, process death; no permanent guarantee. CDM association only if valid use case, not a workaround. |
| Clipboard | Android 10+ read restricted to focused app or default IME [A06]. | Explicit share/paste, activity foreground reads; receive inbox + copy action; optional real keyboard as separate reviewed UX only. Background polling/accessibility workarounds unsupported. Windows AddClipboardFormatListener in user session; respect sensitive markers, no lock sync. |
| Notifications | NLS grants access after user enables it; RemoteInput is app-defined, Android 15 redacts sensitive/OTP notifications for untrusted listeners [A07–A09]. | In-memory opaque action handles, source filtering, no OTP forwarding even if exempt, reply by user only, no history scraping. Native toasts; unsupported reply disabled. |
| Contacts/media/files | SAF grants URI access, not arbitrary paths; provider operations vary [A10]. Play limits broad media/contact permissions; Android 14 selected photo access; policy preview includes Android 17 contact picker [A11]. | Photo/contact picker first where available; scope broad browse/backup only when legitimate approved and opted in; persist grants only where provider supports; no all-files permission. |
| Genuine extended display | IddCx supports remote/indirect display in UMDF; manages monitor arrival/departure, modes, desktop swap chains, PnP/power [W02]. | C++ WDK IDD + D3D11 frames + agent encoder; real extended topology; retail signing gate. Mirroring fallback distinct feature. |
| Driver signing | Dashboard signing options differentiate HLK/certification from attestation; attestation/preproduction options have testing and distribution restrictions; HLK/WHCP is the production qualification route to verify; EV certificate/partner registration documented [W03–W04]. | Confirm publisher eligibility, use qualified Microsoft-signed package, verify Secure Boot/HVCI, select HLK/WHCP production path; no consumer test signing. If unavailable, defer driver and use separate driver-free modules. |
| Windows screen capture | Windows Graphics Capture system picker, capture indications; support query [W05]. | Duplicate/window mode WGC; optional DXGI capture only if documented and explicitly allowed. IddCx swapchain for virtual monitor. Protected capture blocked; no black-frame recovery tricks. |
| Android mirroring | MediaProjection per session consent; target 34+ dedicated FGS, token/virtual display single-use; callbacks for resize/stop [A12]. | MediaProjection→MediaCodec Surface→WebRTC; stop on lock/revoke; reconnect only while existing consent remains valid, otherwise fresh prompt. scrcpy uses debugging context; not normal product path. |
| Android playback audio | PlaybackCapture API (29+) requires projection and RECORD_AUDIO, same user profile, permitted usage and source app policy [A13]. | Separate opt-in audio track; blocked/DRM streams unavailable. No telephony audio via playback capture. |
| Calls and HFP | Default dialer InCallService role requires full call UI duties [A14]; capturing cellular call TX/RX requires privileged access [A15]. Windows HFP profile/headset support [W06–W07] does not establish public HF-role access to a phone. | Native dialer request + permitted call notifications/contacts first. Prototype documented HF role + Bluetooth audio and explicit controls separately. No public general-purpose Windows HF client path established in review. If absent, call audio/handoff unsupported, phone/headset handles call. No reverse engineering OEM Phone Link. |
| SMS/call logs | Play restricted permissions; default handler or reviewed exception; connected-device companion exception is listed in policy preview but no automatic qualification [A16–A17]. | Notification replies separate. Compose via ACTION_SENDTO smsto: with user confirmation; full SMS/log integration separate policy and role gate, no silent send. MMS/RCS/third-party VoIP separate, no private chat extraction. |
| Windows virtual camera | MFCreateVirtualCamera build 22000+; user-mode software source, current-user/all-users access differs; all-users admin [W08]. | C++ MF media source + session-scoped current-user registration; test consumers. Older Windows preview only unless separately reviewed supported legacy route; no claim preview is virtual camera. |
| Windows virtual mic | SysVAD WDM sample demonstrates virtual audio endpoint [W09]; WASAPI playback capture does not create input endpoints. | Optional signed virtual audio driver with bounded PCM bridge, separate release; in-app audio receiver first, external user-installed authorized routing optional only with license/compatibility documentation. No default system endpoint changes. |
| PC playback audio | WASAPI loopback captures rendering endpoint mix [W10]. | Endpoint selection, process-loopback only when supported/validated, Opus/WebRTC to Android. Respect capture restrictions. |
| PC input | SendInput integrity-level limits; synthetic pointer API supports pen/touch [W11–W12]. | Opt-in visible sessions, unlocked normal user desktop only, stop/release on lock/loss. Pen pressure app compatibility gate. Gamepad virtual HID separate signed component [W13]. |
| PC→Android input | Android BluetoothHidDevice makes Android a HID peripheral to a host, not an Android receiver for arbitrary LAN input [A18]. | Prototype documented PC HID peripheral capability and Android native HID host with explicit OS pairing/local consent; if Windows role unavailable, only Android in-app input or Android→PC remote supported. Accessibility not used as general-purpose unrestricted input; any future policy-compliant integration needs separate privacy review and scope. |
| Hotspot | LocalOnlyHotspot creates LAN without internet, requires Nearby Wi-Fi Devices for target 33+; TetheringManager public API 36+ has authorization/provisioning constraints [A19–A20]. | Open settings and guide mobile hotspot; local-only optional distinct mode; validate allowed tethering on hardware/carrier. No silent credential access/activation. |
| Proximity | Windows lock action documented [W14]; network presence/RSSI unreliable. | Warning, debounce, native lock only; no auto unlock; choose conservative defaults. |
| Virtual/USB transports | USB host/accessory role, Wi-Fi Direct and Bluetooth capabilities vary. | First use OS-configured routable USB tether/network (if supported) with same TLS; direct USB protocol, Wi-Fi Direct, BLE/RFCOMM separately gated. Never require ADB in production. |

### 2.1 Early feasibility spike backlog (first 2–4 weeks, in parallel where possible)

Each spike produces a standalone repo branch, build instructions, logs without private content, hardware/OS matrix, actual measurements, ADR and a decision: pass, partial, fail. Timeboxes are engineering effort, not promises. No test-signing relaxation on user systems; use properly provisioned developer-only environment and approved signing route.

| ID / effort | Experiment and pass criteria | Failure decision |
|---|---|---|
| SP01 3–6d | IddCx sample-derived lab on dedicated Windows; monitor appears in Settings; drag real window, capture changing D3D frames; stop/sleep/restart removes it; no orphan window; check signing and HLK requirements. | Separate mirror mode, no extended claim; pursue signing/driver expertise. |
| SP02 1–2d | Android clipboard focused vs background, Android 10/13/17, receive via visible copy, image URI grant expiry; prove no unauthorized reads. | Manual share only; optional IME future. |
| SP03 2d | Test app generates allowlisted notification with RemoteInput; post/update/remove, user reply, expired action/denied/revoked, redacted OTP never forwarded. | View-only or no notification module for unsupported devices. |
| SP04 4–8d | Document Windows HF vs AG role availability, APIs and Bluetooth adapters; consensual ordinary test call, incoming/outgoing control and bidirectional audio through PC only if supported; route handback and stop. Investigate role/policy independently. | Native phone dialer, allowed alert; no call audio or answer claims. |
| SP05 2–4d | MediaProjection consent, app/full display, resize/rotation, secure content black/omitted, stop from OS, screen lock, actual MediaCodec hardware H.264; measure 720p/30. | Foreground view-only lower quality or unsupported. |
| SP06 3–5d | Android 33–37 FGS/UIDT/WorkManager lifecycle, screen off, Doze, OEM battery saver, reboot/force-stop, permission denial, network roam and job quota; record reachability/idle drain. | Foreground/user-started sessions, queued offline, no guaranteed background presence. |
| SP07 3–5d | MF virtual camera color bars → phone feed, current-user registration, reference consumers, no stale frame after stop; install/remove on Windows 11. | Desktop preview; keep system camera feature disabled. |
| SP08 5–10d | SysVAD and virtual HID signing path, enumerate endpoint, controlled PCM/gamepad smoke test, sleep/upgrade/uninstall, HVCI. | In-app mic and no native gamepad. |
| SP09 2–4d | Synthetic pen/touch input on authorized local drawing app, pressure/tilt support, DPI/rotation; no held input on loss; PC HID host/peripheral role feasibility separately. | Mouse/touch subset, no pressure or universal Android control claim. |
| SP10 3–5d | Shared Rust JNI builds arm64/x86_64; pass SAF seekable/nonseekable sources, cancellation, callback threading; TLS interop phone↔tablet; TCP fallback across hotspot. | Keep same wire protocol; native Android core implementation if FFI demonstrably too costly. |
| SP11 3–5d | WebRTC native lib builds Windows/Android, host candidates on offline LAN, negotiated H.264/Opus, texture/surface pipeline and congestion stats; capture→decode measurement. | Reduce resolution/FPS; choose alternate maintained media library by ADR, never invent encryption. |
| SP12 2–3d | SAF directory grants, provider rename/delete/random writes/change detection; photo selected-access and backup; no cloud access assumed. | One-way staged copy only; disable two-way on incapable providers. |
| SP13 2–3d | OS-created mobile hotspot/USB network, client isolation, manual address, permissions, metered status. | LAN only / guided workflow. |

## 3. Architecture decisions and final stack

### 3.1 Comparison

| Choice | Why selected/rejected |
|---|---|
| Rust shared core vs Go | Rust ownership, bounded native memory, static library and strong typed state machines suit streaming and FFI; Go is viable for networking but mobile runtime/FFI overhead and native buffers add complexity. Rust has steeper learning curve; isolate unsafe and use small interfaces. |
| Separate C# + Kotlin cores | Excellent platform API ergonomics, fastest native UI for some teams; duplicates transfer, trust, sync and compatibility logic. Shared protocol allows fallback if FFI fails, but not first choice. |
| Tauri 2 + React vs WinUI 3/.NET vs Electron | Tauri shares Rust, portable later, WebView2 footprint and scoped IPC; native integrations stay outside JS. WinUI excellent Windows accessibility and COM ergonomics but ties UI to Windows; C# wrapper could be future choice. Electron carries Chromium/Node runtime; not needed. |
| Native Android vs Flutter/RN | Kotlin + Compose makes lifecycle/permissions/FGS/media/SAF first-class, fewer cross-platform plugin dependencies. UI duplicated intentionally, shared terminology/design tokens. |
| TLS/TCP vs QUIC | TCP mature and broadly reachable; separate sockets prevent bulk application head-of-line control blocking (same Wi-Fi still shared). QUIC independent streams and mobility attractive but UDP filtering, Android integration and scheduling must be tested. Add optional negotiated QUIC, not a second trust store. |
| WebRTC vs custom UDP | ICE, DTLS-SRTP, RTP/RTCP, congestion/jitter/codec negotiation proven. Avoid rolling media transport, codec or crypto. Native libwebrtc has build cost; libdatachannel lighter but requires own encode/decode/packet pacing integration, fallback candidate. |
| Syncthing vs constrained sync | Syncthing mature MPL-2.0 engine, but separate identity/discovery/jobs plus SAF and lifecycle friction; official Android wrapper discontinued Dec 2024 [L05]. Study protocol/algorithms; initially implement constrained versioned manifests on shared transfer primitives (not cryptography), evaluate optional engine adapter only if scope and UX remain coherent. |

### 3.2 Stack and dependency policy

| Layer | Selected tools / API | Version/verification rule |
|---|---|---|
| Core | Rust stable (edition 2024), Tokio, bytes, tracing, thiserror, serde for config, prost/Protobuf; Rustls + tokio-rustls; rcgen or vetted certificate generator; SHA-256 via audited library | Pin exact tested releases in Cargo.lock and rust-toolchain.toml; no claim of latest versions. Quinn optional [L01]; Rustls source/crypto providers [L02]. |
| FFI | UniFFI Kotlin for commands/events, generated bindings; explicit JNI/NDK fd bridge for bulk streaming, no UI-thread blocking | Verify stable release/Android target matrix; ABI smoke tests; C ABI to native Windows media broker only, no raw pointers over UI IPC. |
| Desktop | Tauri 2, TypeScript, React, Vite, accessible component primitives, TanStack Query for server state, React Flow optional graph editor | Pin npm/pnpm lock, LTS Node and compatible Rust; Tauri MIT/Apache upstream, verify current license and WebView2 distribution. |
| Android | Kotlin, Jetpack Compose, lifecycle ViewModel/Flow, coroutines, AndroidX WorkManager, DataStore only for local UI preferences, CameraX, MediaCodec/AudioRecord, Android Studio | JDK/Gradle/AGP/Kotlin/Compose BOM from compatible official stable matrix; pin version catalog and wrapper, NDK matching Rust cross-compile. |
| DB | SQLite bundled via rusqlite (or equivalent; one owner); optional encrypted sensitive columns via vetted AEAD, keys platform-wrapped; SQLite FTS5 only opt-in non-secret text | One migration chain shared across peers; SQLite WAL/foreign keys, crash-safe tests. No unnecessary network DB/server. |
| Discovery | Android NsdManager; Windows DNS-SD/mDNS library or API (validate IPv6/interface handling); QR ZXing compatible library | Manual IP/hostname; never use discovery as authentication. |
| Media | Native libwebrtc maintained upstream revision built from source or verified reproducible distributions; Windows D3D11, WGC, MF, WASAPI, Android MediaCodec/Camera2/CameraX/AudioTrack; Opus, H.264 first where legal/hardware supported, VP8 fallback | Pin source commit, third-party notices, CVE ownership and binary build provenance. WebRTC is not an encoder guarantee. libdatachannel MPL-2.0 alternate [L03]. |
| Windows native | windows-rs for straightforward Win32/WinRT; C++20 MSVC/WDK/SDK for IddCx/COM MF source/SysVAD/VHF | Match WDK/SDK version and OS runtime support; independent driver builds and release gate. |
| Scanner | CameraX + OpenCV (Apache-2.0 modern releases, verify), Android PdfDocument, optional Tesseract (Apache-2.0, review language data) | Local-only processing; validate codecs/pdf size; no mandatory ML. |
| SDK | Typed RPC and manifest first; WASI/Wasmtime optional restricted runtime, no ambient filesystem/network | Separate capability ABI, license/security/resource review. Native plugins trusted, not sandboxed. |
| Testing | cargo test, proptest, cargo-fuzz, nextest, Vitest/Playwright (UI unit/E2E harness), Android JUnit/Compose instrumentation, Gradle managed devices, Windows UI automation, WDK HLK/Verifier | Hardware CI runner isolated; no real private data. |
| Packaging | WiX/MSI or Tauri NSIS (choose signed NSIS for main app; MSI if enterprise needs later), WebView2 bootstrap/offline path; Android Gradle APK/AAB | Signing keys isolated; verified rollback, update packages signed. |

**Version gate (T00):** record exact registry/version, upstream URL, supported platforms/MSRV, license SPDX, security advisories, binary/codec redistribution, maintenance owner and transitive SBOM before first build. Confirm Tauri/UniFFI/Compose/AGP/NDK/WDK compatibility in CI, not by guessing version numbers. Initial major lines are decisions; exact patch versions and full transitive licensing remain open until reproducible resolution. Upstream repository evidence for Quinn (MIT/Apache), Rustls (permissive options), libdatachannel (MPL), Syncthing Android (MPL/discontinued) reviewed; full selected dependency audit is not completed. Project license recommendation Apache-2.0 for original code, with component-specific notices/obligations and legal review before release; do not relicense copied GPL/MPL code. Check codec patent/distribution rules independently of source-code licenses.

### 3.3 Runtime and trust boundaries

```mermaid
flowchart TB
  subgraph W[Windows interactive user session]
    UI[React/Tauri UI] -->|allowlisted local IPC| AG[Rust agent]
    TR[Tray and consent UI] --> AG
    AG --> DB[(SQLite + protected secrets)]
    AG --> AD[Native Win32/WinRT adapters]
    AG --> MB[C++ media broker]
  end
  subgraph D[Optional privileged driver boundary]
    IDD[UMDF IddCx]
    VA[Virtual mic/HID driver]
  end
  MB <-->|bounded local IPC / frame handles| IDD
  MB <-->|bounded PCM / input interface| VA
  subgraph A[Android phone or tablet process]
    C[Compose UI] --> S[Kotlin service/lifecycle]
    S -->|UniFFI| R[Rust core]
    R --> ADB[(SQLite + Keystore-wrapped keys)]
    S --> N[SAF, media, NLS, OS permissions]
    N --> M[Native WebRTC media adapter]
  end
  AG <-->|TLS control + bulk| R
  MB <-->|WebRTC DTLS-SRTP| M
  R <-->|same protocol; PC not required| P[Other Android peer]
```

- One Windows agent per signed-in user (not SYSTEM). Tray is its lifecycle/consent owner; UI can exit without killing opted-in background activity. Use current-user named pipe ACL, authenticated process identity where possible, message limits and no TCP loopback web API. Driver installer elevation separate from agent. Multi-user sessions isolated; lock/switch stops input/capture. Never give the webview direct filesystem/driver or arbitrary command access; CSP, deny remote origins, narrow Tauri command schemas.
- Android bound services/FGS coordinate lifecycle; native API calls occur on appropriate threads; Rust actor owns network/DB with bounded async queues. NLS is OS-bound, only forwards opted-in events; schedule work on actual permitted lifecycle. Avoid separate Android processes until needed to avoid multiwriter and permission confusion. On process death all sensitive sessions terminate; persistent queues only for durable nonsensitive work.
- Resource owner always authorizes on use. Separate identity, resource grants, local OS permission and active session consent; UI capabilities are hints not enforcement. Each peer has its own DB; no global account/trust inheritance. No server required.
- Bulk handle boundary: resource adapters return opaque handles, stream read/write/seek capability; Android FD duplication/ownership explicit; nonseekable source spool only approved quota or no-resume mode; Rust never interprets content URI as path. Media stays in native surfaces/textures rather than serialized UI messages. C++ brokers use local ACL, bounded buffers, watchdog, restart independently; drivers have no network listener.
- Common interfaces: `IdentityStore`, `DiscoveryProvider`, `PeerTransport`, `ResourceProvider`, `PermissionRegistry`, `ModuleHandler`, `TransferService`, `MediaSession`, `InputSession`, `EventBus`, `JobScheduler`, `SecretStore`, `Clock`, `AuditSink`; structured error and cancellation token. Dependencies point inward: native adapters implement contracts, module services depend on contracts, UI consumes read models. Module manifest includes ID/version/directions, permission/availability reasons, limits and lifecycle hooks. `prepare → authorize → execute → cancel/cleanup`; stop/revoke can preempt every state.

## 4. Feature dependency graph and contracts

```mermaid
flowchart TD
  F[Foundation: identity, discovery, TLS, grants, lifecycle, DB, events] --> T[M01 transfer]
  F --> C[M03 clipboard]
  F --> N[M05 notifications]
  F --> H[M16 health]
  F --> I[M20 inbox]
  F --> R[Realtime session + WebRTC]
  F --> U[Consented input session]
  F --> P[M23 plugin SDK]
  T --> G[M07 gallery]
  T --> S[M09 sync]
  T --> D[M19 scanner]
  T --> O[M13 handoff]
  I --> O
  N --> X[M06 communications]
  R --> V[M02 extended display]
  R --> M[M08 Android mirror]
  R --> K[M10 camera]
  R --> A[M11 mic]
  R --> B[M12 audio]
  U --> V
  U --> M
  U --> Q[M04 universal input]
  U --> J[M14 controller]
  U --> E[M22 stylus]
  V --> E
  C --> Q
  T --> Q
  F --> Y[M15 media control]
  Y --> J
  Y --> O
  A --> K
  B --> V
  B --> M
  H --> L[M18 proximity lock]
  F --> Z[M17 ring]
  F --> W[M21 hotspot]
  P --> AU[M24 automation]
  H --> AU
  S --> AU
  T --> AU
  N --> AU
  G --> AU
  Y --> AU
  L --> AU
  Z --> AU
  V --> AU
  X --> AU
```

Arrows denote dependencies of the specific integration, not mandatory deployment. M24 core can ship before the public SDK and register built-in actions without third-party plugins; M02 basic video does not need input/audio; M08 view-only does not depend on input; M10 camera-only does not depend on microphone; M22 standalone does not require M02. Do not create circular dependency between controllers and media or between handoff and inbox. All modules use Foundation directly even where arrows are omitted. The critical path for first release is identity → pairing → authorization → control transport → durable transfer/inbox → native adapters → packaging. The advanced critical path is IddCx/signing → frame transport → receiver → input mapping → recovery → hardware qualification; it can proceed independently of gallery and notifications. The second advanced path is native media → camera/microphone/audio output registration → consumer app tests. Integrations are capability-gated.

| Shared subsystem | Required interfaces and consumers | Independent acceptance |
|---|---|---|
| Identity/trust | Key generation, fingerprint, pairing approval, revocation epochs; all 24 | MITM/revoked cert rejected, two peers pair without internet |
| Resource grants | `check(peer,scope,resource,operation)`; all 24 | default deny, immediate revoke even with cached session |
| Reliable transport | request, response, durable event, prioritized control, bulk; all | loss/restart recovery, bounded resources |
| Transfer | offer, manifest, chunk, verify, commit; 01/03 images/07/09/13/19/20/04 file drag | 2 GB resume, hash and path safety |
| State replication | per-origin revision, snapshot/delta, tombstones; 05/07/09/15/16/20 | no duplicate or stale update resurrection |
| Realtime | start/approve/negotiate/stop, statistics; 02/08/10/11/12 | visible consent and prompt stop, hardware codec check |
| Input | active-session lease, coordinate transform, release-all, local emergency stop; 02/04/08/14/22 | lock/loss cannot leave pressed keys or remote control |
| Scheduler/event bus | typed events, bounded durable jobs; 07/09/16/18/20/24 | no duplicate action after crash; respects OS limits |
| Native adapters | capability probe, permission check, invoke, cancel; each module | mock contract tests + device-specific integration |

## 5. Protocol, persistence and service contracts

### 5.1 Wire protocol v1

**Network design.** Advertise `_unify._tcp.local` over DNS-SD with minimal TXT fields `v=1`, temporary discovery ID, port, pairing availability; never publish contact, filename, stable private identity or battery metadata. DNS-SD is a hint, not trust. Android uses NsdManager; Windows native DNS-SD or tested mDNS. Manual host/port and QR discovery fallback; bind only enabled LAN interfaces and listen on a user-approved Windows private-network firewall rule; no UPnP, public profile or inbound Internet access. IPv4/IPv6 support including link-local scope IDs; network change cancels old candidates, re-resolves and backoff with jitter (1,2,4… seconds capped at 60; configurable). A user can disable discovery while trusted reconnection remains enabled; disabling networking closes listeners.

**Identity and pairing.** Per-install signing/TLS keypair (P-256 or Ed25519 depending on tested TLS library/platform). Store private key in encrypted local key blob protected by DPAPI CurrentUser on Windows or Android Keystore-wrapped AEAD key; if hardware signing via platform API is available implement separate signer, do not claim all keys hardware-backed. Public-key SPKI SHA-256 fingerprint is canonical peer identity; device label is mutable and untrusted. Unpaired connection accepts only a tightly rate-limited pairing handshake, never application messages. TLS 1.3 candidate session proves possession of keys; unknown certificate is accepted ONLY in explicit pending pairing mode, not for application trust. Use a standard authenticated pairing construction reviewed by security engineer: QR contains ephemeral random 128-bit invitation ID/secret, expiry, initiator fingerprint/address, protocol version; bind both peer fingerprints and transcript to the invitation, prove possession using vetted HMAC/HKDF and constant-time comparison, single use and short expiry. For manual discovery, show a short authentication string derived from the full TLS exporter + canonical two-party transcript; both endpoints compare and approve before pinning. Rate-limit attempts and do not permit background approval; an independent security review must verify transcript ordering, downgrade/MITM resistance, and simultaneous pairing. Do not use a six-digit code as a reusable password or trust a self-signed cert automatically. Normal sessions require pinned public keys and mutual TLS proof; certificate rollover must be authorized by old identity and confirmed, otherwise re-pair. Revocation closes connections, cancels jobs, increments authorization epoch, deletes trust and records an optional local revocation tombstone. Re-pairing requires fresh confirmation. No remote pairing without current owner approval.

```mermaid
sequenceDiagram
  participant A as Initiator
  participant B as Owner peer
  A->>B: Discover / manual address
  A->>B: Pairing-only TLS + key proof
  A->>B: PairHello (invite, nonce, version)
  B-->>A: PairChallenge (nonce, key identity)
  Note over A,B: Compare authenticated code or verify QR; both approve
  A->>B: PairConfirm
  B-->>A: PairCommit
  Note over A,B: Persist pins only after local approval; recover incomplete pair safely
  A->>B: New mutually authenticated TLS session
  A->>B: Hello + capabilities
  B-->>A: HelloAck + supported limits
  A->>B: Module request
  Note over B: Check owner grants, OS permission and consent
  B-->>A: Result / pending approval / structured error
```

**Connection arbitration.** Simultaneous connections select deterministic initiator using lexicographic canonical IDs and connection nonce; close redundant connections only after winner is authenticated. `discovered → pairing_pending → trusted_offline → connecting → authenticated → negotiated → active → draining → offline` plus revoked/error. Heartbeat when idle (initial proposal 15 seconds on active LAN, timeout after 3 missed, adapt to platform battery); do not poll in suspended Android jobs. Monotonic time for deadlines, UTC for display, never trust peer clocks for authorization. Advertise capability IDs, semantic versions, directions, resource limit, consent requirements, permission state, supported transport/codec and reason; permissions may change independently. Negotiate highest common major/minor; ignore unknown optional fields, reject unsupported major/unknown required capability. On reconnect send durable cursor/state summaries, not stale session approvals. Distinguish OS offline/unknown vs peer not reachable; no claim Android always online.

**Framing and messages.** Length-prefixed Protobuf (network-order uint32 length, control max 1 MiB proposed; reject before allocation); separate authenticated bulk connection(s) with transfer-scoped authorization; bulk frame max initial 1 MiB, control queue cap 256, per-peer pending RPC cap 64; negotiate lower limits. Media signaling over control; WebRTC offer/answer and ICE host candidates constrained to intended peer LAN; DTLS fingerprint bound to authenticated signaling and active media session. No STUN/TURN by default; local-only ICE fails visibly if no route. Bulk sockets mutually authenticate same pins and use a random, expiring single-purpose grant bound to peer, transfer, authorization epoch and channel role; one-time grant consumed per socket. TLS security is not replaced by application checksums. Do not place secrets in URLs/logs.

| Envelope field | Type / semantics |
|---|---|
| protocol_major/minor | uint32, negotiated; unknown major rejected |
| message_id | 128-bit random unique ID, durable per operation where applicable |
| correlation_id | optional request ID for responses, never used as identity |
| sender_id/recipient_id | bytes fingerprint, must equal authenticated connection identities |
| module_id, message_kind, schema_version | stable registered numeric IDs; reserved removed fields |
| sent_at_ms | UTC for UI only; optional |
| sequence, session_id, grant_epoch | per stream/session generation; reject stale lease and outdated state |
| ttl_ms | receiver-bounded lifetime; use local monotonic elapsed time, conservative restart handling |
| payload | typed `oneof` or registered bounded submessage; unknown optional fields compatible |
| result | status enum + safe error code + retry_after_ms + redacted context |

Control families: `Hello`, `CapabilityChanged`, `Ping/Pong`, `GrantChanged`, `PairRevoke`, `Request`, `ApprovalRequired`, `Response`, `Event`, `Ack`, `SessionOffer/Accept/Reject/Stop/Stats`, `Error`. Module names in §8 form stable schema namespaces (not finalized field numbers). Errors: `UNTRUSTED`, `REVOKED`, `PERMISSION_REQUIRED`, `USER_DECLINED`, `UNSUPPORTED`, `VERSION_MISMATCH`, `OFFLINE`, `EXPIRED`, `BUSY`, `QUOTA`, `NOT_FOUND`, `INVALID_ARGUMENT`, `INTEGRITY_FAILED`, `CONFLICT`, `CANCELLED`, `OS_RESTRICTED`, `TRANSIENT_IO`. Return no private resource existence to unauthorized caller. Never return raw exceptions/stack traces across wire.

**Delivery semantics.** Reliable transport delivers bytes, not business transactions. Persist an operation ID and outcome atomically with side effect where possible. Durable note, transfer commit and sync op have idempotency records scoped to peer/module; duplicate returns prior outcome. Nontransactional external effects (opening app, SMS, media command) cannot promise exactly-once: ambiguous outcome marked unknown, no blind retries, require user confirmation or state reconciliation. State events use source revisions and tombstones; gap triggers snapshot (only current permitted scope). Realtime control leases never resume automatically. Acknowledgements distinguish received, verified, committed, delivered and optional user-read. Retry transient durable operations with bounded exponential jitter; permanent denial/cancel does not retry. Outbox expires per policy; no infinite retained request history.

**QoS.** Priority 0 stop/revoke/lease, 1 consent/control/ACK, 2 state and interactive requests, 3 active user transfer, 4 backup/thumbnail background. Bounded per-class queues with reserved stop capacity, coalesce status/position, pause bulk token bucket during congested media. Do not assume separate sockets eliminate radio contention. Backpressure and disk quota checked before offer acceptance. Realtime video drop late frames and request keyframe; audio jitter target adapted by WebRTC. Persist durable jobs only, never raw screen/audio frames by default. Benchmark TCP and optional QUIC using same protocol.

### 5.2 Local database schema (logical, SQLite; no application code yet)

One DB owner per process. Separate settings/trust from sensitive feature caches with encryption boundary; FK constraints, transactional WAL, schema version, backup of non-secret migration metadata. UUID stored as 16-byte blobs, fingerprints as 32 bytes, times int UTC ms, sizes int64 with bounds, JSON settings validated against versioned schema, encrypted fields opaque AEAD blobs with associated row identity. Foreign key `peer_id` references peers unless stated. All grants default deny; OS permissions never inferred from rows. Local secret key material lives outside DB or as platform-wrapped ciphertext. No raw biometrics, credentials, notification payloads in logs. Recommended table contracts:

| Table | Fields (PK bold; FK →; unique/index noted) | Lifecycle / invariant |
|---|---|---|
| schema_meta | **version**, applied_at, checksum | migrations transactional; no rollback across incompatible schema |
| installation | **id**, public_key, key_ref, display_name, platform, created_at | single local install; reset invalidates peer trust |
| peers | **peer_id**, public_key, alias, reported_name, type, trust_state, grant_epoch, paired_at, last_seen, icon | unique fingerprint; last_seen optional; revocation removes capabilities |
| peer_routes | **peer_id, route_id**, transport, encrypted endpoint, last_success, expiry | no public address exposure; expire stale routes |
| peer_capabilities | **peer_id,module_id,direction**, version, status, limits, updated_at | replace on authenticated negotiation |
| grants | **grant_id**, peer_id, scope, resource_id nullable, operations, approved_at, expires_at, epoch | unique peer/scope/resource/op; separate OS state probe |
| settings | **namespace,key**, schema_version, value, updated_at | per-module defaults and validation; per-peer overrides separate key namespace |
| resource_roots | **root_id**, owner_local, type, platform_handle_encrypted, rights, provider_flags, label | selected filesystem root or SAF URI; revoke releases grant and cancels jobs |
| transfers | **transfer_id**, peer_id, direction, state, manifest_hash, destination_root, collision_policy, total_bytes, committed_bytes, created_at, updated_at, expiry | index state/peer; multi-recipient group optional; no complete before receiver commit |
| transfer_items | **transfer_id,item_id**, relative_path, bytes, source_revision, content_hash, temp_handle, final_handle, state | immutable manifest; names sanitized before write |
| transfer_chunks | **transfer_id,item_id,chunk_index**, offset, bytes, hash, durable_state | bitmap alternative for scale; durable verified chunks only |
| transfer_groups | **group_id**, created_at, source_snapshot | each recipient independent transfer state |
| operations | **peer_id,module_id,op_id**, request_hash, outcome_code, result_ref, expiry | unique idempotency key; reject same ID with different request |
| outbox | **event_id**, peer_id, kind, encrypted_payload, attempt, next_attempt, expiry, state | index state/next_attempt; atomic with state mutation; purge on revoke |
| cursors | **peer_id,stream_id**, last_revision, updated_at | gap/snapshot reconciliation |
| clipboard_items | **item_id**, origin_peer nullable, content_hash, mime, encrypted_value/ref, created_at, expiry, pinned | off by default; capped count/bytes; sensitive never persisted |
| notifications | **peer_id,notification_id**, revision, app_label, encrypted_preview, posted_at, expiry, removed | memory first; optional short-lived cache; action tokens only memory |
| contacts_cache | **peer_id,contact_id**, revision, encrypted_fields, scope, expiry | read-only optional, delete when grant/permission removed |
| call_history | **peer_id,call_id**, encrypted_summary, timestamp, expiry | only conditional approved M06; no default records |
| sms_cache | **peer_id,message_id**, thread_id, encrypted_fields, delivery_state, expiry | optional approved distribution/role only |
| media_index | **peer_id,media_id**, album_id, revision, size, hash optional, encrypted_metadata, owner_root | remote IDs not local paths; only allowed metadata |
| cache_objects | **cache_id**, peer_id, purpose, content_hash, encrypted_path, bytes, last_access, expiry | LRU quota, purge index and owned files; originals distinguished |
| backup_jobs | **job_id**, source_peer, destination_root, selection, schedule, cursor, state | one-way non-destructive default |
| backup_items | **job_id,media_id,revision**, hash, transfer_id, result, completed_at | durable dedup; verify original not deleted |
| sync_jobs | **job_id**, mode, version, policy, schedule, state, owner_id | destructive modes require separate explicit consent |
| sync_members | **job_id,member_id**, peer_id, root_id, role, last_cursor | membership approval on each endpoint |
| sync_entries | **job_id,member_id,path_key**, file_id, revision_vector, hash, size, mtime, tombstone, base_hash | case-normalization collision detection; revision not mtime determines conflict |
| sync_conflicts | **conflict_id**, job_id, path_key, versions, state, resolution | preserve variants until user resolves |
| file_versions | **version_id**, job_id, entry_id, hash, content_ref, bytes, created_at, expiry | bounded age/count/bytes, restore as new version |
| sessions | **session_id**, peer_id, kind, mode, state, started_at, ended_at, reason, quality_summary | audit metadata only; on restart mark aborted, no consent reuse |
| handoff_items | **activity_id**, peer_id, type, encrypted_descriptor, expires_at, state | safe schemes and explicit open; no app-private state |
| inbox_messages | **message_id**, origin_id, thread_id, encrypted_body, attachment_ref, pinned, created_at, expiry | local-only note; dedup by origin/message ID |
| inbox_deliveries | **message_id,peer_id**, state, ack_at, read_at | per-recipient independent delivery |
| health_samples | **peer_id,metric_id,sampled_at**, value, unit, source, stale_after | history off; latest in memory; bounded sampling |
| layouts | **layout_id**, revision, device_rects, orientations, transforms | virtual monitor and physical-device layout separate |
| remote_profiles | **profile_id**, kind, validated_mapping, target_scope | user-owned local profile; no arbitrary code |
| automation_rules | **rule_id**, version, executor_id, enabled, definition, cooldown, policy | validated typed DAG, no secrets |
| automation_runs | **run_id**, rule_id, trigger_event_id, state, started_at, deadline | unique rule/trigger; deterministic executor ownership |
| automation_steps | **run_id,node_id**, attempt, op_id, state, result_code, updated_at | resume safe nodes only; unknown outcome not retried |
| plugins | **plugin_id**, version, manifest, publisher_hash, state, storage_ref | disabled by default; compatibility and signature/hash checked |
| plugin_grants | **plugin_id,scope,peer_id**, approved_at, expiry | subset of core grants; cannot confer OS permissions |
| audit_events | **event_id**, peer_id optional, module_id, action_code, outcome, created_at, session_id optional | metadata only; bounded retention, export preview |

**Migrations/recovery:** backup settings database before destructive migration with user consent; tests from last two releases; no restore of old revoked keys without re-pairing. SQL constraints for nonnegative size and valid state; indexes on FK/state/expiry/next_attempt. Stage file writes then transactionally mark durable, flush data before recording verified chunks; recover orphan temp files by manifest and quota. Provider operations that lack atomic rename require verified staging + explicit safe copy and readback, no claim atomic. Separate cache purge from deleting user-owned received files: show retained copies and ask before deleting. Histories off unless explicitly enabled; suggested transient cache 24h or less, audit metadata 30d, note queue 7d configurable, transfer partials 7d configurable, no automatic deletion of pinned user-owned documents. Apply expired retention on startup and maintenance; do not claim guaranteed physical erasure on SSDs/backup. Disable private OS backup for keys/sensitive state; encrypted export optional, never export private key by default.

## 6. Chronological implementation roadmap and epic backlog

Estimates are **person-weeks of implementation and qualification**, not elapsed promises. First release assumes a reasonably experienced team; learning time and driver signing lead times additional. Solo 12–20 h/week × 10–12 weeks ≈120–240 hours; prioritize core/manual continuity and one spike. Four contributors × 15–25 h/week × 12 ≈720–1,200 hours; parallel Windows, Android, core/test and media lanes. No team or budget assumed. Every milestone is an independently buildable tag with feature flags and documented unsupported items.

| Stage | Target / effort range | Epics and exit deliverable |
|---|---|---|
| R0 weeks 1–2 | 2–5 person-weeks | repo skeleton, ADRs, environment, core mock, SP01–SP06/SP10 triage; first installable shells |
| R1 weeks 3–5 | 4–8 | discovery, authenticated pairing/reconnect, grants, protocol harness, migration, diagnostics; 3-peer offline topology |
| R2 weeks 6–12 | 6–12 | P0 transfer, clipboard manual, health, notes, basic notifications, signed installer/APK, tests; optional display lab prototype |
| R3 months 4–6 | 12–24 | M07/09 one-way, M13, M14 basic, M15, M17, M19; gallery/transfer and SAF qualification |
| R4 months 5–10 (parallel) | 14–30 | M02 real extended display, M08 view-only mirror, M12 playback audio, signed driver gate, media optimization |
| R5 months 8–16 | 24–48 | M10/11 virtual devices, M04 native input if feasible, M22 pen, M06 permitted calls/SMS, M09 two-way/versioned, M18 lock; separately qualified |
| R6 months 12–24+ | 20–40+ | M24 mature workflows, M23 SDK/catalogue, M21 supported hotspot, multi-display/multi-audio, compatibility and community hardening |

Critical path: foundation and release security before accepting private data; do not make R2 depend on a virtual driver. R4 may start in week 1 as prototype. R5 communications and input are independent feasibility lanes, not guaranteed features. Long-term estimates overlap and could exceed two years for a solo developer. Re-estimate after spikes and first release; track actual velocity, not calendar optimism.

### 6.1 First 12 weeks — weekly tasks and testable checkpoints

| Week | Task IDs and subtasks | Deliverable / demo |
|---|---|---|
| 1 | F01 inventory OS/hardware; F02 install Rust/Node/Android Studio/WDK; F03 create workspace/CI/licenses/ADR template; F04 threat model; F05 product acceptance matrix; SP01/02/04 research | both apps run locally; documented support targets and risks |
| 2 | F06 protocol `.proto` and golden vectors; F07 Rust actor + cancellation + mock peer; F08 SQLite migrations/secrets; F09 JNI build; F10 native permission screen; SP03/05/06/10 | ping across actual phone/PC; mock denial; crash/reopen DB |
| 3 | F11 discovery/manual/QR; F12 TLS pairing candidate/identity approval; F13 trust pin persistence; F14 negative pairing vectors; F15 Windows firewall and Android LAN permission | 3 peers pair offline, unauthorized peer rejected |
| 4 | F16 reconnect/heartbeat/duplicate arbitration; F17 capability/version exchange; F18 grants/epochs/revoke; F19 audit/redaction; F20 tray/services lifecycle | phone/tablet with PC off; stale grant and revoke tests |
| 5 | T01 offer/manifest; T02 resource adapters/destination picker; T03 bounded stream/temp storage; T04 file hash/commit; T05 collision & quota; T06 UI transfer queue | mixed-file transfer and denied paths |
| 6 | T07 durable chunk resume; T08 source revision; T09 multi-recipient; T10 concurrency/backpressure/cancel; T11 share intents and drag/drop; T12 history | 2 GB interruption; 1,000 files; memory benchmark |
| 7 | C01 explicit clipboard send/paste; C02 origin/hash/dedup/private mode; H01 health status; H02 stale metrics and alerts; N01 native listener and opt-in filters | text continuity and battery/status demo |
| 8 | I01 note composition; I02 durable queue/ACK/expiry; I03 inbox/outbox; N02 post/update/remove; N03 Windows toasts; N04 supported replies if spike passes | offline note once on reconnect; allowed notification only |
| 9 | UX01 accessibility, localization, tablet layout; UX02 settings/permissions; UX03 troubleshooting; SEC01 malformed messages/resource caps; SEC02 revocation tests | accessible onboarding and negative scenario demo |
| 10 | QA01 full device/network matrix; QA02 process kill/sleep/low storage; QA03 throughput/idle profiling; REL01 signing/installer; DOC01 user/developer guides | release candidate on clean Windows/Android installs |
| 11 | QA04 bug triage, upgrade/uninstall, compatibility; SEC03 review pairing and file containment; SP01/11 optional 720p/30 demo | signed clean build; separate lab display report |
| 12 | REL02 tag/changelog/SBOM/checksum; REL03 pilot users and rollback plan; DOC02 supported matrix; PLAN01 revise R3–R6 | release only gates passed; explicit known issues |

Solo variant: weeks 1–5 foundation, 6–8 resumable transfer and manual clipboard, 9–10 notes/health, 11–12 QA/packaging; basic notification mirroring stretch, display research/spike only. If pairing security review, Android lifecycle or signed installer is unfinished, release alpha rather than claiming production. Small-team ownership: core/protocol + DB, Android adapters/UI, Windows UI/native, QA/media/signing. Weekly integration on real hardware; PRs small, design ADR before cross-cutting changes; module owners responsible for permission/failure tests.

### 6.2 Backlog definition and branching

For every task use issue IDs `Fxx`, `SPxx`, `Mnn-Txx`, `QAxx`, `RELxx`. Issue template: requirement IDs from Appendix A; user story; dependency IDs; technical approach; platform/permission/consent; acceptance tests; error states; security/retention; estimated effort; evidence links; status. Require a vertical slice UI→core→peer→native adapter→ack before optional polish. Main protected branch; short feature branches; feature flags off until supported; release branch only for critical fixes; nightly experimental drivers separate. Tasks in §8 are epics subdivided into implementable checkpoints; split further after spike measurements, not by guesswork.

## 7. Repository structure, development tooling and application design

```text
unify/
  README.md  LICENSE  NOTICE  SECURITY.md  CONTRIBUTING.md  CODE_OF_CONDUCT.md  CHANGELOG.md
  Cargo.toml  Cargo.lock  rust-toolchain.toml  pnpm-lock.yaml
  apps/
    windows/                 # Tauri shell + React routes + tray IPC client
      src/{routes,components,features,hooks,stores,i18n,design-tokens}/
      src-tauri/{src,capabilities,icons}/
    android/                 # Gradle composite/modules, Kotlin and Compose
      app/                   # navigation, activities, share intents, service lifecycle
      core-bridge/           # generated UniFFI, JNI handles, native build
      platform/{storage,clipboard,notifications,media,permissions,network}/
      feature/{transfer,clipboard,notifications,gallery,sync,display,communications,...}/
      ui-design/  test-fixtures/  gradle/libs.versions.toml
  crates/
    unify-types/             # IDs, errors, events, state machines
    unify-protocol/          # generated protobuf, limits, negotiation
    unify-identity/          # keys, pairing, pin store
    unify-discovery/         # provider interfaces + Windows implementation
    unify-transport/         # TLS, control/bulk, QoS, reconnect
    unify-authz/             # grant evaluation, session leases
    unify-db/                # migrations, repositories, crypto boundary
    unify-core/              # orchestrator, registry, event bus, jobs
    unify-transfer/          # manifests, chunk protocol, staging
    unify-sync/              # revision/conflict algorithm
    unify-media-session/     # signaling, consent, stats only
    unify-input-session/     # lease, state, mapping contracts
    unify-features/          # independently registered M01–M24 services
    unify-automation/        # validated DAG interpreter
    unify-plugin-host/       # capability-scoped RPC/runtime
    unify-ffi/               # stable Kotlin and C ABI facade
    unify-win-agent/         # per-user IPC service and native adapter wiring
    unify-cli/               # inspect test peer state; no remote shell
  native/windows/
    adapters/                # Win32/WinRT integration
    media-broker/            # C++ WebRTC, D3D, MF, WASAPI
    iddcx-driver/            # WDK project, INF, signing/HLK docs
    virtual-camera/          # MF source and registration lifecycle
    virtual-audio/           # optional SysVAD-derived project
    virtual-input/           # optional VHF device project
    installers/              # separate signed optional packages
  protocol/{schemas,test-vectors,compatibility,registry}/
  migrations/                # numbered SQL; embedded at build
  sdk/{manifest-schema,api,examples,mock-peer}/
  docs/{product-spec,architecture,adr,protocol,permissions,compatibility,user,developer,security,benchmarks}/
  tests/{unit,integration,interoperability,e2e,fault-injection,security,fixtures}/
  benchmarks/{transfer,media,idle,sync,results}/
  tools/{build,generate-bindings,check-licenses,traceability,release}/
  .github/{workflows,ISSUE_TEMPLATE,PULL_REQUEST_TEMPLATE.md}
```

The ellipsis represents only the remaining named feature directories, not unplanned modules. Keep initial workspace smaller if one crate suffices; boundaries are logical and extraction happens when complexity warrants. No network server or account backend. `docs/product-spec/` preserves the original unchanged; this plan and ADRs are versioned separately. Generate bindings from a single schema; CI fails if generated files drift. Avoid circular dependencies: types/protocol → auth/transport/db → core contracts → features → app composition. Platform code never imports UI. Use cargo fmt/clippy, rust tests and fuzz targets; pnpm lint/typecheck/Vitest; Gradle lint/test/instrumentation; MSBuild/WDK isolated builds. `dev` scripts bootstrap pinned toolchains, generate stubs, create synthetic fixtures and run simulator; no developer private keys in repo. Keep exact dependency versions in lockfiles after SP10/SP11, run license/advisory checks and publish the dependency matrix at R0. Do not choose an unverified version simply because it is newest.

### 7.1 Windows screens and UX state

| Screen / route | Content and interactions | Important states |
|---|---|---|
| Welcome / pair | suggested name/icon, discovery privacy explanation, nearby/manual/QR, code confirmation, module permission selection | loading/discovery blocked, rejected, code mismatch, retry, paired |
| Dashboard | device cards: alias/type, online/last seen, battery/connection, activity, capabilities; quick send/ring/pause | unknown/stale, permission required, unsupported, offline |
| Device detail | peer grants, enable/direction, transfer, clipboard, notifications, gallery, media, communication, rename/revoke | capabilities filtered, disabled reason, confirm destructive revocation |
| Transfer center | queue/history, progress/ETA/throughput, recipient independent status, destination, retry/pause/cancel, folder browser | awaiting consent, insufficient space, verifying, partial failure |
| Clipboard | manual send/copy, private pause, supported formats, optional search/pins/history | content hidden on lock, size limit, Android manual-only badge |
| Notifications | grouped/filterable opt-in list, unread, preview redaction, reply/dismiss, quiet hours | unsupported action, expired notification, denied listener |
| Gallery/files | owning device labels, albums, paginated grid, preview/download, cache/backup/sync jobs and conflict resolution | offline thumbnails, missing originals, permission revoked |
| Communications | contacts, dialer request, allowed notification replies, explicit SMS/call features when qualified | reason for unsupported call audio/log/SMS; pending phone approval |
| Display/media | separate extended, duplicate and Android mirror modes; quality/codec, live preview/stats, audio, devices | driver unavailable, approval, active, stalled, safe stop |
| Layout editor | physical-device handoff layout vs Windows virtual monitor arrangement as distinct tabs; orientation/calibration | invalid overlap, unsupported edge, monitor lost |
| Controller/stylus | authorized target, session indicator, shortcuts/pressure calibration | locked, denied, local stop |
| Media controls | session selector, now playing, capability-based buttons | app no control, stale state |
| Inbox/handoff | threads, pending/ack/read state, links/file actions, expiry/pins | offline queue, expired, open confirmation |
| Automations | templates, forms, validated conditions/actions, permission summary, dry run, history, later graph | missing peer/permission, waiting consent, cancellation |
| Extensions | manifests, provenance, permissions, compatibility, disable/update/purge | untrusted/incompatible, failed plugin, review required |
| Settings | general/theme/language, device/network, permissions, per-module options, storage/retention, updates, diagnostics/about/license | OS settings deep links, clear/export preview, validation |
| Tray | quick-send, paired status, incoming offers, active sessions, pause/stop/exit, opt-in launch at login | dashboard closed but agent active; exit ends sessions |

### 7.2 Android screens and native lifecycle

Compose Navigation routes: onboarding/device picker/code approval; dashboard/device detail; share-target picker; transfer queue/history; clipboard send/receive; notification permission guide and filters; gallery/album chooser, backup and sync jobs; notes/handoff; camera and microphone local preview/level; Android screen-share consent launcher; tablet extended-display receiver fullscreen with aspect/rotation/fit controls; touchpad/keyboard/presentation/gamepad (qualified only); stylus surface/calibration; media remote; document scanner capture/review/reorder/export; ring/health; permissions; settings and diagnostics; automation templates and executor status. Tablet uses adaptive list-detail two-pane, fullscreen session toolbar available via visible affordance, not hidden gestures only. Phone prioritizes one-handed controller and camera. Use native Sharesheet intents `ACTION_SEND` and `ACTION_SEND_MULTIPLE` (validate MIME/URI grants); don't access arbitrary storage. Quick Settings tile/shortcuts for explicit send/receive or stop; optional widgets display non-sensitive state, never auto-capture. BiometricPrompt/device credential gate for sensitive views if opted in; local auth is UI protection, not peer authorization; no biometrics stored. Onboarding never requests camera/contacts/notification listener until corresponding feature is enabled. Provide rationale and settings deep links, distinguish denied/restricted/unsupported, recheck on resume, no repeated prompt harassment.

UI state is an observable read-model projection, not authority. Common statuses Available, Disabled, Permission required, Connecting, Active, Paused, Offline, Unsupported, Error with explicit reason and action. All async forms show loading, cancellable operation and structured error; update optimistic UI only for reversible local state. Use native dialog for approval of resource access/capture with peer identity and scope. Separate permanent grant from fresh session consent. Windows tray and Android ongoing session notification always expose stop. Accessibility: keyboard focus, screen-reader names/live regions, large touch targets, no color-only information, high DPI, reduced motion, scalable text, light/dark/system, localization keys/RTL/Unicode. Test with TalkBack/Narrator and 200% scaling. No private previews on locked screens by default.

## 8. Module-by-module implementation plan

All modules inherit the shared lifecycle: register capabilities, endpoint-specific permission checks, explicit per-peer settings, cancellable request/approval, supported/offline/retry behavior, redacted audit, optional retention and tests. Module version negotiation is independent of application version. Each section below gives the implementation work packages; Appendix A turns every source requirement and option into a traceable backlog entry. `Mnn-Txx` tasks are planned (not implemented), ordered within each module, and dependency/gate driven. Scope labels are release targets, not claims.

### M01 — Universal file sharing (P0; R2, expanded R3)

**Dependencies:** foundation + resource adapter, transfer scheduler, storage quota. Windows file handles/Explorer supported integration/drag-drop; Android SAF (`ACTION_OPEN_DOCUMENT`, `ACTION_OPEN_DOCUMENT_TREE`, URI permission), MediaStore or selected destination. No broad filesystem permissions. Service `TransferEngine` and `ResourceProvider`; messages `TransferOffer`, `ManifestPage`, `Accept`, `ChunkWant`, `ChunkData`, `ChunkAck`, `Commit`, `Cancel`, `ListRoot`, `ListPage`, `FetchItem`. Root IDs opaque, read-only browsing independent grant.

- M01-T01: select multiple files/folders/text/links; enumerate directory via provider; bounded paginated manifest with relative path, size, file ID/revision, hashes, media type, item count. Safe previews; URLs opened only after user action. Send multiple peers as independent jobs; show capacity only if peer allows.
- M01-T02: incoming offer and destination selection, safe collision choices ask/keep both/skip/explicit replace; safe auto-accept restricted to selected peer/type/root/max size, disabled default. Validate names, Windows reserved names/case/trailing dots, symlink/junction containment using handle-relative checks and no traversal; reject archive extraction by default. Reserve space, temp files; no silent overwrite.
- M01-T03: stream chunks (start 256 KiB–1 MiB, benchmark), durable per-chunk hash and whole SHA-256; checkpoint bitmap after flush, retry missing chunks, compare source revision/hash before resume, final verification then atomic rename where supported. For nonseekable SAF sources, staged bounded spool or declare nonresumable. Pause/cancel/retry, partial retention, chunk size/concurrency and bandwidth cap; no whole-file buffering.
- M01-T04: queue/priorities/ETA smoothed over recent byte samples; per-file and total progress, per-recipient state; history retention/open location/repeat/clear; Explorer share/context action and tray, Android share/picker. Text/link payload size cap; no auto-execute. LAN/hotspot/manual/QR, USB only SP13. Compression optional per compatible type with expanded size limit and benchmark.
- M01-T05: remote folder listing metadata and explicit download under authorized roots; capability flags for preview, pagination, unavailable files; revoke kills access. Advanced per-type destinations, metered policies and configurable max sizes. Tests: 2 GB interruption/restart, 1,000 mixed items, source modified, full disk, filename collisions, revoked peer, phone↔tablet PC off, resource exhaustion. Throughput relative to baseline, RSS independent of size. DoD: all PRD M01 settings exposed and tested or marked conditional.

### M02 — Wireless/USB extended display (P2; early SP01, R4)

**Dependencies:** signed IddCx, native media/session, optional input/audio. Windows IddCx UMDF sample-derived driver + D3D11 textures, Media Foundation or WebRTC encoder; Windows Graphics Capture for duplicate/window only. Android MediaCodec/WebRTC hardware decoder to Surface, Compose session toolbar. Messages `DisplayOffer`, `ModeCaps`, `DisplayAccept`, `DisplayModeChanged`, `MediaSignal`, `Stats`, `Stop`, optional `InputEvent`.

- M02-T01: SP01: genuine monitor enumeration/arrival/departure, EDID/mode list, PnP/power, per-user broker boundary; explicit local start creates exactly one virtual display with supported mode list; monitor placement via documented Windows display configuration or native Settings; no capture from locked/protected desktop. Verify retail signing, Secure Boot/HVCI and uninstall before public extension release.
- M02-T02: acquire swapchain frame, GPU transfer/format conversion (BGRA→NV12 if negotiated), encoder hardware capability probe, low-latency H.264/VP8 fallback, no unbounded frame queue. Use latest-frame dropping, pace encoder and release surfaces; native texture/surface pipeline. Receiver correct aspect/rotation/letterbox, fit/fill, fullscreen/windowed, blank reconnect status. Distinct WGC picker duplicate/window mode; label accurately.
- M02-T03: start 720p30, then 1080p60/native only if measured; resolution/refresh/DPI/scale/orientation settings, adaptive presets and manual bitrate/FPS caps. Monitor RTCP loss/jitter/RTT, thermal/decoder drop counters; reduce bitrate before resolution and renegotiate with cooldown. Record stats, not frames. USB routable path only when verified; actual route displayed.
- M02-T04: touch coordinates normalized to content rect (ignore letterbox), transform orientation/DPI/monitor origin, clamp target, authorized lease; basic taps/drag, supported multitouch; stylus pressure/tilt/eraser only M22 gate. Optional WASAPI audio M12 with mute/volume and A/V sync; screen awake during session, explicit consent and stop both ends.
- M02-T05: disconnect/timeout/lock/sleep removes virtual monitor, releases input and restores visible desktop via OS-managed topology; watchdog if broker dies; test no stranded windows, GPU reset, multiple orientations/resolution, disconnect mid-drag. Future multiple monitors independently negotiate budgets; no orphan display or silent reconnection. Bench camera-to-display measurement, dropped frames, bitrate, CPU/GPU/thermal; aspirational <100 ms stable LAN only after measurements.

### M03 — Universal clipboard (P0/P1; R2–R3)

Windows AddClipboardFormatListener and supported clipboard formats in interactive unlocked session; Android ClipboardManager focused activity or explicit Sharesheet. `ClipboardOffer/Fetch/ApplyAck/PrivateMode`. M03-T01 manual text/URL both directions, foreground copy-to-clipboard; explicit fallback when Android not focused, optional Windows automatic mode. M03-T02 direction allowlist (send/receive/both/manual/disabled), MIME text/images/rich HTML/RTF, plain fallback, size caps and safe HTML sanitization; image payload via transfer. M03-T03 origin UUID + content hash + generation dedup, suppress self-applied event, competing changes ordered by receiver local policy (manual never overwrite); pause/private mode. M03-T04 sensitive flags/app exclusions when reliable, suppress OTP-like content and password-manager sources where identifiable, no perfect detection or background capture; optional history encrypted, pins/search/count/expiry/clear, notifications. M03-T05 optional genuine keyboard/IME separate UX/privacy review (no default or covert reading); Android automatic background read unsupported for ordinary app. Tests: no echo, rapid changes, marked secrets, private pause, focus/denial, image URI expiry, expiry and clear. No payload logs.

### M04 — Universal mouse and keyboard (P2; R5 conditional)

Distinct physical Android device control, not monitor extension. Dependency M03/M01 optionally, input session, SP09. `InputOffer`, `InputLease`, `InputEvent`, `ReleaseAll`, `LayoutChanged`, `InputStop`. M04-T01 layout editor physical rects, adjacency, screen dimensions/orientation, edge dwell/hotkey/modifier, return shortcut; avoid offscreen traps. M04-T02 documented Bluetooth HID route only if PC can act as peripheral and Android OS accepts explicit pairing; validate role and local consent, no broad accessibility bypass or debugging requirement. Otherwise in-app Android control and Android→PC M14; native Android control marked unsupported. M04-T03 supported pointer/movement/click/drag/scroll/typing/modifiers/navigation and optional gesture mapping, cursor speed/scroll direction/layout; clipboard continuity requires separate grant. M04-T04 file drop uses M01 authorized selection, no arbitrary cross-app object drag; target confirmation, timeout/lock/disconnect/revoke, visible controller/target and emergency stop; no silent restart. Test portrait/landscape, return, held-state cleanup, unauthorized peer, disconnect; qualify each input separately.

### M05 — Unified notification center (P0/P1; R2–R3)

Android NotificationListenerService opt-in settings, `StatusBarNotification` key + revision; RemoteInput app-declared actions only; Windows toast/dashboard. `NotifSnapshot/Upsert/Remove`, `ReplyRequest/Result`, `DismissRequest`, `FocusState`. M05-T01 explain broad listener access, per-app/peer allowlist, filter before serialization, source lock/privacy/redacted flags, no OTP or financial previews default, no private cache by default. M05-T02 live update/removal with source revision and reconnect snapshot of currently allowed items; group device/app/conversation, unread/search optional, toast silent/list/none and sounds, quiet hours. M05-T03 supported user-authored RemoteInput reply with short-lived opaque action ID on source; recheck listener/grant and action validity, no blind retry, failure UI; dismissal sync separately enabled (not read receipt). M05-T04 DND/focus only allowed API/policy, no overriding system safety; direction, previews/history retention, PC unlocked-only setting, pause/revoke clears/hides. SP03 and tests: excluded notifications never cross wire, stale token fails, remove/reply/dismiss once, locked and disconnected behavior, Android sensitive redaction. Avoid notification history reconstruction.

### M06 — Calls, messages and contacts (P2/P3; R5 conditional)

Three independently permissioned services. `ContactsList/Page/Change`, `DialOffer`, `CallState/Action`, `SmsCompose/Result`, `CallAudioOffer`; only advertise supported sub-capability. Android ContactsContract/contact picker, native dialer intent ACTION_DIAL, Telecom/InCallService only qualified role, notification actions M05; Bluetooth HFP SP04. Never assume PC can become a phone's hands-free endpoint based on Bluetooth support alone.

- M06-T01: read-only selected contacts/approved account scope, multiple numbers/photos optional, paging/search/duplicates/missing data, encrypted expiring cache; VCF export selected by user. Contact create/edit only explicit before/after confirmation, conflict review; no destructive propagation default. Permission revoke purges cache. Test scope, deletion and duplicate merge.
- M06-T02: permitted incoming call alert/caller/ringing from approved API, desktop dialer creates phone-side native dialer offer and confirmation; emergency/premium/unsupported remain native, no automated outbound calls. Call duration/mute/answer/decline/end/routing/handoff and recent history only if role/API and HFP validated; fresh consent, no hidden answering/recording. HFP roles: phone audio gateway, PC would need supported hands-free client; validate public Windows interface + audio route and reference hardware. If unavailable, native dialer/phone headset only. Do not capture cellular audio via MediaProjection/AudioRecord.
- M06-T03: supported notification replies first. Native compose `ACTION_SENDTO` with `smsto:` and phone user send; full SMS list/composition/delivery only with legitimate role or approved distribution exception and OS permission. Do not impersonate default dialer/SMS app without implementing required duties. No bulk send, idempotency and ambiguous delivery handling; separate MMS/RCS feasibility, no third-party private chat/VoIP stream access. Settings independent contacts/calls/audio/log/SMS/reply, cache, audio I/O, previews, retention, peer and phone confirmation. Test only consenting test accounts and ordinary calls; denial/revoke, unknown call state and cache purge. Conditional modules remain off until policy/role and actual hardware passes.

### M07 — Unified gallery/photo synchronization (P1; R3)

M01 resource/transfer engine + SAF/MediaStore/photo picker on Android, selected Windows folder. `AlbumList`, `MediaPage`, `ThumbGet`, `OriginalOffer`, `BackupJob/Delta/Result`. M07-T01 authorized album enumeration/pagination and metadata (owner/date/dimensions/type/size), thumbnails bounded and lazy cached, offline placeholders; selected access scope vs broad permission/policy. M07-T02 preview/download originals byte-identical, native viewer/edit, crop/rotate derivatives preserve originals; metadata EXIF/orientation retained unless explicit stripped export, location sensitive. M07-T03 one-way approved album backup (camera/screenshots/downloads/video), content hash dedup and durable checkpoint, selected folder/date organization; charging/unmetered/schedule/size policy, quota and status. M07-T04 optional two-way album mode only with M09 conflict/delete safeguards, explicit retention/deletion; similarity suggestions non-destructive; filters date/device/album/name/type/favorite/status, optional local index, cached originals opt-in. Tests: excluded album inaccessible, verify original, repeated/interrupt backup, source delete does not delete default backup, permission revoke cache and offline label; no full collection download to browse.

### M08 — Android screen mirroring (P2; R4)

M02 shared media not IDD. MediaProjection per-session system prompt and appropriate foreground service, MediaCodec/WebRTC Surface, Windows decoder window; playback capture separately allowed. `MirrorOffer/Accept`, `MediaSignal`, `Orientation`, `Stats`, `Stop`. M08-T01 view-only Android→Windows, app/display choice where OS provides, callback before capture, token single-use, resize/orientation/fit/fullscreen; stop on OS callback or revoke/lock policy. M08-T02 negotiated quality/FPS/bitrate/codec, hardware paths, bounded buffering and stats, LAN/USB only supported, reconnect only while existing valid projection; fresh consent otherwise. M08-T03 optional app playback audio with permission/capture policy and mute; screenshot/recording only visible explicit action, destination/retention, no default recording. M08-T04 optional remote input shares M04 approved methods, view-only default; no ADB/root or protected screen bypass. Test screen rotation, secure app black/omitted, OS stop, denied permission, audio restriction, loss and unauthorized viewer. Keep awake only during user session, toolbar and safe stop.

### M09 — Automatic file/folder sync (P1/P2; R3 one-way, R5 two-way)

M01 roots/transfer + durable manifest. Windows ReadDirectoryChangesW (events as hints); Android provider queries/poll under WorkManager constraints, no arbitrary path. `SyncJobOffer`, `ManifestSummary/Page`, `FileDelta`, `Conflict`, `Tombstone`, `SyncAck`, `VersionRestore`. M09-T01 selected root mapping/membership consent, initial scan, normalized path and stable file ID where reliable, SHA-256 when metadata changes; reconcile periodic full scan after overflow/offline; safe one-way copy/backup, optional one-way mirror separate deletion confirmation. M09-T02 incremental changed file transfer using M01, optional block delta after benchmarks, queue/idempotency and source revision checks, rename detection via reliable IDs/hash (uncertain treated as copy/delete only under policy). M09-T03 two-way algorithm: common ancestor/base hash + per-member revision vector, compare causal dominance, if concurrent preserve conflict variants with device/time names; tombstone retained until all member cursors ack and retention; no silent binary merge or destructive propagation default. Multi-peer membership changes require fresh sync baseline and no tombstone resurrection. M09-T04 version content store and restore as new revision, bounded count/age/bytes, deletion recovery, explicit mirror confirmation; safe file names/case/symlinks/locked files/provider non-atomic errors surfaced. M09-T05 include/exclude globs, hidden/system defaults, max size, priority/poll interval, scheduling/charging/metered/bandwidth, pause/rescan/verify/unlink; conflict UI keep A/B/both/manual. Tests offline concurrent edit, rename, crash midway, low storage, conflict variants/restore, default backup survives deletion, provider unsupported capabilities. Benchmark 10k entries, sparse change and reconciliation memory.

### M10 — Continuity camera (P2; R5)

Native CameraX/Camera2, WebRTC video; Windows MFCreateVirtualCamera software source (Win11 gate), broker preview. `CameraOffer`, `CameraCaps`, `CameraControl`, `MediaSignal`, `Stop`. M10-T01 user-initiated camera permission/preview and fresh approval, front/rear/device selection; resolution/FPS/bitrate/aspect/orientation/mirror, hardware caps, focus/exposure/zoom/torch/camera switch only when enabled; no remote unsolicited start. M10-T02 native media path, thermal/battery/in-use/phone-call interruptions, LAN/USB, keep awake, pause/resume/stop both endpoints; optional M11 mic separately approved, future local blur/framing correction. M10-T03 register current-user MF virtual source, test reference meeting/OBS consumers, safe frame delivery/format negotiation and remove/blank when session stops; no stale private frames. SP07 gate; fallback desktop preview accurately labeled, older Windows unsupported virtual camera until validated. Tests explicit stop/lock/revoke, denied permission, camera switch and consumer compatibility.

### M11 — Wireless microphone (P2; R5)

Android AudioRecord/appropriate foreground microphone service only with visible consent, WebRTC Opus, Windows broker + optional signed virtual audio endpoint via SysVAD. `MicOffer`, `AudioCaps`, `AudioControl`, `MediaSignal`, `Stop`. M11-T01 source selection/level test, sample rate/channels, gain/mute, separate permission, visible recording indicator. M11-T02 jitter/resampling/packet loss, quality/latency presets, optional AEC/noise suppression with reference signal where appropriate, focus/Bluetooth/interruption handling; no recording default. M11-T03 in-app receiver first; signed virtual capture endpoint with bounded ring buffer, no network in driver, silence on stop/loss; enumerate supported consumer app, do not change default system mic. M11-T04 timeout/stop/pause both ends and optional explicit recording destination only if enabled; test unauthorized starts, latency, mute, no stale samples, sleep/revoke and uninstall. SP08 gate; in-app receiver not system mic.

### M12 — Universal audio streaming (P2; R4–R5)

WASAPI loopback permitted selected endpoint/session (process-specific only where supported), Android AudioTrack/playback capture conditional, WebRTC Opus. `AudioStreamOffer`, `RouteCaps`, `AudioStats`, `Volume/Mute`, `Stop`. M12-T01 Windows→Android stream with selected source/target, native receiver output/headset, focus, volume/mute and explicit session. M12-T02 low-latency jitter/buffer/resample/loss concealment, quality presets, supported local+remote or stream-only (do not promise muting original endpoint where impossible), A/V offset with M02/M08; metered/charging policy. M12-T03 reverse Android permitted playback only, projection/capture policy; multi-receiver future clock offset/drift compensation, measured sync before claim. No default recording, no background capture outside visible approved session. Test permitted playback, protected/opt-out capture unavailable, route change and loss, measure latency/gaps/drift, immediate stop.

### M13 — Universal handoff (P1/P2; R3)

M01/M20 + platform share intents/Windows URI activation. `ActivityOffer`, `ActivityAccept`, `ActivityFetch`, `ActivityOpenResult`. M13-T01 native share current URL/text/document with safe scheme allowlist, inbox/recent provenance, expiry, approved browser/viewer, open/copy/download only explicit or trusted configured non-executable action. M13-T02 selected document reference via opaque resource ID or transfer file, target app availability fallback URL/file/text; no app process migration. M13-T03 optional browser extension narrowly scoped to active tab/user-selected tabs, documented PDF page/media timestamp/adapters only where exposed, suggestions/auto-offer vs explicit send, history/expiry/allowlist; do not read private tab content by default. Tests phone→PC webpage and local doc, revoked/expired activity, unsupported app and no auto-execution.

### M14 — Wireless controller/touchpad/presentation remote (P1; R3)

Windows interactive agent SendInput only permitted normal unlocked desktop, M15 media actions. `ControllerOffer`, `InputLease/Event`, `ReleaseAll`, `ControllerStop`. M14-T01 Android touchpad relative movement/taps/buttons/scroll/drag lock, keyboard explicit text/layout/navigation/modifiers; sensitivity/acceleration/scroll direction, target display/application where supported. M14-T02 presentation next/prev/start/end when adapter allows, timer and optional notes via approved presentation integration, pointer and media remote. M14-T03 configurable profiles, buttons/haptics/orientation/accessibility sizes, macro pad only typed approved local actions and shortcuts, no arbitrary shell or scripts. M14-T04 virtual gamepad analog/buttons mapping optional signed VHF gate; compatibility per game, no protected input. Per-session target approval and stop shortcut/tray, session timeout, release all on loss/lock/revoke; test no stuck input, local stop and unauthorized peer.

### M15 — Universal media controls (P1; R3)

Windows GlobalSystemMediaTransportControlsSessionManager and supported audio endpoint/session controls; Android MediaSessionManager only authorized access; app/browser adapters optional. `MediaSessionList`, `NowPlayingDelta`, `MediaCommand`, `CommandResult`. M15-T01 discover supported sessions and current controls, metadata/title/artist/album/artwork/position/source, choose default/active player, privacy and lock visibility. M15-T02 supported play/pause/next/previous/seek/skip/volume/mute, explicit viewing vs control grants, avoid feedback loops using revision and confirmed state; unsupported controls disabled, scope volume. M15-T03 widgets/tiles, refresh coalescing, optional handoff track/URL/position through M13; supported VLC/Spotify/browser only proven interfaces, no DRM bypass. Tests multiple players, state change, unavailable control, revocation, no metadata if not allowed.

### M16 — Device health monitoring (P0/P1; R2–R3)

Windows GetSystemPowerStatus/storage and documented performance APIs; Android BatteryManager/StatFs/PowerManager thermal status, ConnectivityManager; do not fabricate temperature/runtime. `HealthSnapshot/Delta`, `Availability`, `HealthAlert`. M16-T01 availability, platform/type/name, last seen, route and capabilities, battery/charging, measured RTT/transfer rate vs reported values. M16-T02 approved storage, optional CPU/memory/temperature/network signal where accessible, stale timestamp or hide, per-metric/peer visibility and configurable refresh/low-power mode. M16-T03 low battery/storage and charged threshold alerts with debounce/cooldown, tray cards and optional bounded history/chart, typed events M24. Tests 3 devices, disconnect/stale, unknown metrics, no repeated alerts, disable peer, idle CPU/battery benchmark. No process/app usage collection.

### M17 — Find my device (P1; R3)

M17-T01 opt-in authenticated `RingRequest/Stop/Result`, previous enabled peer, visible requester and short max duration, sound/vibrate respecting OS/DND and local notification controls. M17-T02 local stop independent of network, remote cancel, rate limit/cooldown, allowed sound/volume/duration/vibration, optional received acknowledgement and last seen/coarse network label only if opted in. Offline unreachable not delivered; no GPS/geofencing/hidden tracking/DND bypass. Tests consenting devices, local stop during network failure, unauthorized/revoked/rate-limited attempts.

### M18 — Proximity PC lock (P2; R5)

M16 availability + explicit chosen phone, optional documented BLE presence, Windows LockWorkStation in interactive user session. `PresenceState`, local `LockRuleStatus`; no remote unlock. M18-T01 opt-in PC/peer, presence signal selection, sustained absence and conservative debounce, grace/warning/cooldown and pause; phone off/depleted and sleep/restart policy explicit. M18-T02 local warning and cancellation, native lock, rule history and retry only if allowed, no credentials; unreliable RSSI/presence is convenience not authentication, relay/spoof false positive/negative documented. Test brief disconnect vs sustained absence, pause/disabling, sleep and powered off, Windows native login required.

### M19 — Continuity document scanner (P1/P2; R3)

CameraX/picker, OpenCV perspective correction, PdfDocument, M01 transfer. `ScanOffer` (phone approves), `DocumentExportOffer`. M19-T01 explicit capture or chosen image, edge detection with manual corners, crop/rotate/perspective/contrast/grayscale, preserve optional originals; handle cancellation/low storage. M19-T02 multipage preview/reorder/retake/remove, output JPEG/PNG/PDF, page size/quality/compression/name, bounded temp files. M19-T03 approved destination and desktop open offer, encrypted transfer, optional PC import request not camera activation; later local Tesseract OCR/language and searchable PDF with text layer validated; no cloud. Temporary retention and purge, source saving optional. Test 3 pages, readable PDF, quality/destination, cancel/no copies, permission denied.

### M20 — Personal messaging/inbox (P0/P1; R2–R3)

`NoteSend`, `NoteAck`, `NoteRead`, `NoteDelete`, `NoteAttachment`. M20-T01 plain text/URL and bounded attachments, recipient multi-select, group by peer and timestamps; large attachments M01, safe URL confirmation. M20-T02 transactional inbox/outbox dedup by origin+message ID, queued/sent/ack/read separate, expiry/retry with offline reconnect; per-recipient results, no false delivery. M20-T03 search/copy/pin/save/delete individually/bulk, preview/notification/read-receipt options, local reminders due date via OS scheduling (no guarantee exact Android alarm), Android share and desktop quick send. Optional synchronized deletion disabled, can't revoke recipient copies; history/queue expiry/attachment cap/allowlist. Test offline once, expired note, unpaired sender, clear/purge, URL never auto-open.

### M21 — Hotspot continuity (P3; R6 guided)

ConnectivityManager, OS hotspot settings, Windows network status and approved connection flow. `NetworkSuggestion`, `RouteChanged`, optional one-use `CredentialOffer` only if supported and explicitly approved. M21-T01 detect loss, suggest opted-in paired phone; open supported system settings, user enables and selects hotspot; show connection and mobile-data/roaming/battery warnings, metered policies, pause large transfers. M21-T02 re-discover/re-authenticate after route switch, user forget/reconnect per OS, show isolation errors; optional local-only hotspot distinctly not Internet tethering. M21-T03 automatic tether activation and credential sharing only if official API/carrier/permission gate passed; no stored credentials default, no logs, no silent changes or untrusted AP connection. Tests guided setup/resume and unavailable API; no claim automatic hotspot activation.

### M22 — Drawing tablet/stylus bridge (P2/P3; R5)

Android MotionEvent stylus axes/tool type, Windows documented synthetic pointer/pen API, optional signed native device integration; M02 pen display optional, M14 input lease. `PenOffer`, `Calibration`, `PenSample`, `ReleaseAll`. M22-T01 blank drawing surface, map normalized absolute region/monitor/orientation/aspect, calibrate reference points; optional relative mode, smoothing and pressure curve, finger/stylus distinction, hardware palm rejection where available. M22-T02 position/contact/pressure/tilt/hover/eraser/buttons only if hardware exposes; bounded low-latency input state, no stale held events; synthetic pen app compatibility SP09; fallback mouse mode explicitly not pressure. M22-T03 app profiles shortcuts/undo/redo/brush size/zoom/pan and touch gestures, pen-display overlay M02, emergency stop and lease. Tests coordinate error across DPI/rotation, variable pressure only if supported reference app, latency and loss/revoke.

### M23 — Plugin SDK/extensions (P2/P3; R6)

Core capability/event/action registry; typed manifest schema with ID/name/version/author/license/core/platform compatibility/permissions/entry points/config. `PluginCapability`, typed namespaced `PluginEvent/Request` through core grants, no unrestricted protocol raw socket. M23-T01 developer SDK and mock peer, templates/examples browser handoff/media/note/destination/widget, lifecycle register/enable/disable/cancel, compatibility validation. M23-T02 default deny, user permission review and per-peer subset, isolated worker or tested WASI capability runtime with memory/time limits, no ambient filesystem/network, no shell. Trusted native extensions explicitly trusted, not called sandboxed. M23-T03 local install/update/remove/hash/provenance/trusted sources/debug redacted logs/purge, crash isolation, version checks, revoke immediately cancels requests. M23-T04 future opt-in catalogue source repo/release hash/publisher/license/review status, manual review and no auto execution, signing/provenance and malicious plugin tests. Test example feature interop, malformed/incompatible rejects, disable/revoke, crash cannot kill core. SDK doesn't waive session consent.

### M24 — Cross-device automation (P2; R6; typed engine can begin R3)

Dependency event bus/scheduler/grants and available module actions. Local executor only, never implies offline execution. `WorkflowOffer` optional import/share, `ActionRequest/Result` typed existing module messages, `RunState`. M24-T01 versioned declarative DAG with rule ID/executor/trigger/conditions/actions, sequential/if-else/optional bounded parallel, delay/time windows/recurrence subject to OS; validate cycles/missing peer/unsupported capability/params; rule ownership and no arbitrary code. M24-T02 typed triggers from PRD 24B: device connect/disconnect, network, charging, battery/storage, scheduled/manual, authorized media/file, transfer complete/fail, permitted notification category, media state, approved call state, display session, sync complete/conflict. Condition evaluator target online, identity, time/day, battery/charging/storage, route/metered, job/folder, permission, foreground/unlocked, active session, cooldown, confirmation. Snapshot facts with freshness, unknown blocks unsafe action. M24-T03 action registry: send selected file/text/note, backup/sync, notify, offer approved URL/document/configured local app, request display, media action, supported DND, pause/resume transfer, bounded ring, native PC lock, nested rule with cycle detection. Sensitive capture/calls/input only request fresh consent, no automatic third-party messaging/calls, no remote shell. M24-T04 durable execution state pending/running/waiting consent/complete/partial/skipped/cancelled/failed, unique trigger event+rule, per-node op ID, bounded queue/timeouts/retries/cooldown, stop/skip/retry/notify policy; only idempotent retry, executor offline no run until permitted queue policy, cancellation propagates. M24-T05 form/templates first, optional React Flow graph, per-node permissions/target/availability, dry run without side effects/private data access, manual run/enable/duplicate/import/export without secrets, redacted execution history/retries and stop; validated schema and log retention. M24-T06 templates: Study mode (offer display/open workspace/request DND/sync), Photo backup (approved network+charging), Incoming call (pause media/alert/optional resume), Charging sync (unmetered+space), Low battery (cooldown), Desk departure (warn/lock), Transfer completed (offer folder, no executable auto-open), Presentation (open configured presentation/offer controller/request DND). Tests ≥3 workflows spanning ≥2 modules, branch/duplicate/offline/failure/cancel/revoke, import invalid graph, no hidden session. All template actions inherit module approval and availability.

## 9. Security, privacy, permissions and operational safety

### 9.1 Permission enforcement model

Pairing is not resource authorization. The owning endpoint evaluates four independent gates on every request: trusted authenticated identity; current local module/peer/resource grant; current OS permission and supported capability; fresh consent and lease where relevant. Deny by default, including unknown plugin actions. Consent is tied to request, peer, resource, operation, session ID and current grant epoch; a reconnect cannot reuse a capture/input/call approval. Grant changes interrupt work before new side effects; long-running jobs check at chunk boundaries and stop immediately where possible. A local stop is independent of network, always available, and wins races with incoming requests. Sensitive actions require local interactive confirmation, unlocked/foreground where applicable; automation can offer, not approve. Source-side filtering before serialization is mandatory.

| Scope | Source owner / native permission | Default / consent | Revocation |
|---|---|---|---|
| network/discovery | Android LAN permission if required, Windows private firewall consent | explicit onboarding; discovery can be hidden | stop listeners/reconnect |
| file send/receive | Windows selected root, Android SAF/share URI/MediaStore | ask each receive; optional narrow safe auto-accept | cancel, invalidate handles, optional partial cleanup |
| remote browse/sync/gallery | selected root/album and OS grant, per-op read/write/delete | read-only browse and one-way backup default; destructive separate | invalidate index, stop job, clear cache; keep user-owned copies |
| clipboard | foreground Android clipboard, Windows unlocked user | manual; explicit auto where legal; history off | pause, discard pending clipboard, clear opted cache |
| notifications | NLS explicit system settings | off; app/peer allowlist, preview/reply/dismiss separate | remove listener data/action handles, hide/clear |
| contacts/calls/SMS | picker/contacts permission/Telecom role/policy | separate switches; native confirmation, no automatic calls | purge cache, cancel actions; release call integration |
| display/mirroring | Windows driver/WGC picker; Android projection and FGS | fresh visible session, view-only default | end stream, remove virtual monitor, release surfaces |
| camera/mic/audio | Android CAMERA/RECORD_AUDIO, appropriate FGS, permitted playback; Windows privacy controls | separate fresh approval per capture | stop capture, silence/blank endpoints; no stale data |
| remote input/stylus | native documented input, local unlocked user | fresh target consent; explicit lease | release all, stop immediately on lock/loss |
| media viewing/control | authorized media session APIs | separate view/control | stop state updates, reject commands |
| health/ring/proximity | documented metrics, user-approved ring/lock | per metric and peer; ring opt-in timeout, lock only | stop alerts/ring/rule; no unlock |
| handoff/inbox | selected payload; safe open | explicit send/open by default | stop delivery and purge pending items; received copies remain |
| scanner | user-started camera/picker | phone approval for import request | cancel capture/export, purge temp per policy |
| hotspot | OS Wi-Fi/tethering UI/permissions | guided user approval | forget approved route, no stored password default |
| plugin/automation | delegated subset of core grants | disabled until reviewed, typed actions only | cancel pending runs/plugins, no privilege expansion |

### 9.2 Threat model and countermeasures

| Threat / asset | Security control | Verification |
|---|---|---|
| Malicious LAN announcement, MITM, spoofed peer | discovery untrusted, authenticated pairing transcript, mTLS pinned key, bounded pairing attempts | attacker relays/changes key, wrong code, expired invite, old key rejected |
| Replay and stale authorization | unique operation IDs, grant epochs, sequence/generation, short leases, idempotent transaction | duplicate after restart, revoke race, old media/input packet |
| Resource exposure | opaque scoped resource IDs, no arbitrary paths, canonical containment, no symlink escapes, per-operation access | traversal, symlink/junction, renamed parent, malformed URI, cross-peer ID |
| Corruption / disk exhaustion | bounded streaming, validated manifest/hash, staged commit, quota and storage reservation | wrong hash, huge declared size, partial write, full disk |
| Untrusted payloads and links | schema limits before allocation, validate enums/nesting and image decode limits, sanitize preview, safe scheme allowlist, explicit opening | fuzz parsers, zip bombs, malformed MIME, executable link not opened |
| Remote interaction after stop | lease watchdog, release held input, kill native capture, local emergency stop, no auto resume | lock, network drop, process crash, revoke mid-session |
| Private metadata leakage | minimize and encrypt sensitive caches, no payload logging, redacted diagnostics preview, source-side filtering | inspect logs, SQLite, crash export, lock screen and network traffic |
| Plugin privilege escalation | no ambient authority, verified manifest, mediated requests, quotas, timeout, isolation tests | malformed plugin, runaway worker, disabled grant, native crash |
| Compromised dependency/build | pinned versions, review, vulnerability scanning, signed artifacts and provenance, no untrusted PR signing secrets | reproducible unsigned build check, SBOM and signature verification |
| Unreliable peer or compromised OS | local audit and revoke, no promise recipient deletion or protection against compromised endpoints | document residual risk and cache ownership |

No covert monitoring, hidden audio/video, remote shell, background keylogging, silent SMS/calls, lock bypass, unrestricted file system, tracking, or unreviewed auto-execution. Do not log pairing secrets, private URLs, clipboard, contact details, notification bodies or photos. Use structured allowlisted fields and redacted peer alias, not arbitrary formatted exceptions. Diagnostic export opt-in and previewable, no default analytics. Provide cache purge/history clear/export/unpair/reset; explain recipient copies and physical deletion limitations. Local security review before alpha with external testers; publish SECURITY.md with private report channel and coordinated remediation process. Treat OS access and store approvals as separate requirements, never use sideloading to bypass platform safety policy.

### 9.3 Reliability invariants and operational runbook

1. No transfer complete without verified receiver commit; no message delivered without application ACK; no unsupported capability shown as success.
2. Every native handle/stream has one owner and deterministic cleanup. Process termination aborts active sensitive sessions; recovery only for non-sensitive durable work.
3. Peer revocation invalidates cached grants and sessions; capture and input never auto-restart; user-visible stop and OS revocation independently tested.
4. No silent overwrite, sync delete or conflict loss; provider limitations disable destructive modes.
5. Resource budgets for request size, concurrent sessions, file descriptors, CPU/GPU and disk; degraded quality rather than unbounded buffers.
6. Self-test checks discovery, routability, authenticated reachability, version/capabilities, permission, storage/codec/driver status. For guest Wi-Fi/client isolation, explain network topology; do not instruct disabling firewall or security. Support troubleshooting logs preview with no private data.

## 10. Testing, quality gates and benchmarking

### 10.1 Test pyramid and CI execution

| Layer | Tools / fixtures | Coverage gate |
|---|---|---|
| Pure core unit/property | Rust tests, proptest, fake clock/storage/peer | state transitions, pairing transcript canonicalization, grants, retries, chunk math, revision vectors/conflicts, DAG cycles, resource limits |
| Wire compatibility | golden Protobuf frames, previous versions, simulated peers | unknown optional fields, incompatible major, malformed/oversize, negotiation, simultaneous connect |
| Fault integration | in-process proxy/simulator, isolated test network | delay/loss/duplicate/reorder at application layer, dropped TCP, app kill, IP change, corrupted chunk, full disk, cancellation |
| Native adapter | Windows unit/COM test host, Android instrumented/JUnit, fake OS API | SAF/MediaStore permission revocation, foreground service lifecycle, notification action expiry, audio/codec failure, user session lock |
| UI | React/Vitest/Playwright mock agent; Android Compose test; real device manual | onboarding, permission/denial, progress, accessibility, layouts, clear data, stop and recovery |
| Driver/media | dedicated isolated machine, WDK HLK and supported verifier tools, GPU/codec reference tests | signed install, HVCI, sleep/wake, crash recovery, upgrade/uninstall, no orphan device, app interoperability |
| Security | cargo-fuzz, controlled synthetic adversarial cases, dependency scans, independent review | parser safety, path containment, MITM/replay, authorization/revoke, consent indicators and log privacy |
| Release smoke | clean supported OS images and physical phone/tablet | installation, migration, 3-peer offline, feature matrix truthfulness, signed artifacts |

Run fast lint/unit/schema/license checks on every PR; Windows and Android integration on merges; native hardware tests on release candidates and driver PRs. Never use personal real contacts/notifications for automated tests. Use synthetic data and consenting test hardware. Hardware runner isolated from signing credentials and untrusted PRs. Record failed cases in issue tracker, no deletion of failing test to ship. Measure correctness/security gates before optimizing speed.

### 10.2 Minimum device/network matrix

| Dimension | Cases |
|---|---|
| Windows | currently serviced Windows 11 x64, integrated/discrete GPU, high DPI and two physical monitors, HVCI enabled; optional Windows 10 supported servicing channel only after separate qualification; ARM64 future |
| Android | API 29 minimum if kept, 33/34/35/36/37 representative where available, phone and tablet different OEMs, stock Android and OEM battery restrictions, optional pen device, different storage providers |
| Topology | PC↔phone, PC↔tablet, phone↔tablet PC off, simultaneous three devices, mixed protocol versions |
| Network | same Wi-Fi, PC Ethernet to same LAN, IPv4/IPv6, user hotspot, discovery blocked but routable, client isolation, metered, USB only after gate; offline no Internet |
| Faults | app restart/force stop, sleep/wake, screen lock, rotation, low battery/storage, permission revoke, route/IP change, source edited during transfer, GPU/decoder loss |
| Data | 2 GB+ file, 1,000 mixed files, Unicode and long/reserved names, case collisions, large directory, read-only/nonseekable provider, unsupported media |
| UI/security | keyboard and screen reader, text scaling, color-independent status, unpaired/revoked peer, malformed message, duplicate event, local stop, no unsafe auto actions |

Test plan must explicitly list device model, OS build, app/driver commit, network hardware and negotiated feature state. Emulators useful for lifecycle/API tests, not final Bluetooth/driver/thermal evidence.

### 10.3 Benchmark design (proposed targets, not results)

| Metric | Method | Initial gate / reporting |
|---|---|---|
| Discovery/reconnect | monotonic timestamps from discovery start to authenticated capability-ready; 30+ repetitions per route | median/p95, timeout rate, IP change; propose p95 ≤10 s on reachable stable LAN, adjust after prototype |
| Transfer throughput | compare local network baseline (iperf3 in test lab) vs verified file bytes/time; 2 GB file + 1,000-file tree, concurrency 1/2/4, repeat 5 | report median/p95, CPU/RAM/disk, recovery time and retransmitted bytes; target ≥70% of practical storage/network baseline where feasible, not guaranteed |
| Clipboard/notification | synthetic source event timestamp to receiving UI event (same observer or synchronized clocks with error bound) | median <500 ms on active LAN when OS events available; p95, denied/paused cases separate |
| Display | 720p30 baseline; high-speed camera filming source visual change and receiver together or instrumented frame IDs with clock uncertainty | p50/p95 glass-to-glass, bitrate, FPS, late/drop frames, CPU/GPU/thermals; aspiration <100 ms interactive stable LAN, 1080p60 only if measured |
| Audio | test waveform marker captured at source/receiver in controlled loop, cross-correlation; long playback drift | end-to-end latency, underruns, glitches/minute, drift ms over 30 min, route change recovery; target by use case after spike |
| Input/pen | controlled UI cursor/ink test with timestamp or high-speed camera, coordinate grid | p95 response, error px normalized for DPI, no stuck state; pressure test only if native app supports |
| Sync | generated tree + independent offline edits and deletions; deterministic expected manifest | zero silently lost variants, convergence after reconnect, scan time, bytes transferred, memory |
| Idle/power | Windows Performance Recorder/Task Manager metrics; Android Perfetto/Battery Historian or supported profiler; fixed screen/network conditions and baseline | 30–60 min idle + active test, CPU/GPU/RSS, battery delta vs baseline, wakeups, thermal; no unconditional low-power claims |
| Cancellation/revoke | instrument time from local stop to last frame/sample/accepted input | target immediate local disable and bounded peer cleanup; propose local ≤250 ms p95, watchdog ≤3 s for network loss; measure actual, never defer local stop awaiting ACK |

Publish raw CSV/JSON, test script, sample counts, configuration and summary charts under benchmarks/results. Distinguish network delay from encode/decode/display queues; synchronize clocks with uncertainty or use single-observer measurement. Avoid collecting private screen/audio in benchmark artifacts. QoS test: concurrent 2 GB transfer plus control events/video; show control p95 and frame loss before/after throttling. Establish performance regressions only on comparable hardware/configuration. Each module's §8 tests plus Appendix A acceptance gate must be recorded in release matrix.

## 11. Packaging, deployment, distribution and maintenance

### 11.1 Windows

- Build driver-free desktop installer (Tauri NSIS/MSI candidate, choose after clean-machine test) and per-user agent. Verify WebView2 runtime and license; package or document supported bootstrapper. Authenticode-sign installers/binaries, checksums and provenance; avoid admin requirement for routine desktop operations. Firewall rule user-approved private network only, removed on uninstall. Optional portable edition only if user-session lifecycle and updates safe. Startup opt-in via documented user-level mechanism; tray exit stops agent.
- Optional IddCx/virtual audio/HID packages separately versioned and signed. **Production gate:** confirm current Microsoft WHCP/HLK signing eligibility and exact driver class/OS distribution requirements; attestation/preproduction signing is not automatically a retail route. Do not distribute consumer drivers requiring test mode, weakened HVCI/Secure Boot or unsigned loading. Verify publisher identity/EV requirements, WDK/SDK compatibility, INF/PnP isolation, signed catalog, supported install/uninstall, rollback and crash recovery. Keep kernel driver minimal with no direct network. Test on dedicated clean hardware with security protections intact. If eligibility/budget unavailable, no production driver release; offer driver-free mirror/preview instead. Virtual camera software source separately registered via documented API, no assumption same driver signing path as kernel components.
- Update manifest signed and pinned to release publisher, versioned protocol/DB migrations, stable/beta channel opt-in, user notification before update, never silently install drivers or run untrusted artifacts. Stop sessions before update; recovery route for failed migrations; downgrade only with compatible schema. Uninstall removes agent/task/firewall/device registrations and offers explicit app data cleanup; never delete user documents or backups automatically.

### 11.2 Android

- Android App Bundle for Play and signed universal/per-ABI APK for GitHub where appropriate, reproducible build notes and checksum. Pin application ID only after branding review; keep signing key offline/managed secret, separate debug/release keys and flavors. Use Play App Signing as required, document update compatibility between channels; no conflicting signatures for same package without explicit migration. No root, ADB or permissions workaround in normal installation.
- Manifest declare only actual features/permissions; feature-specific runtime request, FGS types/permissions, notification channels and persistent indicators, LAN permission by target/API, SAF/photo/contact picker preference. Review Play target API, restricted SMS/call log/media policies, data safety, foreground service declaration and sensitive permission form before release. Do not ship full SMS/call log feature without required role or documented approved exception; distribution review is not guaranteed. Feature gating by build only for legitimate capability/policy differences, not bypass. Validate Android 17 local-network permission and minimum supported API on real hardware before advertising. F-Droid candidate only after dependency/build reproducibility and policy review; no mandatory Google services.
- Backup rules exclude device private keys and sensitive caches; OS permission revocation on resume reflected in capabilities. Upgrade tests across previous versions with encrypted cache and durable transfer. Uninstall removes app-private state and grants; user-visible external files remain. Document data ownership and re-pair behavior after reinstall.

### 11.3 GitHub/release workflow

Select provisional Apache-2.0 for first-party code (patent grant, permissive contribution), conditional on dependency/driver/codec review. Preserve third-party license notices and file-level licenses; if GPL/MPL components used, comply with source distribution and linkage obligations. Do not assume codec patent clearance from open-source code; legal review of H.264 distribution and regional patent obligations, use OS codec where appropriate and compatible fallback. Rustls, Tauri, Tokio, prost, SQLite, WebRTC, UniFFI, OpenCV and optional SDK runtime licenses reviewed against actual pinned revision and transitive dependencies; record SPDX IDs and source URLs in SBOM. No importing GPL code into incompatible proprietary or permissive package without compliance review. Driver samples have their own terms; audit before deriving.

Release pipeline: build unsigned from protected commit → tests and compatibility matrix → SBOM/third-party notices → artifact checksums/provenance → gated signing on trusted runner → verify signatures on clean OS → publish tagged release notes with supported/experimental/unsupported states → monitor issue tracker/security reports → patch or withdraw broken release. Never allow untrusted PR scripts access to signing keys. Add README purpose/screenshots/install/build/privacy/limitations, CONTRIBUTING quickstart and ADR template, CODE_OF_CONDUCT, SECURITY disclosure instructions, ISSUE/PR templates, CHANGELOG, architecture and protocol docs, migration and troubleshooting guides. Require two reviewers for auth/driver changes where maintainers available; solo seek independent review. Keep public roadmap, no fabricated benchmarks. Check Unify name/repository/package/domain/trademark before public launch; name availability not verified, rename if conflict. Maintain dependencies monthly or security-driven, backward compatibility policy (at least current and previous minor where feasible), deprecations before removal, release artifacts checksummed and signed. User reports should not include private notification text, keys, contacts or raw logs.

### 11.4 Definition of done checklist (every module)

- [ ] PRD requirement IDs implemented or explicitly gated/deferred, release matrix matches actual capability.
- [ ] Native permission/consent, owner-side grant, local stop, error and offline behavior tested; no bypass or hidden access.
- [ ] UI usable with accessibility, status/unsupported reason, settings and data cleanup; supported directions documented.
- [ ] Unit, protocol, integration, real-device and negative tests pass; performance measured where relevant.
- [ ] Dependencies/licenses and security reviewed; no private payload default logs; upgrade/uninstall behavior verified.
- [ ] User/developer docs, compatibility and known limitations updated; signed release artifacts tested.

## 12. Official documentation, learning resources and version verification

References below are direct primary-documentation entry points, not claims of successful implementation. The plan's platform feasibility is based on documentation review, with further verification required for exact toolchain versions, changing store policies, hardware/driver signing and distribution eligibility. Recheck at R0 and before each release. Exact dependency versions are intentionally not guessed; choose latest stable *compatible* combination, commit the lockfiles and record validation evidence. The Microsoft signing documentation must be interpreted for the specific driver class and release channel; preproduction/attestation is not a substitute for retail qualification.

### Android platform sources

| Ref | Official source / verification use |
|---|---|
| A01 | [Google Play target API level requirements](https://support.google.com/googleplay/android-developer/answer/11926878) — verify submission date, form factor and target; target latest stable compatible SDK. |
| A02 | [Android local network permission](https://developer.android.com/privacy-and-security/local-network-permission) — LAN permission rollout, target/version rules, system selection. |
| A03 | [Foreground service types](https://developer.android.com/develop/background-work/services/fgs/service-types) — service purpose, permissions, while-in-use requirements. |
| A04 | [Foreground service timeouts](https://developer.android.com/develop/background-work/services/fgs/timeout) — dataSync/mediaProcessing limits and timeout handling. |
| A05 | [Background work](https://developer.android.com/develop/background-work) and [user-initiated data transfer jobs](https://developer.android.com/develop/background-work/background-tasks/uidt) — WorkManager/job lifecycle, constraints. |
| A06 | [Android 10 privacy changes](https://developer.android.com/about/versions/10/privacy/changes) — clipboard access restrictions. |
| A07 | [NotificationListenerService](https://developer.android.com/reference/android/service/notification/NotificationListenerService) — authorized notification lifecycle. |
| A08 | [RemoteInput](https://developer.android.com/reference/android/app/RemoteInput) — app-provided reply inputs. |
| A09 | [Android 15 behavior changes](https://developer.android.com/about/versions/15/behavior-changes-all) — sensitive notification/OTP protections. |
| A10 | [Storage Access Framework](https://developer.android.com/training/data-storage/shared/documents-files), [Photo Picker](https://developer.android.com/training/data-storage/shared/photopicker), [Contacts Provider](https://developer.android.com/identity/providers/contacts-provider) — scoped content access. |
| A11 | [Play sensitive permission policy](https://support.google.com/googleplay/android-developer/answer/16558241), [Android 14 selected photos access](https://developer.android.com/about/versions/14/changes/partial-photo-video-access) — permission/distribution constraints. |
| A12 | [Media projection](https://developer.android.com/media/grow/media-projection), [MediaCodec](https://developer.android.com/reference/android/media/MediaCodec) — consent, service, token, rotation, stop, codec pipeline. |
| A13 | [Capture video and audio playback](https://developer.android.com/media/platform/av-capture) — source policy and audio restrictions. |
| A14 | [Build a default phone application](https://developer.android.com/develop/connectivity/telecom/dialer-app), [InCallService](https://developer.android.com/reference/android/telecom/InCallService) — role obligations and call controls. |
| A15 | [Sharing audio input](https://developer.android.com/media/platform/sharing-audio-input) — concurrency and privileged call capture limitations. |
| A16 | [Play SMS/call log policy](https://support.google.com/googleplay/android-developer/answer/10208820), [permission declaration](https://support.google.com/googleplay/android-developer/answer/9214102) — required permissions/approval. |
| A17 | [Play preview SMS/call log exceptions](https://support.google.com/googleplay/android-developer/answer/17225965) — connected-device companion possibility, not approval. |
| A18 | [BluetoothHidDevice](https://developer.android.com/reference/android/bluetooth/BluetoothHidDevice) — peripheral role, not generic Android input injection. |
| A19 | [Local-only hotspot](https://developer.android.com/develop/connectivity/wifi/localonlyhotspot) — local network without internet tethering. |
| A20 | [TetheringManager](https://developer.android.com/reference/android/net/TetheringManager) — current public API, permission/provisioning requirements. |
| A21 | [Android Keystore](https://developer.android.com/privacy-and-security/keystore), [CameraX](https://developer.android.com/media/camera/camerax), [USB overview](https://developer.android.com/develop/connectivity/usb) — protected keys, camera and USB capabilities. |

### Windows platform sources

| Ref | Official source / verification use |
|---|---|
| W01 | [Windows 10 lifecycle](https://learn.microsoft.com/en-us/lifecycle/products/windows-10-home-and-pro), [Windows release health](https://learn.microsoft.com/en-us/windows/release-health/) — supported builds and servicing. |
| W02 | [Indirect Display Driver model](https://learn.microsoft.com/en-us/windows-hardware/drivers/display/indirect-display-driver-model-overview), [Microsoft IddCx sample](https://github.com/microsoft/Windows-driver-samples/tree/main/video/IndirectDisplay) — real virtual monitors, UMDF/PnP/frame processing. |
| W03 | [Driver signing options](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/driver-signing-offerings), [driver code signing requirements](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-reqs) — WHCP/HLK, EV, preproduction limitations. |
| W04 | [Attestation signing](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-attestation), [WDK download](https://learn.microsoft.com/en-us/windows-hardware/drivers/download-the-wdk) — current requirements and toolchain; production signing still separate. |
| W05 | [Windows screen capture](https://learn.microsoft.com/en-us/windows/uwp/audio-video-camera/screen-capture) — WGC picker/support. |
| W06 | [Bluetooth HFP DDI](https://learn.microsoft.com/en-us/windows-hardware/drivers/audio/bluetooth-hfp-ddi-reference) — driver-level bypass audio interface, not evidence of ordinary Windows HF client API. |
| W07 | [Bluetooth Classic audio](https://learn.microsoft.com/en-us/windows-hardware/drivers/bluetooth/bluetooth-classic-audio) — Windows headset profiles and routing; verify supported role. |
| W08 | [MFCreateVirtualCamera](https://learn.microsoft.com/en-us/windows/win32/api/mfvirtualcamera/nf-mfvirtualcamera-mfcreatevirtualcamera), [IMFVirtualCamera](https://learn.microsoft.com/en-us/windows/win32/api/mfvirtualcamera/nn-mfvirtualcamera-imfvirtualcamera) — Win11 build 22000+, software capture source. |
| W09 | [SysVAD sample](https://learn.microsoft.com/en-us/samples/microsoft/windows-driver-samples/sysvad-virtual-audio-device-driver-sample/) — virtual audio driver starting point, not ready-made network microphone. |
| W10 | [WASAPI loopback](https://learn.microsoft.com/en-us/windows/win32/coreaudio/loopback-recording) — permitted playback capture. |
| W11 | [SendInput](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput) — integrity limitations. |
| W12 | [CreateSyntheticPointerDevice](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-createsyntheticpointerdevice) — pen/touch support and compatibility tests. |
| W13 | [Virtual HID Framework](https://learn.microsoft.com/en-us/windows-hardware/drivers/hid/virtual-hid-framework--vhf-) — separate native driver qualification. |
| W14 | [LockWorkStation](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-lockworkstation) — native lock only. |
| W15 | [Windows Data Protection API](https://learn.microsoft.com/en-us/windows/win32/secauthn/data-protection), [Global media transport session manager](https://learn.microsoft.com/en-us/uwp/api/windows.media.control.globalsystemmediatransportcontrolssessionmanager) — key protection and media controls. |

### Libraries, standards and reference projects

- L01 [Quinn](https://github.com/quinn-rs/quinn) — optional QUIC, review interop/crypto and licenses; [RFC 9000](https://www.rfc-editor.org/rfc/rfc9000).
- L02 [Rustls](https://github.com/rustls/rustls), [TLS 1.3 RFC 8446](https://www.rfc-editor.org/rfc/rfc8446), [Protocol Buffers](https://protobuf.dev/), [DNS-SD RFC 6763](https://www.rfc-editor.org/rfc/rfc6763) — vetted transport and wire/discovery standards.
- L03 [WebRTC native code](https://webrtc.googlesource.com/src/), [WebRTC](https://webrtc.org/), [libdatachannel](https://github.com/paullouisageneau/libdatachannel) — mature media transport, verify codecs and current license per pinned commit.
- L04 [Tauri 2](https://v2.tauri.app/), [UniFFI](https://mozilla.github.io/uniffi-rs/), [SQLite](https://sqlite.org/), [Tokio](https://tokio.rs/) — app framework/shared core/data.
- L05 [Syncthing](https://github.com/syncthing/syncthing), [Syncthing Android archived wrapper](https://github.com/syncthing/syncthing-android), [LocalSend](https://github.com/localsend/localsend), [KDE Connect](https://invent.kde.org/network/kdeconnect-kde), [scrcpy](https://github.com/Genymobile/scrcpy) — study design and license independently. scrcpy debugging transport is not normal Unify integration. Reference projects are not automatic dependencies or interoperability promises.

### 12.1 Sequential learning path (project-aligned)

| Sequence | Learn / resource | Small exercise before moving on |
|---|---|---|
| 1 | Git/GitHub, CLI and build fundamentals: [Pro Git](https://git-scm.com/book/en/v2), [GitHub Skills](https://skills.github.com/); programming data types, error handling, testing | repository with CI and unit-tested CLI; branching/review |
| 2 | Rust ownership/borrowing, enums/traits/errors, async concurrency: [The Rust Book](https://doc.rust-lang.org/book/), [Rustlings](https://github.com/rust-lang/rustlings), [Tokio tutorial](https://tokio.rs/tokio/tutorial) | bounded asynchronous client/server on localhost, clean cancellation |
| 3 | Networking: IP/subnet/routing, TCP/UDP, DNS, TLS, framing, backpressure, retransmission: [Beej's Guide](https://beej.us/guide/bgnet/), RFCs above, [Wireshark docs](https://www.wireshark.org/docs/) | LAN discovery and authenticated toy protocol using standard library, synthetic test only |
| 4 | Persistence: transactions, indexing, WAL, migrations: [SQLite docs](https://sqlite.org/docs.html); distributed consistency and idempotency | durable outbox that recovers after restart, no duplicate message |
| 5 | Frontend: TypeScript, React state/accessibility, Tauri IPC: [TypeScript handbook](https://www.typescriptlang.org/docs/handbook/intro.html), [React Learn](https://react.dev/learn), Tauri docs | tray-style desktop dashboard backed by mock agent |
| 6 | Kotlin/Android: [Android Basics with Compose](https://developer.android.com/courses/android-basics-compose/course), [Kotlin docs](https://kotlinlang.org/docs/home.html), lifecycle/coroutines/permissions/FGS/SAF | local document picker and cancelable transfer service, permission denial tests |
| 7 | FFI and native platform: UniFFI guide, [Android NDK](https://developer.android.com/ndk), [Windows Win32 development](https://learn.microsoft.com/en-us/windows/win32/), [C++ learning](https://learn.microsoft.com/en-us/cpp/) | native callback and file descriptor bridge with ownership tests; Windows tray/clipboard event mock |
| 8 | Synchronization: hashing, manifests, causal versions, tombstones, conflict preservation; [Syncthing documentation](https://docs.syncthing.net/) | two temporary directories with offline concurrent edits and conflict copies |
| 9 | Media: frame formats, encoding, RTP/RTCP, ICE, jitter, resampling, GPU surfaces: [WebRTC guides](https://webrtc.org/getting-started/overview), [Media Foundation](https://learn.microsoft.com/en-us/windows/win32/medfound/microsoft-media-foundation-sdk), Android media docs | explicitly consented test-pattern video/audio stream and latency measurement |
| 10 | Drivers: WDF/UMDF/PnP, WDK, IddCx, SysVAD, signing/HLK: [Windows driver development](https://learn.microsoft.com/en-us/windows-hardware/drivers/), W02–W04 | isolated lab sample study, then signed test plan; no weakening security on everyday machine |
| 11 | Security engineering: [OWASP ASVS](https://owasp.org/www-project-application-security-verification-standard/), [OWASP MASVS](https://mas.owasp.org/), [Rust fuzz book](https://rust-fuzz.github.io/book/) | threat model, parser fuzz, permission/revocation tests on own synthetic peers |
| 12 | Plugin/DAG design, release engineering: [GitHub Actions docs](https://docs.github.com/en/actions), [SPDX](https://spdx.dev/) and [Wasmtime docs](https://docs.wasmtime.dev/) | typed action registry, no-op dry run, signed release pipeline with synthetic fixtures |

For video-first learning, use official [Android Developers YouTube](https://www.youtube.com/@AndroidDevelopers), [Microsoft Developer](https://www.youtube.com/@MicrosoftDeveloper), and [freeCodeCamp](https://www.youtube.com/@freecodecamp) for introductory Rust/networking/React courses; cross-check old videos with current docs, especially Android permissions and WDK. Study in parallel with milestones: stages 1–7 before R2, 8 for R3, 9–10 for R4–R5, 11 throughout, 12 for R6. Do not try to learn all advanced driver/media material before writing core prototypes. Tutorials are learning aids; official API docs and actual device tests are authority.

### 12.2 Required R0 dependency/version decision record

Record component, exact version/commit, upstream release date, supported OS/ABI/SDK, license SPDX and transitive notices, build provenance, security advisories, chosen alternative, spike result and owner. Specifically verify Rust stable/MSRV, cargo crates and crypto provider; Tauri 2/Node LTS/WebView2; Kotlin/AGP/JDK/Gradle/Compose BOM/NDK/targetSdk; WDK/SDK/MSVC/IddCx versions; libwebrtc revision and binary redistribution; SQLite build flags; OCR language data and codecs. Freeze lockfiles and CI images only after compatible smoke tests; review upgrades quarterly or when security fixes require. This remains an open implementation task rather than invented exact version numbers.

## 13. Risk register and deferred/unsupported feature matrix

| Risk | Likelihood / impact | Mitigation and early validation | Release decision / fallback |
|---|---|---|---|
| Driver signing eligibility/cost, changed Microsoft policy | High / critical | SP01/08, W03/04, publisher/WHCP eligibility and qualified test hardware | Driver-free releases continue; real monitor/mic/gamepad gated; no security relaxation |
| GPU frame sharing or driver instability | High / high | SP01/11, bounded GPU pipeline, watchdog, HLK, sleep/upgrade tests | 720p30 first, lower quality, separate mirror; no true extend claim unless verified |
| Android background execution/OEM restrictions | High / high | SP06, legitimate FGS/UIDT/WorkManager, checkpoint and battery measurements | user-started/foreground, queued offline, no continuous guarantee |
| Clipboard background restriction | Certain / high | SP02, manual foreground first, optional reviewed genuine IME | automatic Android background clipboard unsupported for ordinary app |
| HFP/telephony/SMS roles/policy | High / high | SP04, documented public Windows HF route, Telecom role, policy approval and consenting hardware | native dialer/notification reply/contacts; no full call audio/SMS claims |
| Native Android input path | High / high | SP09 documented HID role and explicit OS authorization | in-app control or phone→PC M14 only, no protected input |
| SAF non-atomic/nonseekable provider | High / high | SP12 provider capability matrix, staging, quota, reconciliations | no-resume if needed, safe one-way copy; disable two-way/destructive |
| Sync conflicts/data loss | Medium / critical | property tests, preserve variants, explicit deletion/version policy | backup-only until correctness gate |
| Pairing/auth vulnerability | Medium / critical | independent review, negative tests, vetted TLS/crypto and no custom primitives | block external release until resolved |
| Media CPU/thermal/latency | High / high | SP11 hardware probes, bounded buffers, adaptive quality and measured metrics | lower quality/resolution, fewer streams, disable unsupported codec |
| Virtual camera consumer compatibility | Medium / high | SP07 Windows 11 MF API and reference apps | in-app preview, no system-camera claim |
| Plugin sandbox failure | Medium / high | isolated processes/least capability, malicious fixtures, no native sandbox claim | trusted manual extension only or defer SDK runtime |
| Scope creep / solo capacity | High / high | freeze R2 gates, independent milestones, actual velocity | defer optional subfeatures, not remove catalogue; no full parity in 12 weeks |
| License/codec patent and redistribution | Medium / high | SBOM, upstream license and legal review | select compatible dependency/codec, no binary redistribution until clear |
| OS API/version/policy change | High / high | support matrix, runtime capabilities, quarterly doc review | disable only affected capability, maintain core protocol |
| Multicast/isolation/USB/hotspot | High / medium | SP13, manual route, test connectivity policies | routable LAN required; guided hotspot only |
| Cross-platform feature parity | High / medium | portable core, native adapters, protocol negotiation | Windows/Android first, other OS future, explicit support matrix |

| Module | Deferred or conditional subfeatures and reason | Earliest gate |
|---|---|---|
| 01 | remote browse, multi-recipient/tuning/compression; USB/direct transport provider-specific | R3, SP12/13 |
| 02 | true monitor signed driver, hardware FPS/DPI/pen, USB, multiple displays; mirroring separate | SP01/11, R4–R6 |
| 03 | automatic background Android read unsupported; rich/image, optional actual IME privacy review | SP02, R3+ |
| 04 | Windows→native Android HID role unverified; multitouch, cross-OS arbitrary object drag unsupported | SP09/R5; file drag via M01 |
| 05 | RemoteInput/dismiss/DND only when permitted; sensitive notifications never guaranteed | SP03/R2–R3 |
| 06 | contacts edits/cache, call audio/control/handoff/log, full SMS/MMS/RCS; third-party private calls/chats unsupported without official adapter | SP04/R5, role/policy/hardware approval |
| 07 | two-way albums/deletion, similarity suggestions, offline originals optional | R3/R5 after M09 |
| 08 | authorized input and playback audio conditional, recording opt-in only | SP05/09/R4–R5 |
| 09 | mirror deletion, two-way multi-peer, delta and versions conditional on provider | R3 one-way/R5 advanced |
| 10 | system virtual camera Win11+ and consumer qualification, optional blur/framing | SP07/R5 |
| 11 | system mic signed driver, recording opt-in, AEC route-specific | SP08/R5 |
| 12 | reverse Android playback source opt-out, per-app capture, multi-receiver drift | R4/R6 |
| 13 | browser adapters, page/timestamp, app integrations only exposed interfaces | R3+ |
| 14 | gamepad signed device, macros typed only, presentation notes app-dependent | R3/R5 |
| 15 | unsupported players/controls disabled, optional adapter handoff | R3+ |
| 16 | unsupported CPU/temp/runtime/signal shown unknown; history optional | R2/R3 |
| 17 | sound/volume/vibration obey OS, offline no remote ring; no tracking or DND bypass | R3 |
| 18 | presence unreliable, no automatic unlock | R5 |
| 19 | local OCR/searchable PDF and language data after core scanner | R3/R5 |
| 20 | reminders OS scheduling, read receipts and synced deletion opt-in | R2/R3 |
| 21 | automatic tether/credential sharing restricted; guided mode, local-only hotspot distinct | SP13/R6 |
| 22 | pen pressure/tilt/hover/eraser/app support conditional; mouse fallback not full pen | SP09/R5 |
| 23 | actual sandbox and catalogue/publisher review, native extensions trusted only | R6 |
| 24 | visual graph, advanced parallel/scheduled actions, approved call/DND/display triggers depend on modules; no hidden sensitive action | R3 typed engine/R6 |

Future adapters: Linux/macOS evaluate native clipboard, capture, virtual display and input separately; iOS/iPadOS require platform-specific sandbox/background/notification restrictions review and must not be advertised before feasible. Optional opt-in relay/VPN not in initial release, no public exposure; separate threat model, authentication, privacy and cost before design.

## 14. Immediate next actions and final project decision

1. Preserve original PRD; adopt this plan as a proposed baseline and commit requirement matrix.
2. Inventory exact Windows/Android builds/hardware, available time, team and signing eligibility; update scope assumptions.
3. Execute SP01–SP06/SP10 with pass/fail evidence before locking feature dates. Make the IddCx prototype an independent high-priority flagship workstream.
4. Approve architecture ADRs, choose exact compatible dependency versions, generate issue backlog from Appendix A and establish security/permission tests before pairing real private devices.
5. Follow R0–R2 weekly roadmap; release only documented supported modules and keep experimental drivers separately labeled. R3–R6 implement complete continuity vision without cutting platform-restricted features silently.

The recommended outcome is a coherent cross-device platform with shared trust, transport, resource, realtime, input and event systems. The MVP deliberately demonstrates more than file sharing, and the long-term design supports the full 24-module vision. No software, driver, signing, performance, store acceptance or hardware compatibility has been tested by this planning exercise; those are explicit implementation gates. Team, budget, exact versions and branding availability are unresolved rather than invented.

## Appendix A — Requirement-to-work-package traceability (source PRD §5)

Every functional bullet has a stable requirement ID, original source line number and corresponding §8 work package. Each configuration option is recorded individually (semicolon-separated clauses in the PRD are retained as one option where they are inseparable); settings are owned by the module and its UI, permission and persistence work packages. Original acceptance paragraphs are retained as test gates. This is a coverage checklist, not an implementation status report: all rows are planned, conditional or future per §§2, 8 and 13. A mapping means a task must satisfy the requirement, not that its design is already verified. PRD wording is retained to prevent silent scope changes.

### A.01 Module 01 — Universal file sharing (P0)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M01-R01 | 173 | M01-T01 | **Send files and folders:** select single or multiple files; drag and drop on desktop; use Android document picker or native share menu; support directory structures where the OS permits them; show total size and item count before sending. |
| M01-R02 | 174 | M01-T01 | **Send text and links:** accept text snippets, URLs and share intents; display safe previews and offer copying or opening after user confirmation. |
| M01-R03 | 175 | M01-T01 | **Recipient selection:** show trusted online peers and their available storage where authorized; support multi-recipient transfer with independent status per recipient. |
| M01-R04 | 176 | M01-T02 | **Incoming requests:** show verified sender, file names/types, total size and available space; accept, decline or select destination. Default to asking; optional auto-accept only for specifically trusted peers and explicitly configured safe destinations/file categories. |
| M01-R05 | 177 | M01-T04 | **Windows integration:** Explorer context menu or supported share integration, drag-and-drop targets and tray quick-send action. |
| M01-R06 | 178 | M01-T01 | **Android integration:** registered share target, Storage Access Framework/document picker for user-authorized files and directories, and appropriate download/media destination handling. |
| M01-R07 | 179 | M01-T04 | **Transfer queue:** concurrent or sequential transfers, configurable concurrency, pause/resume/cancel, retry, per-file and overall progress, bytes transferred, throughput and estimated time remaining. |
| M01-R08 | 180 | M01-T03 | **Resumable protocol:** persistent transfer manifests and validated completed chunks; resume after Wi-Fi interruption, app restart or device reconnection without restarting every byte; detect changes to the source file and restart or warn as needed. |
| M01-R09 | 181 | M01-T03 | **Integrity:** verify file contents using a suitable checksum/hash, optionally verify chunks, write to temporary paths and commit only when valid. Never silently overwrite existing files. |
| M01-R10 | 182 | M01-T03 | **Performance:** stream data instead of reading whole large files into memory; adjustable chunking/concurrency and bandwidth limits; benchmark before claiming that parallel transfers improve speed. |
| M01-R11 | 183 | M01-T04 | **History:** sender, receiver, time, size, status, destination and optional filename visibility; open location, repeat transfer, clear history. |
| M01-R12 | 184 | M01-T05 | **Remote folder browsing:** separately enabled, read-only by default, restricted to user-selected shared directories; list files, preview supported metadata, request download; never expose arbitrary filesystem paths. |
| M01-R13 | 185 | M01-T04 | **Network modes:** same LAN, supported direct/hotspot modes and optional USB transport; manual connection and QR-based pairing/discovery assistance. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M01-S01 (PRD L189): Download folder per device/file type.
- [ ] M01-S02 (PRD L189): collision policy (ask, keep both, skip, explicit replace).
- [ ] M01-S03 (PRD L189): concurrency.
- [ ] M01-S04 (PRD L189): bandwidth cap.
- [ ] M01-S05 (PRD L189): metered-network policy.
- [ ] M01-S06 (PRD L189): auto-accept allowlist.
- [ ] M01-S07 (PRD L189): maximum transfer size.
- [ ] M01-S08 (PRD L189): history retention.
- [ ] M01-S09 (PRD L189): notification behavior.
- [ ] M01-S10 (PRD L189): optional compression for suitable file types.
- [ ] M01-S11 (PRD L189): keep partial data for resuming or delete on cancellation.

**Acceptance gate:**
- [ ] M01-AC (PRD L193): Transfer a mixed collection and a multi-GB file between supported Windows/Android peers; interrupt and resume the large transfer; verify matching hashes; demonstrate phone-to-tablet transfer with PC offline; reject an unpaired or revoked sender; prevent path traversal and unintended overwrites; present insufficient-storage and inaccessible-file errors clearly.

### A.02 Module 02 — Wireless and USB extended display (P2; flagship feasibility spike early)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M02-R01 | 203 | M02-T01 | **Extended mode:** Windows recognizes an additional virtual display; user can drag windows between primary and remote displays, use the normal Windows display layout, and disconnect safely. |
| M02-R02 | 204 | M02-T02 | **Duplicate mode:** mirror a selected desktop monitor to the receiver; optionally support window-only streaming in a separate mode. |
| M02-R03 | 205 | M02-T01 | **Display management:** create/remove supported virtual display instances; choose monitor placement, orientation, resolution, refresh rate, scaling/DPI and fullscreen/windowed receiver experience where supported. |
| M02-R04 | 206 | M02-T02 | **Video capture and encoding:** obtain permitted display frames; use hardware encoding where available, software fallback where viable; support negotiated codecs and pixel formats; avoid storing screen content by default. |
| M02-R05 | 207 | M02-T02 | **Receiver rendering:** low-latency decoding, correct aspect ratio, fit/fill options, rotation, color handling, letterboxing and reconnect/blank-screen indicators. |
| M02-R06 | 208 | M02-T03 | **Adaptive quality:** react to congestion, packet loss, decoder performance and thermal constraints; selectable presets such as Low latency, Balanced and High quality; manual bitrate/FPS limits. |
| M02-R07 | 209 | M02-T04 | **Touch and stylus:** map input to the correct remote desktop region; basic taps, dragging, multi-touch or gesture mapping where supported; evaluate pressure, tilt, eraser and palm-rejection behavior for stylus-compatible tablets. |
| M02-R08 | 210 | M02-T04 | **Audio:** optional desktop playback audio stream with mute, volume and synchronization settings; respect protected content and OS capture policies. |
| M02-R09 | 211 | M02-T03 | **Transport:** wireless LAN first or USB where supported; communicate actual connection type; reconnect safely if available. |
| M02-R10 | 212 | M02-T05 | **Multiple displays:** future support for more than one receiver, independently negotiated quality and display placement, within CPU/GPU/network limits. |
| M02-R11 | 213 | M02-T05 | **Session controls:** explicit start, active session indicator, pause, end, change quality, fit/rotate, disconnect and emergency local stop; cleanly restore display state after failures. |

**Additional feasibility/catalogue/template requirements:**
- [ ] M02-X01 (PRD L221; all related tasks / §2 spike): True Windows extension likely requires a Windows Indirect Display Driver (IddCx) or another documented virtual-display solution. Validate driver development, supported Windows editions, signing, installation/uninstallation, security and redistribution before committing to the feature. A mirroring prototype is useful but must not be presented as an extended monitor. Evaluate Windows graphics capture/DXGI/Media Foundation and Android MediaCodec; exact stack is not fixed. Touch/stylus injection and pen pressure require their own platform feasibility checks. Do not require users to disable driver-signing protections.

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M02-S01 (PRD L217): Mode (extend/duplicate/window).
- [ ] M02-S02 (PRD L217): preferred monitor.
- [ ] M02-S03 (PRD L217): 720p/1080p/native or other negotiated resolution.
- [ ] M02-S04 (PRD L217): 30/60 FPS or supported rate.
- [ ] M02-S05 (PRD L217): orientation.
- [ ] M02-S06 (PRD L217): scale.
- [ ] M02-S07 (PRD L217): codec preference.
- [ ] M02-S08 (PRD L217): bitrate.
- [ ] M02-S09 (PRD L217): adaptive quality.
- [ ] M02-S10 (PRD L217): touch/stylus toggles.
- [ ] M02-S11 (PRD L217): audio.
- [ ] M02-S12 (PRD L217): fullscreen.
- [ ] M02-S13 (PRD L217): keep-screen-awake during session.
- [ ] M02-S14 (PRD L217): USB/LAN preference.
- [ ] M02-S15 (PRD L217): reconnect policy.

**Acceptance gate:**
- [ ] M02-AC (PRD L225): Windows detects a real second display and a window can be moved onto the tablet; basic pointer/touch mapping is correct across orientation/resolution changes; report measured latency, bitrate and dropped frames on reference hardware; disconnect and restart without stranded invisible windows or orphan virtual displays; reject unauthorized viewers.

### A.03 Module 03 — Universal clipboard (P0/P1)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M03-R01 | 235 | M03-T01 | Bidirectional text and URL sharing when OS access is available; explicit send/paste actions as a reliable fallback. |
| M03-R02 | 236 | M03-T02 | Image clipboard transfer and supported rich-text/HTML formats; preserve format metadata and offer plain-text fallback. |
| M03-R03 | 237 | M03-T02 | Per-peer sync direction: send only, receive only, both, manual only or disabled. |
| M03-R04 | 238 | M03-T04 | Optional shared clipboard history with timestamp, origin device, type, search and pinned reusable snippets. |
| M03-R05 | 239 | M03-T03 | Deduplicate content, prevent rebroadcast loops and resolve rapid competing updates; never overwrite a clipboard unexpectedly when manual mode is enabled. |
| M03-R06 | 240 | M03-T04 | Allow one-time send, copy received content on demand, clear history and expire entries automatically. |
| M03-R07 | 241 | M03-T04 | Exclude marked sensitive content, allow app/category exclusions when signals exist, suppress obvious one-time codes and never claim perfect sensitive-data detection. |
| M03-R08 | 242 | M03-T04 | Do not sync content from password managers or protected sources when identifiable; provide a private mode and immediate pause. |

**Additional feasibility/catalogue/template requirements:**
- [ ] M03-X01 (PRD L250; all related tasks / §2 spike): Ordinary Android apps cannot freely read the clipboard in the background on modern Android. Use foreground/user-initiated sharing and supported keyboard or other official integrations only after validation. Do not claim seamless system-wide monitoring on all phones. Receiving content may also require user-visible interaction depending on OS version and foreground state.

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M03-S01 (PRD L246): Automatic/manual mode.
- [ ] M03-S02 (PRD L246): peer allowlist and direction.
- [ ] M03-S03 (PRD L246): text/images/rich text toggles.
- [ ] M03-S04 (PRD L246): maximum item size.
- [ ] M03-S05 (PRD L246): history on/off.
- [ ] M03-S06 (PRD L246): retention period and item count.
- [ ] M03-S07 (PRD L246): pinned snippets.
- [ ] M03-S08 (PRD L246): sensitive filtering.
- [ ] M03-S09 (PRD L246): per-device notifications.
- [ ] M03-S10 (PRD L246): optional Android keyboard integration after explicit user opt-in and separate privacy review.

**Acceptance gate:**
- [ ] M03-AC (PRD L254): Text sent explicitly from Android arrives on Windows and vice versa; images work where negotiated; no clipboard feedback loops occur; private mode stops syncing; history clearing and expiry work; restricted background behavior is explained and does not trigger attempts to circumvent the OS.

### A.04 Module 04 — Universal mouse and keyboard (P2)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M04-R01 | 264 | M04-T01 | **Device layout:** graphical arrangement of phone/tablet/PC relative to each other; support horizontal and vertical adjacency, different screen dimensions and orientation changes. |
| M04-R02 | 265 | M04-T01 | **Input handoff:** move the pointer across a configured edge or press a shortcut to transfer control; return control locally through a dedicated key, visible session action or disconnect. |
| M04-R03 | 266 | M04-T03 | **Input types:** movement, taps/clicks, dragging, scroll, typing, supported modifier combinations and navigation keys; investigate multi-touch or gesture translation separately. |
| M04-R04 | 267 | M04-T01 | **Mapping:** translate coordinates, resolution and orientation correctly; prevent accidental handoffs using optional edge dwell or modifier requirements. |
| M04-R05 | 268 | M04-T03 | **Clipboard continuity:** allow authorized clipboard send when switching devices, independent of remote input permission. |
| M04-R06 | 269 | M04-T04 | **Cross-device drag and drop:** evaluate supported application/file integration; transfer shared files through Module 01, not through a simulated cross-OS filesystem. Do not claim arbitrary app-object dragging. |
| M04-R07 | 270 | M04-T04 | **Session management:** show active controller and target on both devices, require target-side authorization, stop on lock/disconnect/revocation and provide local emergency stop. |
| M04-R08 | 271 | M04-T02 | **Input permission model:** investigate documented Bluetooth HID and supported explicit Android integration; never inject input into protected screens or circumvent device locks. Restrict optional accessibility capabilities to their disclosed purpose and approved platform policy. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M04-S01 (PRD L275): Device arrangement.
- [ ] M04-S02 (PRD L275): handoff edges.
- [ ] M04-S03 (PRD L275): hotkey.
- [ ] M04-S04 (PRD L275): edge delay.
- [ ] M04-S05 (PRD L275): cursor speed and scrolling direction.
- [ ] M04-S06 (PRD L275): keyboard layout.
- [ ] M04-S07 (PRD L275): allowed peers.
- [ ] M04-S08 (PRD L275): session timeout.
- [ ] M04-S09 (PRD L275): text/clipboard handoff.
- [ ] M04-S10 (PRD L275): automatic reconnection of transport but no silent restart of remote control.

**Acceptance gate:**
- [ ] M04-AC (PRD L279): Control a supported unlocked tablet from the PC while the tablet runs an Android app; return control instantly; map portrait and landscape correctly; stop upon target-side cancellation and network loss; document unsupported inputs and platform limitations.

### A.05 Module 05 — Unified notification center (P0/P1)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M05-R01 | 289 | M05-T01 | Obtain explicitly granted Android notification listener access; explain its breadth before requesting it. |
| M05-R02 | 290 | M05-T01 | Sync opted-in app notifications with sender device, app name/icon, time, title and permitted text; do not send restricted or redacted fields. |
| M05-R03 | 291 | M05-T02 | Support live arrival/update/removal, deduplication, grouping by app/conversation/device, read/unread states and optional search. |
| M05-R04 | 292 | M05-T02 | Native Windows toast integration and desktop dashboard notification center; choose whether to show toast, silent list entry or nothing. |
| M05-R05 | 293 | M05-T03 | Reply via supported notification actions (e.g., RemoteInput) with user-authored text and explicit action; display failure if the originating app does not accept the reply. |
| M05-R06 | 294 | M05-T03 | Synchronized dismissal when supported, including opt-in dismissal on the originating device; prevent loops and avoid claiming that dismissal marks a message read. |
| M05-R07 | 295 | M05-T01 | App-specific and peer-specific filtering; allowlist recommended, especially for communication and financial apps; hide previews or entire categories. |
| M05-R08 | 296 | M05-T04 | Focus/DND mode integration where the platform grants it; respect source OS notification settings and do not override safety/system notifications. |
| M05-R09 | 297 | M05-T01 | Suppress sensitive items and lock-screen previews when appropriate; no OTP collection or forwarding by default; sensitive filtering is best-effort and not a guarantee. |
| M05-R10 | 298 | M05-T04 | Optional short-lived history; no permanent archive of private message content by default; remove data on module revocation. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M05-S01 (PRD L302): Allowed apps and peers.
- [ ] M05-S02 (PRD L302): toast behavior.
- [ ] M05-S03 (PRD L302): sound.
- [ ] M05-S04 (PRD L302): preview visibility.
- [ ] M05-S05 (PRD L302): synchronization direction.
- [ ] M05-S06 (PRD L302): grouping.
- [ ] M05-S07 (PRD L302): optional history/retention.
- [ ] M05-S08 (PRD L302): dismissal sync.
- [ ] M05-S09 (PRD L302): reply action.
- [ ] M05-S10 (PRD L302): quiet hours.
- [ ] M05-S11 (PRD L302): pause all.
- [ ] M05-S12 (PRD L302): allow notifications only when PC is unlocked.

**Acceptance gate:**
- [ ] M05-AC (PRD L306): A permitted notification appears once on the PC and updates/removes correctly; an excluded app never appears; supported reply works; an unsupported action is clearly disabled; lock/pause/revoke clears or hides sensitive content according to policy; disconnected peers cannot retrieve notification history unless explicitly configured.

### A.06 Module 06 — Calls, messages and contacts (P2/P3)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M06-R01 | 316 | M06-T01 | Search, list and view authorized contacts, display name, selected phone numbers and optional contact photo. |
| M06-R02 | 317 | M06-T01 | Support read-only remote browse as the first milestone; optional local cache with encryption and expiration. |
| M06-R03 | 318 | M06-T01 | Choose individual contact/account scopes where available; distinguish device contact data from cloud/account-specific data. |
| M06-R04 | 319 | M06-T01 | Optional create/edit of approved contact changes after explicit confirmation on appropriate endpoint; validate formats and show before/after state. |
| M06-R05 | 320 | M06-T01 | Handle multiple numbers, duplicates, missing fields, contact changes, deletions and merge conflicts; do not propagate destructive edits by default. |
| M06-R06 | 321 | M06-T01 | Export selected contacts to VCF only when initiated by the user; allow cache removal and permission revocation. |
| M06-R07 | 325 | M06-T02 | Incoming-call notification with permitted caller identification and ringing status. |
| M06-R08 | 326 | M06-T02 | Desktop dialer: select contact or enter number, initiate a supported request on the phone, and show confirmation/state on the appropriate device. |
| M06-R09 | 327 | M06-T02 | Where supported, answer/decline/end a call and show duration, mute and audio routing controls; never silently answer calls. |
| M06-R10 | 328 | M06-T02 | Optional call audio through a supported Bluetooth Hands-Free Profile integration or documented platform mechanism; use PC microphone/speakers or selected headset with visible active call state. |
| M06-R11 | 329 | M06-T02 | Supported call handoff between phone and PC audio route; retain phone as the actual cellular endpoint. |
| M06-R12 | 330 | M06-T02 | Display permitted recent call information only if access is available and explicitly enabled; optional local history with deletion/retention controls. |
| M06-R13 | 331 | M06-T02 | Clearly distinguish cellular calls from third-party VoIP calls. Do not promise access to WhatsApp, Signal, Telegram or other apps' private call streams or controls. |
| M06-R14 | 332 | M06-T02 | Emergency calling, premium-rate dialing and unsupported actions should remain with the phone's native dialer; no automatic outbound calls through automations in the initial scope. |
| M06-R15 | 336 | M06-T03 | Notification-based replies are the initial messaging path, using Module 05 and source-app-supported actions. |
| M06-R16 | 337 | M06-T03 | Optional SMS conversation view, message composition, recipient selection and send confirmation only where official APIs, required roles and distribution rules allow. |
| M06-R17 | 338 | M06-T03 | Support delivery/failure state when available; prevent duplicate sends after retries; no bulk messaging. |
| M06-R18 | 339 | M06-T03 | Handle attachments/MMS/RCS as separate feasibility items; do not imply that SMS API support grants access to RCS or encrypted app conversations. |
| M06-R19 | 340 | M06-T03 | Allow selecting a contact/number, entering text and explicitly sending it; never automatically import all private chats or capture message history through unsupported methods. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M06-S01 (PRD L344): Separate switches for contacts, calls, call audio, call history, SMS and notification replies.
- [ ] M06-S02 (PRD L344): trusted peers.
- [ ] M06-S03 (PRD L344): contact cache scope.
- [ ] M06-S04 (PRD L344): audio input/output.
- [ ] M06-S05 (PRD L344): incoming call alerts.
- [ ] M06-S06 (PRD L344): message preview and retention.
- [ ] M06-S07 (PRD L344): optional confirmation on phone.
- [ ] M06-S08 (PRD L344): disconnect and purge controls.

**Acceptance gate:**
- [ ] M06-AC (PRD L348): Evaluate Android contacts/telecom APIs, default dialer/SMS role requirements, SMS and Call Log permission distribution policies, Bluetooth HFP roles and Windows public Bluetooth audio capabilities. The presence of Bluetooth does not prove that an ordinary Windows application can act as a fully integrated hands-free client. Prototype and validate call audio before promising it. A release may support read-only contacts, incoming call notifications and opening the native dialer without supporting full calls/SMS. Test only with consenting test accounts/devices and ordinary test calls; verify that permissions denied or revoked disable the relevant action and erase cached private data as configured.

### A.07 Module 07 — Unified gallery and photo synchronization (P1)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M07-R01 | 358 | M07-T01 | **Remote gallery browse:** enumerate authorized photos/videos and albums through platform media APIs or selected folders; display owning device, date, dimensions, type and optional size. |
| M07-R02 | 359 | M07-T01 | **Thumbnail service:** generate/request appropriately sized thumbnails; lazy loading, pagination, cache limits and placeholders for offline originals. |
| M07-R03 | 360 | M07-T02 | **Original media:** preview supported photos/videos and download full-resolution originals on request; preserve exact bytes where possible; open with the native viewer/editor. |
| M07-R04 | 361 | M07-T03 | **Automatic backup:** send new approved photos/videos from phone/tablet to selected PC folder; one-way backup is the safe default. Resume after interruption, verify checksums and show last successful backup. |
| M07-R05 | 362 | M07-T03 | **Album synchronization:** choose specific albums or media categories (camera, screenshots, downloads, videos); optional two-way mode later with explicit deletion/conflict rules. |
| M07-R06 | 363 | M07-T03 | **Deduplication:** use exact content hashes and metadata; optional visually similar image detection only as a non-destructive suggestion; never silently delete originals. |
| M07-R07 | 364 | M07-T02 | **Metadata:** retain timestamps, EXIF and orientation when preserving original files; optional metadata stripping for deliberate sharing/export; treat location metadata as sensitive. |
| M07-R08 | 365 | M07-T04 | **Search/filter:** date range, device, album, filename, type, favorites and backup status; optional local-only indexing. |
| M07-R09 | 366 | M07-T02 | **Editing:** basic crop/rotate or open in local image editor; save derivatives or approved replacements, preserving originals by default. |
| M07-R10 | 367 | M07-T03 | **Storage management:** show per-device and backup storage, queued media, failures, available space and thumbnail cache size. |
| M07-R11 | 368 | M07-T04 | **Offline access:** cache selected thumbnails/originals only when authorized; clearly label unavailable remote files. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M07-S01 (PRD L372): Selected albums.
- [ ] M07-S02 (PRD L372): photo/video toggles.
- [ ] M07-S03 (PRD L372): backup destination.
- [ ] M07-S04 (PRD L372): Wi-Fi-only/charging-only policy.
- [ ] M07-S05 (PRD L372): maximum size.
- [ ] M07-S06 (PRD L372): schedule.
- [ ] M07-S07 (PRD L372): duplicate handling.
- [ ] M07-S08 (PRD L372): originals versus thumbnails.
- [ ] M07-S09 (PRD L372): cache budget.
- [ ] M07-S10 (PRD L372): preserve metadata.
- [ ] M07-S11 (PRD L372): date-based folder organization.
- [ ] M07-S12 (PRD L372): one-way/two-way mode.
- [ ] M07-S13 (PRD L372): retention and deletion policy.

**Acceptance gate:**
- [ ] M07-AC (PRD L376): Browse an authorized album without downloading every original; download and verify a selected full-resolution image; back up new photos only once; recover after interrupted backup; excluded albums stay excluded; source deletion does not delete the PC backup in default mode; revoked access removes remote browsing and handles cached copies transparently.

### A.08 Module 08 — Android screen mirroring and authorized remote control (P2)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M08-R01 | 386 | M08-T01 | User-initiated screen sharing via supported Android screen capture APIs with required system confirmation; respect per-session consent and protected content restrictions. |
| M08-R02 | 387 | M08-T01 | Render a resizable window/fullscreen view on PC with orientation change support, resolution/quality selection and aspect-ratio preservation. |
| M08-R03 | 388 | M08-T02 | Hardware encoding/decoding where available, network adaptation, dropped frame reporting and bounded latency/buffering. |
| M08-R04 | 389 | M08-T04 | Optional authorized mouse/keyboard input when a documented and supported method exists; view-only by default; local stop always available. |
| M08-R05 | 390 | M08-T03 | Optional device audio capture only where OS and originating app allow; no hidden microphone capture; separate audio permission and mute control. |
| M08-R06 | 391 | M08-T03 | User-initiated screenshot and recording features with clear indicators and explicit destination/retention; recording off by default. |
| M08-R07 | 392 | M08-T02 | USB and LAN transports where supported; session reconnection must honor OS consent requirements. |
| M08-R08 | 393 | M08-T01 | Support active-session toolbar, pause/stop, resize, quality, rotation, mute, and explicit permission state. Never display protected or locked content by bypassing restrictions. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M08-S01 (PRD L397): View-only/authorized control.
- [ ] M08-S02 (PRD L397): quality/codec/bitrate/FPS.
- [ ] M08-S03 (PRD L397): fit or fill.
- [ ] M08-S04 (PRD L397): audio.
- [ ] M08-S05 (PRD L397): portrait/landscape.
- [ ] M08-S06 (PRD L397): keep awake during session.
- [ ] M08-S07 (PRD L397): USB/LAN preference.
- [ ] M08-S08 (PRD L397): screenshot/recording location and visible controls.

**Acceptance gate:**
- [ ] M08-AC (PRD L401): Evaluate Android MediaProjection and MediaCodec plus permitted audio playback capture. Study scrcpy as an existing example of a debugging-based approach, but do not assume its ADB-based capabilities are available to an ordinary app or require debugging for standard end users. Demonstrate consented view-only streaming with orientation changes and measurable quality; verify that stopping/revoking projection immediately stops frames and audio; document supported input separately. Reject unauthorized session requests.

### A.09 Module 09 — Automatic file and folder synchronization (P1/P2)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M09-R01 | 411 | M09-T01 | Create sync jobs mapping explicitly selected source and destination directories on two or more trusted devices; display mode, status and current files. |
| M09-R02 | 412 | M09-T01 | Modes: one-way copy, one-way mirror (destructive option with separate confirmation), two-way synchronization, and backup/versioned mode. |
| M09-R03 | 413 | M09-T01 | Initial scan, change detection via filesystem events where reliable and periodic reconciliation; Android document providers may need polling or provider-specific handling. |
| M09-R04 | 414 | M09-T01 | File manifest with metadata, content hashes and stable identifiers where available; detect rename/move opportunities without falsely treating different files as identical. |
| M09-R05 | 415 | M09-T02 | Incremental transfer of changed files; optional block-level delta transfer for large compatible files after benchmarking; reuse resumable transfer layer. |
| M09-R06 | 416 | M09-T02 | Offline queue and resume; reconcile changes when peers reconnect; ensure operations are idempotent and not lost after crashes. |
| M09-R07 | 417 | M09-T03 | Conflict detection when both sides modify the same file; preserve conflict copies, show device/time provenance and offer keep A, keep B, keep both or manual resolution; never silently merge arbitrary binary documents. |
| M09-R08 | 418 | M09-T04 | Version history for selected folders, storage/retention limits, restore previous file versions, deletion recovery/trash and explicit destructive operations. |
| M09-R09 | 419 | M09-T05 | Include/exclude rules, hidden/system file exclusions, maximum file size, bandwidth throttling, sync scheduling and selective folder sync. |
| M09-R10 | 420 | M09-T04 | Handle case-sensitivity differences, unsupported names, timestamps, symlinks, permissions, locked files and storage exhaustion; avoid symlink escapes and unsafe path traversal. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M09-S01 (PRD L424): Folder mapping.
- [ ] M09-S02 (PRD L424): sync mode.
- [ ] M09-S03 (PRD L424): conflict naming.
- [ ] M09-S04 (PRD L424): deletion propagation.
- [ ] M09-S05 (PRD L424): version count/age/storage.
- [ ] M09-S06 (PRD L424): excludes/globs.
- [ ] M09-S07 (PRD L424): charging/unmetered policy.
- [ ] M09-S08 (PRD L424): priority.
- [ ] M09-S09 (PRD L424): polling interval.
- [ ] M09-S10 (PRD L424): bandwidth.
- [ ] M09-S11 (PRD L424): manual/automatic scheduling.
- [ ] M09-S12 (PRD L424): pause, rescan, verify, restore and unlink job.

**Acceptance gate:**
- [ ] M09-AC (PRD L428): Create, modify and rename files and observe correct convergence; change the same file independently while offline and preserve both variants; recover an interrupted transfer; restore a prior version; ensure default backups survive source deletion and out-of-scope paths remain inaccessible; show errors rather than silently dropping incompatible names.

### A.10 Module 10 — Continuity Camera (P2)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M10-R01 | 438 | M10-T01 | Select front/rear or other camera exposed by the device; preview framing locally before starting and show capture indicator throughout. |
| M10-R02 | 439 | M10-T02 | Send video via authenticated low-latency media session and render desktop preview. |
| M10-R03 | 440 | M10-T03 | Provide a documented virtual-camera integration so compatible Windows apps can select Unify Camera; evaluate OS-version compatibility, signing/registration and fallback preview mode. |
| M10-R04 | 441 | M10-T01 | Resolution/FPS/aspect ratio negotiation; autofocus, exposure, zoom, orientation, camera switch and torch control where available and user-enabled. |
| M10-R05 | 442 | M10-T02 | Optional microphone stream through Module 11; separate consent and device selection. |
| M10-R06 | 443 | M10-T02 | Optional background blur or framing correction as future local processing, not a requirement for core function. |
| M10-R07 | 444 | M10-T02 | Pause, resume and stop; prevent another peer from starting capture without fresh visible consent; handle phone calls, thermal limits and camera-in-use errors gracefully. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M10-S01 (PRD L448): Camera selection.
- [ ] M10-S02 (PRD L448): resolution.
- [ ] M10-S03 (PRD L448): FPS.
- [ ] M10-S04 (PRD L448): bitrate.
- [ ] M10-S05 (PRD L448): orientation/mirror preview.
- [ ] M10-S06 (PRD L448): focus/exposure.
- [ ] M10-S07 (PRD L448): zoom.
- [ ] M10-S08 (PRD L448): local preview.
- [ ] M10-S09 (PRD L448): quality preset.
- [ ] M10-S10 (PRD L448): LAN/USB.
- [ ] M10-S11 (PRD L448): microphone.
- [ ] M10-S12 (PRD L448): keep awake.
- [ ] M10-S13 (PRD L448): battery/thermal policy.

**Acceptance gate:**
- [ ] M10-AC (PRD L452): Start camera with explicit phone consent, view a stream on PC, expose it to at least one supported Windows camera consumer if virtual integration is viable, and stop immediately from either device. No camera capture should continue after stop, lock policy or revocation.

### A.11 Module 11 — Wireless microphone (P2)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M11-R01 | 462 | M11-T01 | Select available microphone input; show device-side permission prompt and active recording indicator; test level before streaming. |
| M11-R02 | 463 | M11-T02 | Stream audio using low-latency transport with suitable codec, jitter buffering and sample-rate handling; adjust quality for network conditions. |
| M11-R03 | 464 | M11-T03 | Desktop audio input integration through supported OS virtual audio mechanisms; if not feasible initially, provide an in-app receiver and document that it is not a system microphone. |
| M11-R04 | 465 | M11-T02 | Volume/gain, mute, optional noise suppression, echo cancellation where relevant and input meter. |
| M11-R05 | 466 | M11-T04 | Start/stop/pause from either endpoint; automatic termination when permission revoked or connection lost; no recording by default. |
| M11-R06 | 467 | M11-T02 | Handle audio focus, microphone-in-use, Bluetooth headset and interruption behavior where supported. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M11-S01 (PRD L471): Input source.
- [ ] M11-S02 (PRD L471): sample rate/channels where supported.
- [ ] M11-S03 (PRD L471): codec/bitrate.
- [ ] M11-S04 (PRD L471): gain.
- [ ] M11-S05 (PRD L471): mute.
- [ ] M11-S06 (PRD L471): noise suppression.
- [ ] M11-S07 (PRD L471): echo cancellation.
- [ ] M11-S08 (PRD L471): latency preset.
- [ ] M11-S09 (PRD L471): output/virtual device selection.
- [ ] M11-S10 (PRD L471): timeout.
- [ ] M11-S11 (PRD L471): optional explicit recording destination if implemented.

**Acceptance gate:**
- [ ] M11-AC (PRD L475): Authorized audio reaches PC with measured latency, no unintended recording, clear mute state and reliable shutdown; supported virtual input is visible to a reference application if claimed; unauthorized requests cannot start the microphone.

### A.12 Module 12 — Universal audio streaming (P2)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M12-R01 | 485 | M12-T01 | Capture permitted Windows playback audio from a chosen output/session or supported app source, then stream to phone/tablet. |
| M12-R02 | 486 | M12-T03 | Optional reverse Android playback streaming only where the OS and source app allow; do not bypass DRM or protected content. |
| M12-R03 | 487 | M12-T01 | Choose receiver speaker/headset using supported OS audio routing; volume, mute and audio focus control. |
| M12-R04 | 488 | M12-T02 | Low-latency audio codec, buffering/jitter handling, resampling, packet loss concealment and reconnect behavior. |
| M12-R05 | 489 | M12-T03 | Optional multiple receiver playback as a future feature; clock synchronization and drift compensation before claiming synchronized audio. |
| M12-R06 | 490 | M12-T02 | Pair with screen streaming for audio/video synchronization where enabled. |
| M12-R07 | 491 | M12-T01 | No background capture unless user has intentionally started a visible active session; local stop and no default recording. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M12-S01 (PRD L495): Source and target.
- [ ] M12-S02 (PRD L495): quality/latency presets.
- [ ] M12-S03 (PRD L495): volume.
- [ ] M12-S04 (PRD L495): mute.
- [ ] M12-S05 (PRD L495): output routing.
- [ ] M12-S06 (PRD L495): buffer.
- [ ] M12-S07 (PRD L495): stream-only or supported local-and-remote playback.
- [ ] M12-S08 (PRD L495): A/V sync offset.
- [ ] M12-S09 (PRD L495): charging/metered network policy.

**Acceptance gate:**
- [ ] M12-AC (PRD L499): Stream permitted PC playback to Android; switch output/mute; reconnect or terminate gracefully; measure end-to-end latency and audio gaps; prevent protected or unauthorized capture; stop playback and capture immediately when ended.

### A.13 Module 13 — Universal Handoff (P1/P2)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M13-R01 | 509 | M13-T01 | Share current URL or selected browser tabs using native share actions and optional browser extensions with narrow permissions. |
| M13-R02 | 510 | M13-T01 | Open a shared webpage in a selected/default browser on another device after user approval or a configured trusted action. |
| M13-R03 | 511 | M13-T02 | Transfer a selected document reference and, when necessary, transfer the authorized file itself; open it in a compatible app. |
| M13-R04 | 512 | M13-T03 | Transfer supported reading position, PDF page, media timestamp or playback state when exposed through documented app integrations. |
| M13-R05 | 513 | M13-T03 | Optional supported app/session handoff via application adapters; do not claim arbitrary process/session restoration or access to private app state. |
| M13-R06 | 514 | M13-T01 | Handoff inbox/recent activity with device provenance, timestamp, expiry and one-click open/copy/download. |
| M13-R07 | 515 | M13-T03 | Offer target-device suggestions and explicit receive/open prompts; do not automatically launch untrusted URLs or executable files. |
| M13-R08 | 516 | M13-T02 | Detect unavailable target application and offer a fallback such as URL, file or plain text. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M13-S01 (PRD L520): Preferred browser/viewer.
- [ ] M13-S02 (PRD L520): device allowlist.
- [ ] M13-S03 (PRD L520): activity types.
- [ ] M13-S04 (PRD L520): auto-offer/explicit send.
- [ ] M13-S05 (PRD L520): expiration.
- [ ] M13-S06 (PRD L520): history.
- [ ] M13-S07 (PRD L520): opening confirmation.
- [ ] M13-S08 (PRD L520): browser extension permissions.
- [ ] M13-S09 (PRD L520): optional app adapter list.

**Acceptance gate:**
- [ ] M13-AC (PRD L524): Continue a webpage from phone to PC; share a document and open a compatible local copy; hand off a supported media/page position if implemented; expired/revoked links cannot be retrieved through Unify; unsupported applications have a clear fallback.

### A.14 Module 14 — Wireless controller, touchpad and presentation remote (P1)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M14-R01 | 534 | M14-T01 | Touchpad mode: pointer movement, tap/click, two-finger scroll or other supported gestures, left/right buttons and optional drag lock. |
| M14-R02 | 535 | M14-T01 | Keyboard mode: user-entered text, common navigation keys, shortcuts and supported keyboard layouts; no background key logging. |
| M14-R03 | 536 | M14-T02 | Presentation mode: previous/next slide, start/end presentation where supported, timer, optional notes from explicit presentation integration, and pointer control. |
| M14-R04 | 537 | M14-T02 | Media remote: common playback and volume commands using Module 15. |
| M14-R05 | 538 | M14-T04 | Gamepad mode: optional buttons, analog axes and customizable mapping through documented virtual controller interfaces; compatibility with each game not guaranteed. |
| M14-R06 | 539 | M14-T03 | Macro pad: user-configurable, clearly labeled shortcuts and approved application actions; no hidden scripts, protected-system input, arbitrary remote shell or unattended input. |
| M14-R07 | 540 | M14-T03 | Layout customization, presets, accessibility sizing, vibration/haptic feedback where available, and optional orientation changes. |
| M14-R08 | 541 | M14-T04 | Explicit per-session target confirmation; PC tray shows active controller; stop on lock, disconnect, revocation or user action. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M14-S01 (PRD L545): Sensitivity.
- [ ] M14-S02 (PRD L545): acceleration.
- [ ] M14-S03 (PRD L545): scroll direction.
- [ ] M14-S04 (PRD L545): gesture mapping.
- [ ] M14-S05 (PRD L545): keyboard layout.
- [ ] M14-S06 (PRD L545): remote profiles.
- [ ] M14-S07 (PRD L545): buttons/haptics.
- [ ] M14-S08 (PRD L545): session timeout.
- [ ] M14-S09 (PRD L545): target screen/application where supported.
- [ ] M14-S10 (PRD L545): allowlist and stop shortcut.

**Acceptance gate:**
- [ ] M14-AC (PRD L549): Use phone as a presentation remote and touchpad on an unlocked authorized PC; local stop immediately ends input; disconnect cannot leave held keys/buttons; unauthorized devices cannot send commands; gamepad and macro pad are independently testable optional features.

### A.15 Module 15 — Universal media controls (P1)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M15-R01 | 559 | M15-T01 | Discover available media sessions using platform APIs or opt-in application/browser integrations. |
| M15-R02 | 560 | M15-T01 | Show allowed now-playing metadata: title, artist, album, artwork, playback position and source device/application. |
| M15-R03 | 561 | M15-T02 | Play/pause, next/previous, seek, skip intervals, mute and volume where supported. |
| M15-R04 | 562 | M15-T01 | Select active session when multiple players are open; show unavailable controls instead of guessing. |
| M15-R05 | 563 | M15-T02 | Update metadata/state without command feedback loops; integrate native Windows/Android media controls where feasible. |
| M15-R06 | 564 | M15-T03 | Support apps such as VLC, Spotify and browser media only through the interfaces they actually expose; no guarantee of individual app support. |
| M15-R07 | 565 | M15-T03 | Optional handoff of supported track/URL and playback position via Module 13; never bypass subscription or content restrictions. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M15-S01 (PRD L569): Allowed peers/apps.
- [ ] M15-S02 (PRD L569): metadata/artwork privacy.
- [ ] M15-S03 (PRD L569): volume scope.
- [ ] M15-S04 (PRD L569): default player.
- [ ] M15-S05 (PRD L569): widget/tile shortcuts.
- [ ] M15-S06 (PRD L569): refresh behavior.
- [ ] M15-S07 (PRD L569): hide media state on lock.
- [ ] M15-S08 (PRD L569): enable playback control separately from viewing.

**Acceptance gate:**
- [ ] M15-AC (PRD L573): Control at least one supported player from a second device, observe synchronized metadata, handle multiple sessions and unavailable controls, and stop sending state after permission revocation.

### A.16 Module 16 — Device health monitoring (P0/P1)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M16-R01 | 583 | M16-T01 | Device name, platform/type, online/offline status, last seen time, current connection type and supported capabilities. |
| M16-R02 | 584 | M16-T01 | Battery percentage, charging/discharging state and estimated runtime only when reliably provided by OS; show unknown instead of fabricated values. |
| M16-R03 | 585 | M16-T02 | Available storage, device-level memory/CPU/temperature metrics where documented and authorized; avoid collecting private app usage or process details by default. |
| M16-R04 | 586 | M16-T02 | Network signal/quality where exposed, connection latency and approximate transfer throughput; distinguish measured values from OS-reported metrics. |
| M16-R05 | 587 | M16-T03 | Configurable low-battery and low-storage notifications; optional notify when a charging device reaches a chosen threshold. |
| M16-R06 | 588 | M16-T03 | Dashboard cards, tray summaries and optional history charts with a bounded retention period. |
| M16-R07 | 589 | M16-T03 | Device availability events for the automation engine; suppress repeated alerts and handle stale readings. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M16-S01 (PRD L593): Metric selection.
- [ ] M16-S02 (PRD L593): peer visibility.
- [ ] M16-S03 (PRD L593): refresh interval.
- [ ] M16-S04 (PRD L593): alert thresholds.
- [ ] M16-S05 (PRD L593): notification cooldown.
- [ ] M16-S06 (PRD L593): history enabled/disabled.
- [ ] M16-S07 (PRD L593): retention.
- [ ] M16-S08 (PRD L593): low-power mode.
- [ ] M16-S09 (PRD L593): show stale values with timestamp or hide them.

**Acceptance gate:**
- [ ] M16-AC (PRD L597): Show accurate available battery/charging state across three devices; mark a disconnected device offline and metrics stale; avoid repeated alerts; disable monitoring per peer; demonstrate negligible idle overhead on reference hardware.

### A.17 Module 17 — Find my device (P1)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M17-R01 | 607 | M17-T01 | Send an authenticated ring request to a personally owned, paired and previously enabled device. |
| M17-R02 | 608 | M17-T01 | Play a recognizable sound, optionally vibrate and display an identifiable Unify screen/notification; obey OS audio, DND and permission constraints. |
| M17-R03 | 609 | M17-T01 | Clearly identify the requesting paired device and offer local stop plus remote cancellation; use a short timeout to prevent nuisance ringing. |
| M17-R04 | 610 | M17-T02 | Display online/offline and last connected time; optionally show coarse connection status or network label if explicitly enabled, not a fabricated geographic position. |
| M17-R05 | 611 | M17-T02 | Rate-limit repeated requests; allow disabling ring requests per peer; respect revoked access and local stop. |
| M17-R06 | 612 | M17-T02 | Optional audible confirmation that a device has received the request; show unreachable/failure state instead of claiming success. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M17-S01 (PRD L616): Allowed peers.
- [ ] M17-S02 (PRD L616): ring sound.
- [ ] M17-S03 (PRD L616): supported volume.
- [ ] M17-S04 (PRD L616): vibration.
- [ ] M17-S05 (PRD L616): duration.
- [ ] M17-S06 (PRD L616): rate limit.
- [ ] M17-S07 (PRD L616): availability/last seen visibility.
- [ ] M17-S08 (PRD L616): local opt-out. Do not offer silent tracking, location history, geofencing, hidden GPS collection or DND bypass.

**Acceptance gate:**
- [ ] M17-AC (PRD L620): Ring and stop a consenting paired tablet; stop locally even if network is interrupted; an offline device is marked unreachable; unauthorized or rate-limited requests fail safely.

### A.18 Module 18 — Proximity-based PC locking (P2)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M18-R01 | 630 | M18-T01 | Explicitly enable a particular phone as a proximity signal and select the PC to lock. |
| M18-R02 | 631 | M18-T01 | Use permitted Bluetooth or connection-presence signals; treat signal strength and Wi-Fi disconnect as unreliable approximations, not precise distance measurements. |
| M18-R03 | 632 | M18-T01 | Configurable grace period, debounce, confirmation/warning, retry and cooldown to reduce false locks during short network interruptions. |
| M18-R04 | 633 | M18-T02 | Show rule status and reason for locking; pause temporarily from PC or stop the rule entirely. |
| M18-R05 | 634 | M18-T02 | Use a documented Windows lock action; never store credentials, unlock automatically or bypass the native sign-in screen. |
| M18-R06 | 635 | M18-T02 | Do not interpret connection presence as authentication; proximity is only a convenience signal. Evaluate relay/spoofing and false-negative limitations. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M18-S01 (PRD L639): Enabled peer.
- [ ] M18-S02 (PRD L639): absence timeout.
- [ ] M18-S03 (PRD L639): warning duration.
- [ ] M18-S04 (PRD L639): detection transport.
- [ ] M18-S05 (PRD L639): pause duration.
- [ ] M18-S06 (PRD L639): cooldown.
- [ ] M18-S07 (PRD L639): behavior on sleep/restart.
- [ ] M18-S08 (PRD L639): explicit handling when the phone is powered off or battery is depleted.

**Acceptance gate:**
- [ ] M18-AC (PRD L643): An opted-in PC locks after sustained absence of its selected phone; a brief disconnect does not immediately lock it; disabling the feature stops the rule; normal Windows authentication is always required to unlock.

### A.19 Module 19 — Continuity document scanner (P1/P2)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M19-R01 | 653 | M19-T01 | User-initiated camera capture or select an existing authorized image. |
| M19-R02 | 654 | M19-T01 | Document edge detection with manual corner adjustment, perspective correction, crop, rotate and contrast/grayscale modes; preserve source image if requested. |
| M19-R03 | 655 | M19-T02 | Multi-page scanning, reorder, retake/remove pages, preview and choose output name. |
| M19-R04 | 656 | M19-T02 | Export JPEG/PNG or multi-page PDF; configure output quality, compression and page size. |
| M19-R05 | 657 | M19-T03 | Optional local OCR for searchable text/PDF as a later enhancement; no mandatory cloud processing. |
| M19-R06 | 658 | M19-T03 | Send through the existing file transfer service to selected peer/folder; open in desktop app or save to an approved workspace path after user confirmation. |
| M19-R07 | 659 | M19-T03 | Optional desktop import request: PC asks phone to begin a scan; phone must approve and start the camera itself. |
| M19-R08 | 660 | M19-T03 | Handle temporary files, cancellation, insufficient storage and encrypted transfer; never retain scanned documents longer than the selected policy. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M19-S01 (PRD L664): Output type.
- [ ] M19-S02 (PRD L664): page dimensions.
- [ ] M19-S03 (PRD L664): image quality.
- [ ] M19-S04 (PRD L664): color/grayscale.
- [ ] M19-S05 (PRD L664): compression.
- [ ] M19-S06 (PRD L664): OCR language if supported.
- [ ] M19-S07 (PRD L664): destination.
- [ ] M19-S08 (PRD L664): filename convention.
- [ ] M19-S09 (PRD L664): save source image.
- [ ] M19-S10 (PRD L664): temporary file retention.
- [ ] M19-S11 (PRD L664): automatic desktop open prompt.

**Acceptance gate:**
- [ ] M19-AC (PRD L668): Capture a three-page document, crop/reorder, export a readable PDF and deliver it to PC; cancel without unintended saved/shared copies; refuse camera access if permission denied; verify that selected quality and destination are respected.

### A.20 Module 20 — Personal device messaging and inbox (P0/P1)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M20-R01 | 678 | M20-T01 | Compose and send plain-text notes, URLs and small authorized attachments to one or multiple paired devices. |
| M20-R02 | 679 | M20-T01 | Inbox and outbox grouped by peer; timestamps, delivery state, read state if enabled, retry and search. |
| M20-R03 | 680 | M20-T02 | Offline queue with configurable expiry; deliver once when the peer reconnects; distinguish queued, sent and acknowledged. |
| M20-R04 | 681 | M20-T03 | Copy text, open links after confirmation, pin/save notes and clear items individually or in bulk. |
| M20-R05 | 682 | M20-T03 | Optional local reminder flag and due date; reminders use OS scheduling and are independent of remote messaging. |
| M20-R06 | 683 | M20-T01 | Share from Android or desktop quick-send UI; integrate large attachments through Module 01. |
| M20-R07 | 684 | M20-T03 | Optional synchronized deletion, disabled by default; explain that a delivered note may already have been copied or saved by the receiving device. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M20-S01 (PRD L688): Allowed peers.
- [ ] M20-S02 (PRD L688): notifications.
- [ ] M20-S03 (PRD L688): preview visibility.
- [ ] M20-S04 (PRD L688): message size.
- [ ] M20-S05 (PRD L688): attachment limit.
- [ ] M20-S06 (PRD L688): offline queue expiry.
- [ ] M20-S07 (PRD L688): history retention.
- [ ] M20-S08 (PRD L688): read receipts.
- [ ] M20-S09 (PRD L688): synchronized deletion.
- [ ] M20-S10 (PRD L688): pinned notes.

**Acceptance gate:**
- [ ] M20-AC (PRD L692): Send a note while recipient is offline, deliver it once on reconnection, open a shared URL only after user action, and clear history; reject unpaired sender and handle expired notes correctly.

### A.21 Module 21 — Hotspot continuity (P3)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M21-R01 | 702 | M21-T01 | Detect available connectivity state and optionally suggest an existing paired phone's hotspot as a connection option. |
| M21-R02 | 703 | M21-T01 | Offer user-initiated access to Android's supported tethering/hotspot settings or documented capability when available. |
| M21-R03 | 704 | M21-T01 | Provide explicit connection guidance, compatible network discovery and a clear status once laptop joins the user-authorized hotspot. |
| M21-R04 | 705 | M21-T03 | If credential sharing is supported, use explicit per-session approval and secure local transport/storage; avoid storing hotspot passwords by default and never log them. |
| M21-R05 | 706 | M21-T01 | Warn about mobile data use, roaming, battery drain and metered connection; honor existing OS restrictions and user-defined transfer limits. |
| M21-R06 | 707 | M21-T02 | Reconnect Unify after the network change, without assuming the hotspot always permits peer communication. |
| M21-R07 | 708 | M21-T03 | Do not change tethering settings silently, bypass OS/vendor policies, harvest credentials or auto-connect to an untrusted access point. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M21-S01 (PRD L712): Suggest hotspot when offline.
- [ ] M21-S02 (PRD L712): preferred paired phone.
- [ ] M21-S03 (PRD L712): metered policy.
- [ ] M21-S04 (PRD L712): pause large transfers.
- [ ] M21-S05 (PRD L712): prompt on mobile data.
- [ ] M21-S06 (PRD L712): forget connection.
- [ ] M21-S07 (PRD L712): optional reconnect only through documented OS mechanisms.

**Acceptance gate:**
- [ ] M21-AC (PRD L716): Android hotspot/tethering APIs vary and can require privileged access. A supported initial result may be a guided user-confirmed workflow rather than automatic hotspot activation. Demonstrate that the user can establish a connection and resume Unify communication after the network switch; show unsupported state when no permitted API exists.

### A.22 Module 22 — Digital drawing tablet and stylus bridge (P2/P3)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M22-R01 | 726 | M22-T01 | Tablet input surface with mapped desktop region, orientation, aspect ratio and calibration controls. |
| M22-R02 | 727 | M22-T02 | Capture user-initiated stylus/touch events: position, contact state, pressure, tilt, hover, eraser and buttons only when hardware/OS exposes them. |
| M22-R03 | 728 | M22-T01 | Distinguish finger and stylus input, optional palm rejection, smoothing and configurable pressure curve. |
| M22-R04 | 729 | M22-T02 | Send low-latency input events to an explicitly approved desktop session; prevent stale/held input when disconnected. |
| M22-R05 | 730 | M22-T02 | Integrate with supported Windows Ink/pen or virtual input interfaces; validate application support and signing requirements separately. A basic mouse-mode fallback must not be described as full pressure-sensitive pen support. |
| M22-R06 | 731 | M22-T03 | Configurable application profiles for drawing/annotation programs; shortcut buttons, undo/redo, brush size or zoom/pan gestures where supported. |
| M22-R07 | 732 | M22-T03 | Integrate with Module 02 for pen-display mode; standalone mode remains useful without a video stream. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M22-S01 (PRD L736): Mapped monitor/region.
- [ ] M22-S02 (PRD L736): calibration.
- [ ] M22-S03 (PRD L736): orientation.
- [ ] M22-S04 (PRD L736): absolute/relative mode if supported.
- [ ] M22-S05 (PRD L736): pressure curve.
- [ ] M22-S06 (PRD L736): smoothing.
- [ ] M22-S07 (PRD L736): tilt/eraser.
- [ ] M22-S08 (PRD L736): touch gestures.
- [ ] M22-S09 (PRD L736): palm rejection.
- [ ] M22-S10 (PRD L736): shortcut buttons.
- [ ] M22-S11 (PRD L736): latency preset.
- [ ] M22-S12 (PRD L736): app profiles.
- [ ] M22-S13 (PRD L736): emergency stop.

**Acceptance gate:**
- [ ] M22-AC (PRD L740): Draw on an unlocked authorized Windows application from the tablet; demonstrate coordinate accuracy and measured latency; demonstrate varying pressure in a reference app only if full pen integration works; stop on disconnect/revocation and document unsupported stylus features.

### A.23 Module 23 — Plugin SDK and extension catalogue (P2/P3)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M23-R01 | 750 | M23-T01 | Documented extension API for capability declaration, permission-scoped requests, typed events, user-approved actions, module lifecycle and supported UI contributions. |
| M23-R02 | 751 | M23-T01 | Versioned plugin manifest: ID, name, version, author, license, compatible core versions, platform requirements, declared permissions, entry points and optional configuration schema. |
| M23-R03 | 752 | M23-T03 | Local extension installation, enable/disable, update/remove, compatibility checks, error reporting and revocation of granted permissions. |
| M23-R04 | 753 | M23-T02 | Prefer isolated or restricted extension environments where practical; clearly distinguish trusted native extensions from genuinely sandboxed plugins; never claim sandboxing that has not been tested. |
| M23-R05 | 754 | M23-T04 | Extension catalogue/marketplace as a future opt-in discovery service; show source repository, release hash, publisher, license, permissions and review status; no automatic execution of unreviewed code. |
| M23-R06 | 755 | M23-T01 | Example extensions: browser-tab handoff, supported media player adapter, note-taking integration, transfer destination adapter or extra dashboard widget. |
| M23-R07 | 756 | M23-T01 | Developer documentation, starter template, mock peer/test harness, sample plugins and contribution guidelines. |
| M23-R08 | 757 | M23-T02 | Plugin failure must not crash the connectivity core; resource limits, timeout, cancellation and logs with sensitive content removed. |
| M23-R09 | 758 | M23-T02 | No plugin may bypass device permissions or active-session consent; no default arbitrary shell execution or unrestricted filesystem access. |

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M23-S01 (PRD L762): Enabled extensions.
- [ ] M23-S02 (PRD L762): permission review.
- [ ] M23-S03 (PRD L762): per-peer capabilities.
- [ ] M23-S04 (PRD L762): trusted sources.
- [ ] M23-S05 (PRD L762): update checks.
- [ ] M23-S06 (PRD L762): manual installation.
- [ ] M23-S07 (PRD L762): debug logs.
- [ ] M23-S08 (PRD L762): compatibility status.
- [ ] M23-S09 (PRD L762): uninstall and optional data purge.

**Acceptance gate:**
- [ ] M23-AC (PRD L766): An example plugin registers a feature and exchanges permitted events between peers; incompatible extension is rejected; disable/revoke stops its actions; malformed or crashing plugin is isolated as designed; catalogue information does not misrepresent security review.

### A.24 Module 24 — Cross-device automation engine (P2)

| Requirement | PRD line | Work package | Source requirement |
|---|---:|---|---|
| M24-R01 | 776 | M24-T01 | Trigger: a supported event starts a rule. |
| M24-R02 | 777 | M24-T01 | Conditions: optional checks determine whether actions are allowed. |
| M24-R03 | 778 | M24-T01 | Actions: one or more typed, permission-scoped module actions execute locally or on paired devices. |
| M24-R04 | 779 | M24-T01 | Branching: if/else, sequential execution, and optional parallel action groups. |
| M24-R05 | 780 | M24-T01 | Delay/schedule: bounded delays, time windows, recurrence where supported; respect Android background execution constraints. |
| M24-R06 | 781 | M24-T04 | Error policy: stop, skip, retry with bounded backoff, or notify the user; never retry non-idempotent actions blindly. |
| M24-R07 | 782 | M24-T04 | Execution state: pending, running, waiting for consent, completed, partially completed, skipped, cancelled or failed. |
| M24-R08 | 800 | M24-T05 | Templates and simple form-based rule editor first; optional visual node graph with drag/drop, connectors and condition branches later. |
| M24-R09 | 801 | M24-T05 | Show each node's device target, parameters, required permissions and availability before activation. |
| M24-R10 | 802 | M24-T01 | Validate workflow for cycles, missing peers, invalid parameters and unsupported capabilities; display clear errors. |
| M24-R11 | 803 | M24-T05 | Dry-run mode that lists intended actions without accessing sensitive data or making changes. |
| M24-R12 | 804 | M24-T05 | Manual run, enable/disable, duplicate, import/export versioned definitions and local execution history. |
| M24-R13 | 805 | M24-T05 | Execution logs with event time, action status, failure reason and retry count; redact private payloads; stop ongoing rule and cancel queued actions. |
| M24-R14 | 806 | M24-T04 | Rate limits, deduplication, cooldown, idempotency, queue bounds, timeout and loop prevention; design deterministic event handling when multiple devices generate the same event. |
| M24-R15 | 807 | M24-T01 | Define where each rule is hosted: local controlling device, source device or a selected always-on PC; never imply a rule will run while its executor is offline. |

**Additional feasibility/catalogue/template requirements:**
- [ ] M24-X01 (PRD L786; T02): Device connected/disconnected; selected network connected; charging started/stopped; battery threshold; storage threshold; scheduled time; new authorized media/file; transfer completed/failed; permitted notification category; manually activated workflow; supported media state changed; approved call-state event; display session started/ended; sync job completed/conflict detected.
- [ ] M24-X02 (PRD L790; T02): Target online; peer identity matches; time/day window; battery/charging status; available storage; connection type or metered status; selected folder/job state; feature permission granted; foreground/unlocked status if available; currently active session; configured cooldown; user confirmation.
- [ ] M24-X03 (PRD L794; T03): Send selected file/text/note; start permitted backup or folder sync; show notification; offer to open an approved URL/document or configured local application; request extended-display session; request media session action; set supported DND/focus mode with explicit permission; pause/resume a transfer; ring an opted-in device with limits; lock the configured PC; run another approved workflow with cycle detection.
- [ ] M24-X04 (PRD L796; T03): Camera, microphone, screen sharing, calls and remote input must retain their normal per-session consent. A rule may present an offer/request for these features but must never silently activate capture or remote control. Do not provide arbitrary remote shell/script execution, hidden surveillance actions or automatic messaging/calling to third parties in the initial workflow engine.
- [ ] M24-X05 (PRD L813; T06): Study mode | Laptop and tablet connect; manually enabled | Offer tablet extended-display session, open configured study workspace, request supported phone DND setting, synchronize selected coursework folder.
- [ ] M24-X06 (PRD L814; T06): Photo backup | Phone connects to approved home network while charging | Run one-way backup of selected albums; notify on completion/failure.
- [ ] M24-X07 (PRD L815; T06): Incoming call | Approved call-state event and active PC media session | Pause supported media playback, show notification; optionally resume afterward when appropriate.
- [ ] M24-X08 (PRD L816; T06): Charging sync | Tablet begins charging on unmetered network | Start selected folder sync if destination is online and has sufficient storage.
- [ ] M24-X09 (PRD L817; T06): Low battery | Selected device falls below configured threshold | Show one alert on opted-in peers with cooldown.
- [ ] M24-X10 (PRD L818; T06): Desk departure | Selected phone absent for configured grace period | Warn and lock the opted-in Windows PC, subject to Module 18 safeguards.
- [ ] M24-X11 (PRD L819; T06): Transfer completed | Authorized file arrives | Notify the user and offer to open its folder; no automatic execution of files.
- [ ] M24-X12 (PRD L820; T06): Presentation mode | User manually starts workflow | Open configured local presentation, offer phone controller session, request DND where permitted.

**Configuration acceptance checklist** (implement schema, defaults, UI, grant checks, validation, persistence and tests; use module task(s) in §8; conditional options disabled with reason):
- [ ] M24-S01 (PRD L824): Rule owner/executor.
- [ ] M24-S02 (PRD L824): enabled state.
- [ ] M24-S03 (PRD L824): triggers.
- [ ] M24-S04 (PRD L824): conditions.
- [ ] M24-S05 (PRD L824): actions.
- [ ] M24-S06 (PRD L824): per-rule/peer permissions.
- [ ] M24-S07 (PRD L824): schedule.
- [ ] M24-S08 (PRD L824): retry and timeout.
- [ ] M24-S09 (PRD L824): concurrency.
- [ ] M24-S10 (PRD L824): dry run.
- [ ] M24-S11 (PRD L824): log retention.
- [ ] M24-S12 (PRD L824): cooldown.
- [ ] M24-S13 (PRD L824): offline queue policy.
- [ ] M24-S14 (PRD L824): notification behavior.
- [ ] M24-S15 (PRD L824): stop button.

**Acceptance gate:**
- [ ] M24-AC (PRD L828): Create and run at least three real workflows spanning two or more modules; demonstrate condition branching, duplicate event suppression, offline handling, failure reporting and cancellation. A rule cannot access disabled modules, silently start sensitive sessions or run after its permission is revoked. Export and import a validated rule without transferring secrets.
- [ ] M24-AC (PRD L830): ---

**Coverage audit:** 24 modules; 213 functional bullets mapped; 249 settings clauses retained; additional feasibility/automation catalogues/templates and all module acceptance paragraphs retained. Requirements within a source bullet may require multiple subtasks; do not close a mapped task until every clause in that bullet is tested or explicitly marked deferred.


## Appendix B — Cross-cutting specification traceability

| PRD section | Plan coverage / gate |
|---|---|
| §1 overview, goals and non-goals | §1 scope and peer equality; §9 authorization/privacy; §13 future platform and no bypass; §11 open-source |
| §2 principles/use cases | §1/4 local-first and modular; §7 accessibility; M02/03/07/09/13/14/20/24 study, development, media, communication, travel and home workspace scenarios |
| §3 Windows/Android experience and pairing | §5.1 onboarding protocol, §7 route/screen matrix, tray, share target, widgets/tiles/biometric gate, tablet adaptive layout |
| §4 shared connectivity | §3 runtime, §4 contracts, §5 discovery/routes, pairing, encryption, capability negotiation, sessions, retries, revocation, state/version; §9 enforcement |
| §5 full 24 modules | §8 individual design and tasks; Appendix A every functional bullet and settings/acceptance; §13 conditional/deferred matrix |
| §6.1 privacy/authorization | §5.2 storage/retention, §9.1 grant matrix, §11 backup/uninstall |
| §6.2 threat model | §9.2 threats and tests, §5 pairing/protocol, §10 security gates |
| §6.3 reliability/integrity | §5.1 idempotency, §5.2 transaction/migrations, §8 transfer/sync/media, §9.3 invariants, §10 faults |
| §6.4 performance | §5 QoS, §8 resource constraints, §10 measurement matrix |
| §6.5 accessibility/localization | §7 application design and §10 UI tests |
| §6.6 diagnostics/support | §7 settings, §9.3 self-test, §11 documentation/redaction |
| §7 architecture/candidates/repo | §§3–5 decisions, §7 structure, §12 library verification |
| §8 feasibility | §2 official constraints/spikes, §12 sources, §13 fallbacks |
| §9 priorities/targets/matrix | §1 MVP, §6 chronological plan, §10 measurable gates, §13 deferred features |
| §10 open source/DoD | §11 signed distribution, GitHub, compliance and feature checklist |
| §11 planning brief | §§1–14 and Appendices A–B; all 15 required planning outputs covered; exact dependency versions and actual hardware/store/driver validation remain implementation gates |

**End of master implementation plan.**
