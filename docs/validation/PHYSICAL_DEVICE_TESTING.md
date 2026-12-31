# Unify — Physical Device Testing Guide (Windows PC, Android Phone, Android Tablet)

Use matching artifacts from the same `AI/BUILD_INFO.json` revision:
- **Windows:** Extract [unify-windows-x64-portable.zip](../../AI/unify-windows-x64-portable.zip) outside the repo and run `unify-desktop.exe` (no dev server required).
- **Android (phone & tablet):** Install [Unify-Android.apk](../../AI/Unify-Android.apk) on both devices.

> All status indicators below reflect actual verified state on this machine. Optional kernel drivers that were not approved/installed are marked explicitly.

---

## 1. Initial Setup, Discovery, Pairing and Connection Verification
- **Devices:** Windows PC + Android phone + Android tablet (all on the same Wi-Fi network — not Guest/AP-isolated Wi-Fi).
- **Important network check:** On Windows, keep Windows Firewall enabled and allow **Unify** on Private/Local networks when prompted. Note that extracting a portable ZIP to a brand-new folder changes the executable path and may trigger a new firewall prompt.
- **Method A — Automatic Nearby Discovery (recommended):**
  1. Open Unify on Windows PC, Android phone, and Android tablet.
  2. Open **Devices** on either Windows or Android. You should see **Nearby devices** (always visible; shows *"Looking for nearby devices…"* while scanning).
  3. If a device does not appear within 5–10 seconds, tap **Refresh / Retry discovery**.
  4. Tap **Pair** next to the target device. You will immediately see *"Contacting \<ip\>:\<port\>…"* (or a specific error banner if unreachable).
  5. On the receiving device, open **Requests** (Windows top-right **Bell**) or **Activity** (Android).
  6. Compare the **6-digit verification code** on both devices and tap **Accept / Confirm** on both.
  7. Both devices move into **Connected** and automatically reconnect after restarts.
- **Method B — QR Code Pairing:**
  1. On Windows: **Devices** → **Add device** (displays high-contrast QR with `margin: 3` and exact `IP:port` underneath).
  2. On Android: **Devices** → **+ Add device** → **Scan QR** tab.
  3. Android automatically requests **Camera permission** when opening Scan QR. If denied, tap **Try again** or **Open Settings** (or tap **Choose QR image** as a camera-free fallback). Returning from OS Settings automatically resumes the camera.
  4. Point the camera at the QR inside the square viewfinder. You will see live status feedback (*"Looking for QR code…"* → *"QR code detected — verifying & connecting…"*).
  5. If decoding succeeds but networking fails, the decoded QR is preserved — tap **Retry connection** without rescanning!
  6. Compare and confirm the 6-digit code on both devices (Windows **Bell** / Android **Activity**).
- **Method C — Manual Connection by Address (fallback):**
  1. On Android: **Devices** → **+ Add device** → **Details** tab → tap **Copy address** (shows real LAN `IP:port`, e.g. `192.168.0.105:45123`).
  2. On Windows: **Devices** → **Add device** → enter `IP:port` → **Connect**. (Reverse direction: Android **Add device** → **Address** tab, using the endpoint shown below the Windows QR code or under **Connection troubleshooting**.)
  3. Confirm the 6-digit code on both devices.
- **Basic Post-Pairing Check (mandatory before testing advanced features):**
  - Send a test note from PC → phone and phone → PC (**Devices** → select device → note).
  - Send a small file both ways and verify SHA-256 completion.
  - Close and reopen both apps and confirm automatic reconnection without re-pairing.
  - Pair phone ↔ tablet directly with Windows Unify closed.
- **If pairing fails — export diagnostics in 1 tap:**
  - **Windows:** **Devices** → **Connection troubleshooting** → **Test TCP** (enter peer `IP:port`) and **Copy report**.
  - **Android:** **Devices** → **Connection details & troubleshooting** (or **Settings** → **Connectivity**) → **Copy report**.
  - Reports exclude private keys, tokens, and personal data.
- **Verification status:** Core discovery/adapter/mDNS tests (`unify-discovery` **5/5** live on this PC: excluded `vgate0` VPN, selected `Wi-Fi 192.168.0.103`, bound `0.0.0.0:5353` via `SO_REUSEADDR`), `unify-desktop` **8/8**, `p2p_ecosystem` **2/2**, and Android `:app:compileDebugKotlin` **passed**. Physical 3-device LAN acceptance remains pending your test.

