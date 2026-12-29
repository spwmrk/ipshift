# Contributing

Pull requests, bug fixes, and new router drivers are welcome. If you want to support another router model, read [`docs/router-guide.md`](../docs/router-guide.md) first.

## Requirements

- Windows 10/11
- Rust stable (MSVC toolchain, edition 2024)

## Before opening a PR

```powershell
cargo fmt --check
cargo check --no-default-features
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets
cargo build --release
```

## Conventions

- Keep router driver changes covered by offline mock tests in `tests/` (never hit real networks in tests).
- Preserve anti-lockout and reconnect-recovery invariants (no login retries, never use the last attempt before lockout, always pair disconnect with a connect guard).
- Keep the desktop UI native Rust (`eframe`/`egui`).
- Never commit real credentials, cookies, tokens, MAC addresses, serial numbers, or real Public IPs. Use RFC 5737 documentation IPs (`203.0.113.x`, `198.51.100.x`, `192.0.2.x`) in fixtures and tests.
