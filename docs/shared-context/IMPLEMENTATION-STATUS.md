# CT-Terminal Shared Context — Implementation Status

**Last Updated:** 2026-12-31  
**Current Milestone:** R7.1 — Shared Context Core (`crates/ct-core/src/context/`)  
**Current Task:** `R7.1-001`  
**Completed Milestones:** `R7.0` (`CONDITIONAL GO` — deterministic/cross-process/security PASS; native interactive CLI pilot `NOT VERIFIED`; Agy Level 3 `NO-GO`)  
**Last Successful Check:** `scripts/check.sh` (65/65 workspace tests) + `spikes/context` (29/29 spike tests, release build `1.6 MiB`, 39/39 files <= 300 lines)  
**Last Commit Hash:** `58f6178`

## Completed Task IDs

- `R7.0-001` through `R7.0-020` (re-verified locally on 2026-12-31)
- `R7.0-021`: `NOT VERIFIED` (native interactive CLI pilot requires external provider account/quota authorization)
- `R7.0-022`: `NOT APPLICABLE` (`NO-GO` — Agy Stop hook lacks verified final response text)

## Remaining Milestones

- `R7.1` (21 tasks): Shared Context Core + SQLite (`crates/ct-core/src/context/`)
- `R7.2` (15 tasks): Shared Context UI (`9 · Agents`, pane header badge, Manual Share)
- `R7.3` (18 tasks): Production MCP stdio Adapter (`crates/ct-context-mcp/`), Pairing & Packaging
- `R8.1` (11 tasks): Git Evidence & Advisory File Claims
- `R8.2` (13 tasks): Task Management & Agent Handoff
- `R9.x` (14 tasks): Provider-Specific Auto Publish (`R9.1` Codex, `R9.2` Claude, `R9.3` Agy UNSUPPORTED, `R9.4` Gemini)
- `R10` (8 tasks): Vietnamese FTS5 Search & Source-Attributed Template Summaries

## Active Blockers & Pending Permissions

- **Native Interactive AI CLI Pilot (`R7.0-021`, `R7.3-018`, `R9.1-003`, `R9.2-003`, `R9.4-003`):** Live calls to external provider accounts (`codex`, `agy`, `claude`, `gemini`) are not executed without explicit per-account quota/config authorization. All deterministic, SQLite, OS-level IPC/PTY, fake-CLI, and multi-process MCP tests proceed independently; unverified native capabilities stay disabled/restricted by default.
- **macOS / Windows Runtime Verification:** Executing on Fedora Linux 44 (`x86_64`). Cross-platform packaging scripts and `#[cfg]` platform guards will be implemented and source-reviewed, with runtime marked `NOT VERIFIED` on non-Linux OSes.

## Architecture Decisions (Active)

- Keep zero Tokio / zero `rmcp` overhead by implementing pure-Rust bounded stdio JSON-RPC 2.0 in `crates/ct-context-mcp` (proven in spike at 1.6 MiB release).
- Use pre-approved pinned crates: `rusqlite` (`bundled`, `backup`), `sha2`, `getrandom`, `unicode-normalization` (R10), and `tempfile` (dev-dependency).
- Keep all `unsafe` syscalls isolated in `crates/ct-core/src/pty/platform.rs` (including Unix `SO_PEERCRED` / `O_NOFOLLOW` / `pipe` helpers if needed).
- Strictly enforce `<= 300` lines per `.rs` file and `<= 40` lines per function across all new production code.

## Known Risks

- Same-UID OS boundary: application-level isolation + `0700`/`0600` file permissions protect against accidental bugs and compliant clients, not hostile processes running under the same OS UID.
- Bundled SQLite version in `rusqlite 0.44.0` must be verified at runtime to confirm `>= 3.51.3` (WAL-reset fix) and FTS5 availability.

## Next Exact Implementation Step

Execute `R7.1-001`: Pin `rusqlite = "=0.44.0"` (`features = ["bundled", "backup"]`), `sha2 = "=0.11.3"`, `getrandom = "=0.4.4"`, and dev-dep `tempfile = "=3.27.0"` in workspace `Cargo.toml` and `crates/ct-core/Cargo.toml`, verify bundled SQLite version & FTS5 compile options via unit test, and begin implementing `crates/ct-core/src/context/` modules.
