# CT-Terminal Shared Context — Test Report (R7.0 → R10.1)

**Date:** 2026-12-31  
**Final Code Commit:** `496c594`  
**Command Gate:** `scripts/check.sh` (`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `file-length <= 300`)

## 1. Automated Verification Results

| Suite | Count | Result | Scope Verified |
| --- | --- | --- | --- |
| `ct-core` unit tests | `58 / 58` | **PASS** | Config, layout, shortcuts, PTY, SQLite v4/FTS5, identities, digests, handoff matrix, Vietnamese NFC/NFD/`Đ/đ`, provider templates |
| `ct-core` integration tests | `24 / 24` | **PASS** | Core R→A→I→V→F, stale review blocking, idempotency, concurrency/CAS/backup/quarantine, evidence/claims, handoff fencing/resume, L3 ingest hooks, pagination, Scenarios D/E/F, Vietnamese FTS5 & summaries, security/privacy, audit regressions, **`SharedContextHost` lazy IPC + cross-workspace isolation + multi-page Markdown export** |
| `ct-core` release search benchmark | `1 / 1` (explicit) | **PASS** | 10k entries Vietnamese FTS5: `10.89 ms` vs `179.33 ms` linear (`16.5x` speedup) |
| `ct-context-mcp` stdio integration tests | `9 / 9` | **PASS** | Multi-process `Codex → Agy → Claude → Agy`, `SIGKILL` recovery & PTY survival, protocol/frame/secret guards, **zero-flag Manual Pairing + live revoke (`stdio_production_path`)**, **shared-server Agy fail-closed vs isolated `--no-server` (`stdio_production_path`)**, **MCP handoff lifecycle + two-agent advisory claims (`stdio_collab_mcp`)**, **real `--ingest-hook` SQLite persistence/replay/negatives (`stdio_hook_ingest`)**, **pre-enable CLI pairing + reject recovery + single-doc oracle closure + `disable_workspace` live revoke + read-only/hook conv guards (`stdio_review_regressions`)** |
| `ct-terminal-view` unit tests | `9 / 9` | **PASS** | Terminal input encoding, IME NBSP, bracketed paste, links, FIFO write queue |
| `ct-app` unit tests | `7 / 7` | **PASS** | Nav status, workspace switch cache, themes, statusbar, title compaction |
| **Total Workspace Tests** | **`111 / 111`** | **PASS** | (Plus `1` explicit 10k release benchmark) |
| `spikes/context` spike suite | **`29 / 29`** | **PASS** | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` |

## 2. Release & Packaging Verification

- `cargo build --release --workspace`: **PASS**
- `scripts/build-linux.sh --target tarball`: **PASS** — `dist/ct-terminal-0.1.0-linux-x86_64.tar.gz` (`22 MiB`, contains `ct-terminal` + `ct-context-mcp`)
- `scripts/build-linux.sh --target rpm`: **PASS** — `dist/ct-terminal-0.1.0-1.fc44.x86_64.rpm` (`16 MiB`, contains `/usr/bin/ct-terminal` + `/usr/bin/ct-context-mcp`)
- macOS / Windows runtime packages: **`NOT VERIFIED`** on Linux host.

## 3. Not Verified Boundaries

- Live interactive native AI CLI turns (`codex`, `claude`, `agy --no-server`, `gemini`) against external accounts/quota: **`NOT VERIFIED`**.
- Interactive desktop Wayland GUI mouse/IME visual walkthrough: awaits owner verification.
