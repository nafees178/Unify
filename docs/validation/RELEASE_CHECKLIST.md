# Release Checklist

- [ ] `cargo test --workspace` green across all crates + `e2e_flow`.
- [ ] `pnpm build` green in `apps/windows/`.
- [ ] `tools/build/build-android-ffi.ps1` + `gradlew assembleDebug` / `assembleRelease` green.
- [ ] `docs/compatibility/support-matrix.md` accurately lists every module's real state (no inflated claims).
- [ ] SBOM / third-party license notices generated and verified compatible with `AGPL-3.0-or-later`.
- [ ] SHA-256 checksums published alongside signed release artifacts.
- [ ] No private keys, pairing secrets, or `AI/` files included in git or release archives.
- [ ] Clean-machine install, upgrade, and uninstall verified on Windows and Android.
