# Unify — Physical Device Testing Guide (Windows PC, Android Phone, Android Tablet)

Use matching artifacts from the same `AI/BUILD_INFO.json` revision:
- **Windows:** Extract [unify-windows-x64-portable.zip](../../AI/unify-windows-x64-portable.zip) outside the repo and run `unify-desktop.exe` (no dev server required).
- **Android (phone & tablet):** Install [Unify-Android.apk](../../AI/Unify-Android.apk) on both devices.

> All status indicators below are truthful to the current implementation. Features marked **Incomplete / Driver pending** must not be expected to complete end-to-end yet.

---

## 1. Pairing, Discovery & Reconnection
- **Devices:** Windows PC + Android phone + Android tablet (same Wi-Fi).
- **Status:** Implemented (automated core tests passed; physical 3-device LAN acceptance pending).
- **Steps:**
  1. Open Unify on Windows (`Overview` → **Add device**) to show the QR code.
  2. On Android `Home`, scan or pick the QR image (or tap **Pair** on a nearby card).
  3. Confirm the matching 6-digit code on **both** devices (Windows: top-right **Bell** button opens the global `Requests` drawer).
  4. Restart both apps and confirm trusted devices reconnect automatically with **no duplicate** cards in Nearby.
  5. Close Windows Unify and verify Phone ↔ Tablet still show connected and can send a note.

## 2. Screen Mirroring (Android → Windows)
- **Devices:** Windows PC + Android phone/tablet.
- **Status:** Implemented with `binaryIpc.ts` `DataView` fix (WebView2 live rendering pending physical test).
- **Initiates:** Windows (`Devices` → select phone/tablet → **Mirror screen**, or `Displays` → **Mirror screen**).
- **Approves:** Android (incoming request card + OS `MediaProjection` capture prompt).
- **Expected:** Live moving screen renders on Windows with frame count, dropped-frame count, bitrate, and latency. Fullscreen works.
- **Stop:** Press **Stop** on Windows or Android local Stop / OS screen-sharing notification.
- **If it fails:** Note the exact error banner text (verify no `DataView` error occurs).

## 3. Extended Windows Display (Windows → Tablet)
- **Devices:** Windows PC + Android tablet.
- **Component required:** Optional signed `VirtualDrivers/Virtual-Display-Driver` (per `ADR-0005`, named pipe `\\.\pipe\MTTVirtualDisplayPipe`).
- **Status:** Real Win32 display enumeration & VDD pipe detection implemented (`Displays` & `Settings → System Components`). Driver installation and WGC/virtual-monitor capture pipeline pending.
- **Check:** Open **Displays** to inspect your actual connected Windows monitors (real names, resolutions, refresh rates, primary/virtual flags). Open **Settings → System Components** to see truthful driver status.

## 4. Universal Clipboard (Auto-sync)
- **Devices:** Windows PC + Android phone/tablet.
- **Status:** App-level Win32 `GetClipboardSequenceNumber()` auto-sync implemented (`App.tsx`). Android background clipboard writes remain OS-restricted.
- **Steps:**
  1. On Windows, open `Clipboard`, select a target Android device, enable **Auto-sync PC copies**.
  2. Switch to **Overview** or minimize Unify, then copy ordinary text in Notepad or a browser.
  3. Confirm it auto-syncs without returning to `Clipboard` (history persists across restart).
  4. Copy a 6-digit number (e.g., `123456`) and verify OTP filtering suppresses it.
  5. Enable **Private pause** and confirm transfers are blocked.
  6. Keep Unify closed/backgrounded on Android when sending from Windows and verify the clear OS restriction message reaches Windows instead of an opaque error.

## 5. Full Gallery & Album Sharing (`MediaStore`)
- **Devices:** Android phone/tablet → Windows PC.
- **Status:** Implemented (3 scopes: entire accessible library, selected albums, selected individual items) with persisted `gallery_scopes`. Scheduled automatic backup pending.
- **Steps:**
  1. On Android `Tools` → `Gallery` → select PC → tap **Share entire accessible library** (or **Pick albums** to choose real bucket chips like `Camera`, `Screenshots`, `Downloads`).
  2. Grant Android photo/video permission.
  3. On Windows `Gallery`, select the phone/tablet and tap **Browse**.
  4. Test album sidebar, date grouping, search, Photos/Videos filter, fullscreen preview modal, and multi-select **Download original**.
  5. Take a new synthetic photo on Android, restart Unify, and verify `restoreSelections` picks up the new photo automatically.
  6. Tap **Stop sharing my gallery** on Android and verify Windows can no longer browse.

## 6. Remote Media Controls
- **Devices:** Windows PC ↔ Android phone/tablet.
- **Status:** Implemented with end-to-end detailed error propagation (`executeRemoteDetailed` → `nativeCompleteActionWithReason` → `peer_runtime.rs`).
- **Steps:**
  1. Open Windows `Media`, select your Android phone/tablet.
  2. Test **Play/Pause**, **Previous**, **Next**, **Volume Up/Down**, **Mute**.
  3. Test with Notification Access disabled on Android — verify Windows shows the specific `"Notification Access is required..."` message instead of `"receiving app could not execute the request"`.
  4. Test with no active player — verify Windows shows `"No active media player session found..."`.

## 7. Wireless Microphone (Android → Windows) & Audio Streaming (Windows → Android)
- **Devices:** Windows PC + Android phone.
- **Status:** Consent-scoped PCM transport implemented (`binaryIpc.ts` fix applied). Physical audible output and virtual recording endpoint pending.
- **Mic steps:** Windows `Devices` → select phone → **Microphone** (or `Media` → **Request microphone**). Approve Android `RECORD_AUDIO` prompt. Confirm audible playback inside Unify on Windows, test gain/mute/buffer, press **Stop**.
- **PC Audio steps:** Android `Tools` → select PC → **Listen to PC audio**. Windows top-right **Bell** (`Requests`) or `Media` → **Allow**. Confirm audible playback on Android and test volume/mute/Stop.

## 8. File Sharing, Folder Sync, Contacts, Notifications, Inbox, Handoff, Find Device
- **Files:** Windows `Files` → choose recipient → **Choose files** (or drag-and-drop). Verify progress bar, SHA-256 completion, Open/Folder actions.
- **Folder Sync:** Windows `Files` → **Folder Sync & Backup** tab. Test nested folder copy, unchanged skip, and keep-both conflict copy.
- **Calls / Contacts:** Windows `Calls` (`Contacts` / `Calls` / `Messages` tabs). Requires `READ_CONTACTS` and per-peer grants on Android; calls/SMS open native apps after phone confirmation.
- **Notifications:** Enable Android Notification Access + app allowlist → verify live alerts in Windows `Notifications`.
- **Inbox & Handoff:** Windows `Inbox` → send note or URL → verify Android receives note / offers `Open Link` or `Decline`.
- **Find Device:** Windows `Devices` → select phone → **Find device** → verify real sound/vibration and Stop.

## 9. Incomplete / Pending Hardware Features
- **Remote Controller / Universal Mouse & Keyboard (`Control`):** UI shell complete; PeerRuntime input lease transport pending.
- **Stylus Bridge:** Drawing pad & calibration UI pending Windows Ink bridge.
- **Continuity Camera (Virtual Webcam):** Media Foundation virtual camera registration pending.
- **Virtual Microphone / Virtual Gamepad:** Optional signed driver integration pending.
- **Automation & Extensions:** Preview/dry-run templates only; sandboxed execution runtime pending.
