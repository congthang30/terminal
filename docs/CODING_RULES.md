# Coding Rules

## Comments
- Never write comments that restate what code does; rename or extract instead.
- No commented-out code and no TODO/FIXME/HACK in committed code; track open items in `PLAN.md` "Open questions".
- Allow only `// SAFETY:` above every `unsafe` block and one-line `// WHY:` for non-obvious quirks, protocol details, or workarounds; never delete a `// WHY:` comment while the reason holds.
- No doc comments (`///`, JSDoc) unless a public API's contract is unclear from its name and types.

## Style
- Rust: `rustfmt` defaults; `cargo clippy -- -D warnings`; deny `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented`, `dbg_macro` outside tests.
- TypeScript: `strict`, `noUncheckedIndexedAccess`, no `any`, no `@ts-ignore`, no non-null `!`.
- No lint suppression (`#[allow]`, `eslint-disable`, `biome-ignore`) without a `// WHY:` line.
- No dead code, unused dependencies, or unused exports.
- Prefer early return over nesting; keep bindings immutable by default.
- No magic numbers or strings; use named constants or design tokens.

## Structure & naming
- Keep functions `<= 40` lines, files `<= 300` lines, and nesting `<= 3`; split when exceeded.
- Use full-word names (allowed abbreviations: `cols`, `rows`, `pty`, `pid`, `cwd`, `ipc`); prefix booleans with `is`/`has`/`can`.
- Never name files `utils`, `helpers`, `misc`, or `common`; name by responsibility.
- Model the domain in types: enums over bool flags or strings, newtypes for IDs (`PaneId`).

## Error handling
- Rust: `thiserror` inside modules, `anyhow` only at app boundaries; propagate with `?` plus context; never `let _ =` on a `Result` without `// WHY:`.
- TypeScript: no empty `catch`, no `catch` that only logs; type all IPC errors.
- No silent fallbacks; every fallback must be explicit, logged (never terminal content), and listed in `PLAN.md`.
- Validate at boundaries (IPC inputs, config files); trust internal types.

## Bug-fix protocol (follow in order)
1. Reproduce first with exact steps or a command; if unreproducible, stop and report without guess-patching.
2. For unit-testable bugs (layout, config, parsing), write a failing test first; for PTY/UI bugs, write a scripted repro or exact manual steps.
3. Find the root cause and state it in 1–3 sentences with evidence (log line, value, code path); reject symptom patches.
4. Fix at the root with the smallest diff; no unrelated refactors, renames, or format-only edits in the same commit.
5. Forbidden: sleeps/timeouts to "fix" races, error-hiding retry loops, catch-and-ignore, lint suppression, deleting or loosening tests, random trial-and-error values.
6. Verify: the new test passes, full checks pass, the original repro no longer reproduces, and one neighboring behavior still works.
7. Keep a regression test (or repro script) that fails without the fix.
8. Stop after two failed hypotheses; report what you tried and learned, then ask — never stack patches.
9. Report in 4 lines: `Root cause` / `Fix` / `Verification` / `Remaining risk`.

## Change discipline
- Touch only files required by the task; never delete code you do not understand — ask first.
- Ask before adding a dependency with name, reason, size, and alternatives; pin exact versions.
- Update `PLAN.md` section 4 in the same commit whenever the IPC contract changes.
- Prefer boring, well-tested crates and patterns over clever ones.

## Definition of done
- `scripts/check.sh` passes with zero warnings.
- Run the milestone's verification steps and report exactly which were run.
- Update `PLAN.md` checkboxes, milestone status, and `Changelog`.

## Git
- Use Conventional Commits (`feat`/`fix`/`refactor`/`test`/`docs`/`chore`) with an imperative subject `<= 72` chars.
- Keep one logical change per commit; explain the root cause in the body of `fix` commits.
- Commit immediately after every completed change or fix once `scripts/check.sh` passes; never leave completed work uncommitted.