## 2. Extended Windows Display (Windows → Tablet / Phone)
- **Component required:** `VirtualDrivers/Virtual-Display-Driver 26.12.3` (MIT, SignPath-signed UMDF2 IddCx, SHA-256 `9238068c6288e05445381e7bfb111d71e1a554d44f5f9293d5156d181c83c066`). **Installed and verified on this Windows 11 PC** with Secure Boot ON and HVCI ON.
- **Encoder required:** `ffmpeg.exe` in PATH or alongside `unify-desktop.exe` (verified on this PC using **NVIDIA RTX 4060 `h264_nvenc`**; auto-falls back to `h264_qsv` → `h264_mf` → `libx264`).
- **Status (`eb4937b`):** Fixed `ERROR_CODE_UNSUPPORTED` (`offer_extended_display` registers Windows as `source` and Android as `viewer` for `windows_display`). Removed the mid-session `RELOAD_DRIVER` trigger that caused earlier Code 43 / UMDF Event `10112`, added `pnputil /restart-device` UAC recovery in **System Components**, added Windows **Allow & extend** approval, and auto-opened Android `UnifyDisplayViewerActivity` on phone-initiated requests. **Live check on this PC:** `ROOT\DISPLAY\0001` is **`Status: OK`** and `\\.\pipe\MTTVirtualDisplayPipe` is **`True`**. Driver install, UTF-16LE pipe check, `SetDisplayConfig(EXTEND)` virtual monitor (`\\.\DISPLAY27`, 1920×1080), live `h264_nvenc` capture + decode (`91,252` bytes, exit `0`), and safe restore are all **verified**. Physical phone/tablet live rendering & touch/pen acceptance pending.
- **Steps:**
  1. Verify driver readiness in Windows `Settings` → **System Components** → **Virtual Display Driver** (`Ready`, version `26.12.3.103`).
  2. Open Windows `Displays`, select your paired online tablet, choose resolution (`720p`/`1080p`/`1440p`), FPS (`30`/`60`), orientation (`Landscape`/`Portrait`), and bitrate, then click **Extend Display**.
  3. On your tablet, tap **Open display** in the incoming dialog/notification (or in the Home active session card) to launch fullscreen hardware `MediaCodec` viewer `UnifyDisplayViewerActivity`.
  4. Drag a Windows app onto the second monitor (`\\.\DISPLAY27`) and verify it renders live on the tablet.
  5. Test touch and stylus interaction on the tablet (requires **Remote control & stylus** permission granted on Windows `Devices → Select device → Permissions` AND **Allow Control** lease enabled in Windows `Control`).
  6. Click **Stop & Restore** on Windows (or **Stop** on Android) to safely return Windows to its internal display.

## 3. Screen Mirroring (Android → Windows)
- **Status (`eb4937b`):** Low-latency `MediaCodec` hints + bounded `ArrayBlockingQueue(4)` TLS sender, `desynchronized: true`, `4–10 ms` pump, backlog reset `12`, **Low Latency / Balanced / High Quality** presets, live Queue metric, and **View only** (default) / **Interactive control** toggle. Fixed the `objectFit: "contain"` letterbox coordinate shift bug (now computes exact rendered video rect and ignores black letterbox bars) and wired full `tap`, `swipe`, `scroll`, `Back`/`Home`/`Recents`, and `text` through opt-in `UnifyAccessibilityService`.
- **Android setup for Interactive control:** Enable **Unify Interactive Control** in Android **Settings → Accessibility** when prompted. Protected screens (banking/passwords/lockscreen) remain OS-restricted by design.
- **Screen / Button:** Windows `Devices` → **Mirror screen** (or `Displays` → **Mirror screen**). On Android, tap **Accept & share** directly on the notification or in-app dialog → approve Android `MediaProjection` prompt (no manual navigation to Tools required).
- **Stop:** Press **Stop** on Windows or Android notification.

## 4. Permissions Setup & Per-Device Grants (`f216fde`)
- **First-run / OS Permissions:** On Android **Home**, tap **Set up** on the *Finish permission setup* banner (or **Settings** → **Permissions & privacy**) to grant Notifications, Camera, Microphone, Photos & videos, and Contacts in one place.
- **Per-device Unify Grants (all 12 exact `NATIVE_FEATURES`):** On BOTH Windows and Android open **Devices** → select a trusted device → **Permissions** (`files`, `clipboard`, `input`, `gallery`, `notifications`, `media`, `health`, `health_share`, `contacts`, `communications`, `handoff`, `ring`).
  - To control Windows from Android (touchpad, keyboard, stylus): enable **Remote control & stylus** (`input`) for your phone/tablet on Windows.
  - To send files/photos without silent failures: enable **Receive files** (`files`) on the receiving device. Both platforms now report exact per-file errors rather than `"Sent 0 files"`.
- **Actionable Notifications & Deep Links:** Tapping Android notifications for **Webcam**, **Microphone**, **Screen sharing**, or **Extended display** now opens the exact in-app approval dialog or fullscreen viewer (with **Accept/Open** and **Decline** notification actions).
- **Redacted Diagnostics:** Available in **Android Settings → Advanced diagnostics → Copy redacted report** and **Windows Devices → Connection troubleshooting → Copy report**.

