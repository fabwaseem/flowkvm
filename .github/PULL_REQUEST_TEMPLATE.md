## What and why

<!-- What does this change and why is it needed? Link issues with "Fixes #123". -->

## How it was tested

- [ ] `cargo fmt --all` and `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `npm run build` in `apps/desktop` (if the UI changed)
- [ ] Tried on real hardware (describe below) — required for input/injection changes

## Input safety

- [ ] No blocking, allocation, logging or I/O added to the hook or injector path
- [ ] Every new session-ending path releases held keys and buttons
