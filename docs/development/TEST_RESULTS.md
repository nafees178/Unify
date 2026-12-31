# Test and Build Evidence

## Current software evidence

- `binaryIpc.ts` unit tests (Node 22 `--experimental-strip-types`): `6/6` passed covering `ArrayBuffer`, `Uint8Array` with non-zero `byteOffset`, `number[]`, empty buffer, truncated header rejection, and invalid object rejection.
- Windows frontend (`apps/windows`): `pnpm build` (`tsc --noEmit && vite build`) passed with zero errors (`dist/assets/index-TvOLQP9_.js` 377.58 kB, `index-B5XJjEJl.css` 17.51 kB). Added `lucide-react` 1.98.0.
- Windows Tauri release build (`apps/windows/src-tauri`): `cargo build --release` passed (`16,564,224` bytes) and `tools/test/smoke-windows-desktop.ps1` **PASSED** with no dev server running, custom-protocol enabled, and persistent DB/identity verified.
- Android debug APK (`apps/android`): `.\gradlew.bat assembleDebug --no-daemon` passed (`49s`) with new `UnifyTheme.kt` and detailed `UnifyMediaControl.executeRemoteDetailed` diagnostics.
- `tools/test/smoke-android-app.ps1`: repaired `Start-Process` exit-code bug by migrating to `System.Diagnostics.Process` with async stdout/stderr reading. On `emulator-5554`, `adb install -r` succeeded cleanly (`Performing Streamed Install / Success`). `am start -W` timed out at 45s due to emulator load; zero Unify entries appeared in the crash buffer.
- `cargo test -p unify-core --test p2p_ecosystem --locked`: two tests passed after PCM integration. Exercises symmetric phone/tablet pairing without PC, cert target checks, reconnect after restart, permission denials, notes, file verification and collision, provider staging and revocation, gallery requests, contact query and one-shot communication offer, screen packet stream/Stop, stereo PCM and mono microphone transport with format checks and byte equality. Synthetic peers only.
- `cargo check -p unify-core -p unify-ffi --locked`: passed. `cargo check --locked --manifest-path apps/windows/src-tauri/Cargo.toml`: passed with WASAPI integration after adjusting crate attribute order and locking Windows 0.62.2. `pnpm build`: passed. Android `assembleDebug`: passed Kotlin/manifest compilation for audio integration. Final distribution rebuild recompiles both Rust Android ABIs.
- `tools/test/smoke-realtime-media.ps1`: actual 20 H.264 access units encoded from a generated 320x240 test pattern, sent through authenticated TLS and decoded by FFmpeg; 49,610 bytes in 2,478 ms including 2 seconds of pacing. Hash `2127E964F905411D4E6328D8C910FB1FF63198EF02B8F4F61C17460EFF62038F`. Screen capture/Windows viewer and audible audio hardware not proven by this test.

## App and emulator evidence

- Distribution `3aa69b2` Windows launch from extracted ZIP and Android emulator APK installation/launch passed. Android SAF receive on emulator copied 2,097,183-byte original, skipped unchanged, produced conflict copy and skipped unchanged again. SHA-256 original `e4fc9d36ce58bb10a92f03a1fa03dc2c7cf9d97c2ba29c7e31022803e73345c9`, changed `6ee24e317f535d11e376ed671d75cfe12e816606af70754e80cb553bac004da8`; stop receiving denied subsequent probe. Actual native document provider used. Test was against isolated host runtime rather than Windows GUI.
- Distribution `64fe952` matching APK and ZIP installed/launched through smoke tests; Android independently cold launched into Available. Actual contacts/dialer/composer interaction incomplete due intermittent emulator ADB offline/hang. A synthetic test contact may still exist in the emulator.
- Screen mirroring checkpoint `37856e2` Windows build and extracted launch passed, arm64/x86_64 FFI and Android APK build/install passed; Android force-stop ADB call hung and was terminated. Actual projection and desktop canvas not verified on device.
- Earlier evidence (see historical sections of `SESSION_HANDOFF.md`): emulator QR image pairing, SAS, permission and pause, foreground clipboard, notification forwarding, URL accept/decline, remote volume, note and original transfer with hash checks, health reports; actual audible ring and live camera scan not confirmed.
- Latest artifact hashes and launch verification results are recorded by `AI/BUILD_INFO.json` and `AI/SHA256SUMS.txt`. Smoke success verifies launch, not full native feature acceptance.

## Physical verification

Pending. Use `docs/validation/PHYSICAL_DEVICE_TESTING.md`. Full current 24-module scope remains open, including hardware/driver acceptance and production signing. Earlier whole-workspace and native C++ skeleton build results remain historical evidence in Git and the handoff; the full workspace is not claimed freshly tested this session.