## 4. Remote Controller & Windows Ink Stylus Bridge
- **Status:** Implemented over authenticated `PeerRuntime` (`NativeAction::Input` + `"input"` permission) with Win32 `SendInput` and `CreateSyntheticPointerDevice(PT_PEN)`. Input lease unit tests passed; physical pen drawing test pending.
- **Steps:**
  1. On Windows `Control`, choose a duration (e.g., `5 min`) and click **Allow Control**.
  2. On Android `Tools` → **Stylus Bridge (Windows Ink)**, toggle **Stream to \<PC\>** and draw (pressure, tilt, hover, eraser).
  3. Verify ink strokes with pressure variance in Paint, OneNote, or Krita.
  4. Click **Stop & Release All** on Windows to revoke the lease and release any held buttons/keys immediately.

## 5. Wireless Microphone & Audio Streaming
- **Status:** In-app consent-scoped 48 kHz PCM transport implemented. **WHQL-signed `VB-CABLE Pack 46` (v3.5.2.0, `Microsoft Windows Hardware Compatibility Publisher`, SHA-256 `bc44e8974191a5a2427d6c979e2dab08dbb09925f3f435dfa2f0ba3e45b6eb90`)** was downloaded & verified in `AI/driver-staging/vbcable/` (not bundled due to donationware license terms and not installed yet per owner choice). Non-WHQL `Virtual Audio Driver 25.7.14` is also staged but not installed.
- **Mic steps:** Windows `Devices` → **Microphone** (or `Media` → **Request microphone**), approve Android `RECORD_AUDIO`.
- **PC Audio steps:** Android `Tools` → **Listen to PC audio**, approve in Windows top-right **Bell** (`Requests`) or `Media`.

## 6. Continuity Camera & Virtual Gamepad
- **Continuity Camera:** `android_camera` session type registered in `PeerRuntime`. Media Foundation system virtual webcam COM registration remains pending.
- **Virtual Gamepad:** `System Components` detects installed buses (`ViGEmBus` / `XBOX Synthetic Gamepad Bus`). `ViGEmBus 1.22.0` was downloaded and DigiCert-signature-verified in `AI/driver-staging/`, not installed system-wide pending approval.

## 7. Universal Clipboard (Auto-sync)
- **Status:** App-level Win32 `GetClipboardSequenceNumber()` auto-sync implemented (`App.tsx`), persists across views and minimization, suppresses 6–8 digit OTP codes. Android background clipboard remains OS-restricted.

## 8. Full Gallery (`MediaStore`), Files, Folder Sync & Remaining Modules
- **Gallery (`Gallery` — `eb4937b`):** Full library, album chips, search, date grouping, multi-select original download, persisted `gallery_scopes`, and `WorkManager` incremental backup. Fixed the 500-photo `break@outer` bug that dropped all videos — now queries Images and Videos independently (`1000` each, `GALLERY_MAX_ITEMS = 2000`) with `MediaMetadataRetriever` video thumbnail fallback and local grid cap `250`.
- **Files & Folder Sync (`Files` — `eb4937b`):** Upgraded to 512 KiB pipelined TLS 1.3 streaming (window=8) with persistent staging handle & single `sync_data()` (**`110.44 MiB/s`** loopback release benchmark), SHA-256 verification, keep-both conflict copy, local/remote one-way folder sync, and automatic Android export to public **`Downloads/Unify/`** (`MediaStore.Downloads`).
- **Calls / Contacts (`Calls`):** `READ_CONTACTS` + explicit phone-confirmed dial/SMS offers.
- **Notifications (`Notifications` — `eb4937b`):** Opt-in `NotificationListenerService` + allowlist + `VISIBILITY_PRIVATE` preview fix + pure-Win32 COM Start Menu shortcut (`org.unify.desktop`, verified present) enabling native Windows 11 toast banners & Notification Center entries even from the portable ZIP.
- **Media Controls (`Media`):** Detailed error propagation (`executeRemoteDetailed` → `nativeCompleteActionWithReason`).
- **Inbox & Handoff (`Inbox`):** Bidirectional SQLite notes and expiring URL offers.
- **Find Device (`Devices`):** Targeted ring/vibration + Stop.
- **Proximity Lock & Automation (`Automation`):** Real `PeerEvent`-driven rules (enable/disable, run count, history) and **lock-only** Win32 `LockWorkStation()` proximity monitor (never auto-unlocks).
- **System Components (`Settings → System Components`):** Live version, signing, compatibility, Install/Uninstall/Refresh for Virtual Display Driver, plus detection/diagnostics for Virtual Microphone, Virtual Camera, and Virtual Gamepad.
