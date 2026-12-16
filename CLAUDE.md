# Agent Instructions

- Read `PLAN.md` fully before doing anything.
- Work on ONE milestone at a time. Never start the next milestone without user confirmation.
- After finishing a milestone: tick completed checkboxes in `PLAN.md`, update its status, add a dated `Changelog` line, and update `Decisions (locked)` if anything changed.
- Ask before changing the stack or scope.

## Engineering Rules
- No `unwrap()` or `expect()` outside tests.
- Pass `cargo clippy -- -D warnings` and `tsc --noEmit` with zero warnings after every milestone.
- No `unsafe` without a `// SAFETY:` justification comment.
- No blocking work on the UI thread or Tauri main thread.
- Minimal Tauri capabilities and strict CSP.
- No network access, no telemetry, and never log terminal content.
