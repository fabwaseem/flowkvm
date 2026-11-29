# Changelog

All notable changes are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.0] - 2026-11-29

First public release.

### Added
- Rust input engine: low-level hooks, `SendInput` injection, multi-monitor edge switching,
  ownership-at-press routing, watchdog and release-all on every disconnect path.
- TLS 1.3 transport with SPAKE2 pairing and HMAC authentication; DPAPI-protected secrets.
- Tauri desktop app: dashboard, screen arrangement editor, devices, diagnostics, settings, tray.
- Wi-Fi low-latency mode and power-throttling opt-out.
- Automatic updates: installed copies check GitHub Releases, verify the signature and install
  new versions from Settings → Updates or the tray.
- "Bridge" logo and wordmark: app icon (with a small-size cut for 16–48 px), sidebar lockup,
  favicon; brand guidelines in docs/BRAND.md.
- `flowkvmd` headless daemon, `flowkvm-bench` and `flowkvm-protocol-test` tools.
- Continuous integration and automatic signed releases; MIT license, contributing guide,
  security policy, issue templates.
