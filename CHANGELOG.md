# Changelog

## 2.0.0

- Replaced the HTML/WebView2 frontend (`tao`/`wry`) with a native Rust desktop UI (`eframe`/`egui`, Graphite & Signal Light/Dark theme, Unified Signal Panel, full-page Settings and History views).
- Reorganized the codebase into `drivers/`, `net/`, `platform/`, and `ui/views/` with typed app events and zero circular dependencies.
- Optimized the Huawei HG8045X6-12 1-bpp BMP Validate Code decoder with zero-copy slicing-by-4 `CRC-32`, compile-time glyph lookup, and zero-allocation rejection paths.
- Hardened Huawei HG8045X6-12 session handling: `SessionExpired` detection, `auto_gen` anti-lockout guard, RAII `ConnectGuard`, bounded `saw_wan_drop()`, shared-deadline IP polling, and safe shutdown recovery.
- Added full PE `VersionInfo` metadata, unstripped `opt-level = 3` / `lto = "thin"` release profile, 67 offline unit/integration tests, and GitHub Actions CI.
