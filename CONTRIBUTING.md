# Contributing to Unify

Thank you for contributing to Unify!

## Workflow

1. Track work using issue IDs from the master implementation plan (`Fxx`, `SPxx`, `Mnn-Txx`, `QAxx`, `RELxx`).
2. Branch from `main` using short-lived feature branches.
3. Add or update an ADR in `docs/adr/` before cross-cutting architectural changes.
4. Ensure generated protocol/FFI bindings stay in sync with `protocol/schemas/`.
5. Keep changes focused and include unit, negative/permission, and integration tests appropriate to the module.

## Code Quality

- **Rust**: `cargo fmt`, `cargo clippy`, `cargo test`
- **Windows UI**: `pnpm lint`, `pnpm typecheck`, `pnpm test`
- **Android**: Gradle lint and unit/Compose tests
- **Privacy**: Never log private payloads, URLs, clipboard text, notification contents, or pairing secrets. Never commit keys, certificates, or local databases.
