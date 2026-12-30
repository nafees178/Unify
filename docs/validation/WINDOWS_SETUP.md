# Windows Setup & Build Guide

## Prerequisites
- Windows 11 x64 (24H2 or newer serviced build).
- Rust stable (`rustup`), MSVC 2022 Build Tools (**Desktop development with C++**), Windows 10/11 SDK.
- Node.js 22 LTS & `pnpm` 10+.
- Optional for drivers: Windows Driver Kit (WDK) matching installed Windows SDK.

## Build & Verify
```powershell
# 1. Run full Rust test suite (all 18 crates + E2E flow)
cargo test --workspace

# 2. Build Windows UI
cd apps\windows
pnpm install
pnpm build

# 3. Start persistent TLS 1.3 LAN host
cargo run -p unify-win-agent -- --host 0.0.0.0:42420 AI\received AI\invite.json
```

## Firewall
Allow inbound TCP `42420` on the **Private** Windows Firewall profile only. Never expose on Public profiles or disable the firewall.
