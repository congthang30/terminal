# Coding Rules

## Comments
- Never write comments that restate what code does; rename or extract instead.
- No commented-out code and no TODO/FIXME/HACK in committed code; track open items in `PLAN.md` "Open questions".
- Allow only `// SAFETY:` above every `unsafe` block and one-line `// WHY:` for non-obvious quirks, protocol details, or workarounds; never delete a `// WHY:` comment while the reason holds.
- No doc comments (`///`) unless a public API's contract is unclear from its name and types.

## Style
- Rust: `rustfmt` defaults; `cargo clippy --workspace --all-targets -- -D warnings`; deny `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented`, `dbg_macro`, `undocumented_unsafe_blocks`, `let_underscore_must_use`, `allow_attributes_without_reason` outside tests.
- No lint suppression (`#[allow]`) without an explicit `reason = "..."`.
- No dead code, unused dependencies, or unused imports (`dead_code`, `unused_imports`, `unused_must_use` denied workspace-wide).
- Prefer early return over nesting; keep bindings immutable by default.
- No magic numbers or raw colors outside `crates/ct-app/src/theme.rs`; centralize every visual token (colors, radii, sizes, fonts, glows) in `theme.rs`.

## GPUI & architecture conventions
- Keep `crates/ct-core` strictly UI-agnostic (no GPUI imports); put all domain logic, layout math, persistence, PTY management, and CLI/proc parsers in `ct-core` with unit tests.
- Keep `crates/ct-terminal-view` focused on terminal emulation (`alacritty_terminal`), batched per-line `TextRun` canvas painting, selection, scrollback, links, and `EntityInputHandler` IME handling.
- Keep `crates/ct-app` thin: GPUI entities, views, layout wiring, and event dispatch only.
- Never block the GPUI UI thread: run all filesystem walks, `git`/`docker` CLI calls, `/proc` scans, and PTY I/O on `cx.background_executor()` or dedicated worker threads.
- Keep persistent terminal views (`HomeView`, `TerminalView`) alive as GPUI entities when hidden so PTY sessions survive tab switches.
- Pin exact crate versions (`=x.y.z`) for pre-1.0 UI/emulator crates (`gpui`, `gpui_platform`, `alacritty_terminal`); never copy GPL-3.0 code.
- Isolate all `unsafe` syscalls inside `crates/ct-core/src/pty/platform.rs` with inline `// SAFETY:` justifications.

## Structure & naming
- Keep functions `<= 40` lines, files `<= 300` lines, and nesting `<= 3`; split when exceeded.
- Use full-word names (allowed abbreviations: `cols`, `rows`, `pty`, `pid`, `cwd`); prefix booleans with `is`/`has`/`can`.
- Never name files `utils`, `helpers`, `misc`, or `common`; name by responsibility.
- Model the domain in types: enums over bool flags or strings, newtypes for IDs (`PaneId`).

## Error handling
- Use `thiserror` (`AppError`) inside `ct-core`; `anyhow` only at app/GPUI boundaries (`AssetSource`, logging init).
- Propagate with `?` plus context; never `let _ =` on a `Result` without handling or logging.
- No silent fallbacks; every fallback must be explicit, logged (never terminal content), and documented in `PLAN.md`.
- Validate at boundaries (config/session files, paths, container IDs, external URLs); trust internal types.
- Never log terminal input or output bytes anywhere (`tracing` logs metadata/errors only).

## Bug-fix protocol (follow in order)
1. Reproduce first with exact steps or a command; if unreproducible, stop and report without guess-patching.
2. For unit-testable bugs (layout, config, parsing, input encoding), write a failing test first; for PTY/UI bugs, write a scripted repro or exact manual steps.
3. Find the root cause and state it in 1–3 sentences with evidence (log line, value, code path); reject symptom patches.
4. Fix at the root with the smallest diff; no unrelated refactors, renames, or format-only edits in the same commit.
5. Forbidden: sleeps/timeouts to "fix" races, error-hiding retry loops, catch-and-ignore, lint suppression, deleting or loosening tests, random trial-and-error values.
6. Verify: the new test passes, full checks pass, the original repro no longer reproduces, and one neighboring behavior still works.
7. Keep a regression test (or repro script) that fails without the fix.
8. Stop after two failed hypotheses; report what you tried and learned, then ask — never stack patches.
9. Report in 4 lines: `Root cause` / `Fix` / `Verification` / `Remaining risk`.

## Change discipline
- Touch only files required by the task; never delete code you do not understand — ask first.
- Ask before adding a dependency with name, reason, license, size, and alternatives; pin exact versions.
- Update `PLAN.md` in the same commit whenever workspace layout, config schema, or locked decisions change.

## Definition of done
- `scripts/check.sh` passes with zero warnings (`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, file length `<= 300`).
- Run the milestone's verification steps and report exactly which were run.
- Update `PLAN.md` checkboxes, milestone status, and `Changelog`.

## Git
- Use Conventional Commits (`feat`/`fix`/`refactor`/`test`/`docs`/`chore`) with an imperative subject `<= 72` chars.
- Keep one logical change per commit; explain the root cause in the body of `fix` commits.
- Commit immediately after every completed change or fix once `scripts/check.sh` passes; never leave completed work uncommitted.
