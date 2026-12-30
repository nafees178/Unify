# Technical Debt

1. Minor Cargo manifest warnings (`unused_workspace_dependencies`: `unify-input-session`, `unify-media-session`; `unused_dependencies` in a few crates awaiting live integration).
2. AGP 8.7.3 emits a soft warning for `compileSdk = 36` (tested up to 35; builds cleanly).
3. `unify-win-agent` currently uses `UnifyCore::init_in_memory` on startup instead of opening a persistent SQLite file under `%LOCALAPPDATA%\Unify\unify.db`.
4. `unify-win-agent --host` reuses a single invite JSON for demo convenience; production pairing must enforce single-use invite consumption and store pinned certs in SQLite.
5. `apps/windows/src-tauri` needs a real Tauri 2 Rust binary crate wired to the React UI via allowlisted commands (currently Vite web UI + `tauri.conf.json`).
6. Android `MainActivity.kt` keeps notes in Compose state; needs persistent SQLite/Room backing via `unify-ffi`.
7. Android `UnifyNotificationListener` collects filtered events via callback; needs live forwarding to paired PC over TLS 1.3.
