# Contributing to FlowKVM

Thanks for helping! FlowKVM controls real keyboards and mice, so correctness and safety matter
more than features. Please read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) before larger changes.

## Getting set up

See [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md). In short:

```powershell
cargo test --workspace
cd apps/desktop; npm install; npx tauri dev
```

Use `$env:FLOWKVM_HOME = "$env:TEMP\flowkvm-dev"` so development runs never touch your real
pairing data.

## Before you open a pull request

```powershell
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd apps/desktop; npm run build
```

CI runs the same checks and must be green.

## Ground rules

* **Never block the input path.** Hook callbacks and the injector must not allocate per event,
  lock contended mutexes, log, touch the disk or wait on the network.
* **Never leave input stuck.** Any new way a session can end must release injected keys and
  buttons. Add a test for it (`crates/state`, `crates/core/src/loopback_tests.rs`).
* **Protocol changes** need golden vectors in `crates/protocol/tests/compat.rs` and, if the
  encoding changes, a protocol version bump and an update to `docs/PROTOCOL.md`.
* **Security-sensitive code** (`crates/security`, handshake in `crates/core/src/session.rs`)
  needs a clear explanation in the PR. Report vulnerabilities privately — see
  [SECURITY.md](SECURITY.md).
* **Measure performance claims.** If a change affects latency, include `flowkvm-bench` numbers
  before and after.
* Keep platform-specific code in `crates/input-windows`.

## Commit messages

Imperative mood, short subject line (≤ 72 characters), body explaining *why*. Reference issues
with `Fixes #123` where relevant.

## Releases (maintainers)

`./scripts/release.ps1 -Version 0.2.0` sets the version in Cargo, Tauri and npm and stamps the
changelog, then prints three commands: commit, `git tag -a v0.2.0`, and `git push --follow-tags`.
That push sends the commit and the tag together; the tag triggers the Release workflow, which
publishes the signed installer and update manifest. Installed copies pick the update up
automatically. (Releases can't be triggered by CI finishing: GitHub refuses release creation to
`workflow_run`-triggered jobs.)

By contributing you agree that your contributions are licensed under the [MIT License](LICENSE).
