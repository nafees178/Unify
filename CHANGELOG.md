# Changelog

All notable changes to Unify will be documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and Semantic Versioning.

## [Unreleased]

### Added
- Initial repository structure following the Unify Master Implementation Plan (§7).
- Project governance files (`LICENSE`, `NOTICE`, `SECURITY.md`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`).
- Set project license to GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`).
- R0–R6 Rust core workspace (18 crates), Protobuf v1 schema, SQLite v1 migrations, mutual TLS 1.3 pin store (resumption disabled per ADR-0002), pairing handshake, staged chunk transfer with SHA-256 verification, live `unify-cli` demo host/send, and allowlisted `unify-win-agent` JSON IPC server.
- Windows React/TypeScript/Vite + Tauri 2 shell (`apps/windows/`) with capability matrix, clipboard guard, and locally persisted inbox.
- Android Kotlin + Jetpack Compose app (`apps/android/`) with `unify-ffi` native libraries (`arm64-v8a` & `x86_64`) and verified Debug APK build.
- Reproducible Android FFI build script (`tools/build/build-android-ffi.ps1`), E2E integration test (`crates/unify-core/tests/e2e_flow.rs`), protocol test-vector notes, and support matrix.
- Comprehensive `.gitignore` (including ignored `AI/` folder for local helper/debug tooling).
- Master implementation plan stored under `docs/architecture/`.
- ADR template and GitHub issue/PR templates.
