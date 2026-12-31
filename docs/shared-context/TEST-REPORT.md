# CT-Terminal Shared Context — Test & Benchmark Report

**Date:** 2026-12-31  
**Platform:** Fedora Linux 44 (`x86_64`), Rust `1.100.1` (edition `2024`), bundled SQLite `>= 3.51.3` (`rusqlite =0.44.0`, FTS5 + WAL-reset fix)

---

## 1. Automated Test Summary

| Suite | Tests Passed | Failed | Ignored | Verification Type |
| --- | --- | --- | --- | --- |
| `ct-core` unit tests | **58** | 0 | 0 | Runtime verified (Linux) |
| `ct-core` integration: `context_core` | **2** | 0 | 0 | Runtime verified (Linux) |
| `ct-core` integration: `context_pagination` | **1** | 0 | 0 | Runtime verified (Linux) |
| `ct-core` integration: `context_concurrency` | **4** | 0 | 0 | Runtime verified (Linux) |
| `ct-core` integration: `context_security` | **2** | 0 | 0 | Runtime verified (Linux) |
| `ct-core` integration: `context_evidence` (R8.1) | **2** | 0 | 0 | Runtime verified (Linux) |
| `ct-core` integration: `context_handoff` (R8.2) | **2** | 0 | 0 | Runtime verified (Linux) |
| `ct-core` integration: `context_ingest` (R9.1–R9.4) | **2** | 0 | 0 | Runtime verified (Linux) |
| `ct-core` integration: `context_search_summary` (R10) | **2** | 0 | 0 | Runtime verified (Linux) |
| `ct-core` integration: `context_scenarios_a_h` (D/E/F) | **3** | 0 | 0 | Runtime verified (Linux) |
| `ct-core` integration: `context_audit_regressions` (P0/P1) | **3** | 0 | 0 | Runtime verified (Linux) |
| `ct-core` integration: `context_benchmark` (Normal/Extended/20-writer) | **1** (+1 explicit 10k) | 0 | 1 (`--include-ignored` PASS) | Runtime verified (Linux `--release`) |
| `ct-context-mcp` integration: `stdio_e2e` (3-process SQLite handoff) | **1** | 0 | 0 | Runtime verified (Linux) |
| `ct-context-mcp` integration: `stdio_recovery` (`SIGKILL` replay) | **1** | 0 | 0 | Runtime verified (Linux) |
| `ct-context-mcp` integration: `stdio_security` (framing, pairing, PTY survival) | **2** | 0 | 0 | Runtime verified (Linux) |
| `ct-terminal-view` unit tests | **9** | 0 | 0 | Runtime verified (Linux) |
| `ct-app` unit tests | **7** | 0 | 0 | Runtime verified (Linux) |
| **Main Workspace Total (`scripts/check.sh`)** | **102** (+1 explicit 10k bench) | **0** | **1** | **PASS** |
| `spikes/context` independent R7.0 spike tests | **29** | **0** | **0** | **PASS** |

- `cargo fmt --all --check`: **PASS**
- `cargo clippy --workspace --all-targets -- -D warnings`: **PASS** (0 warnings)
- File-length rule (`<= 300` lines across all `crates/**/*.rs`): **PASS** (100% compliant)

---

## 2. End-to-End Acceptance Scenarios (A–H)

| Scenario | Description | Fixture / SQLite Multi-Process Result | Native Interactive AI CLI Result | Evidence |
| --- | --- | --- | --- | --- |
| **A — Sequential Collaboration** | Codex A -> Agy I -> Claude V -> Agy F with pinned revisions | **PASS** | `NOT VERIFIED` | `crates/ct-context-mcp/tests/stdio_e2e.rs`, `context_core.rs` |
| **B — Parallel Collaboration** | Concurrent writers, CAS supersede, advisory file claim conflict warnings | **PASS** | `NOT VERIFIED` | `context_concurrency.rs`, `context_evidence.rs`, `context_benchmark.rs` |
| **C — Multiple Instances** | 2 Codex / 2 Agy same `cwd`, principal/conversation isolation, fail-closed | **PASS** | `NOT VERIFIED` | `context_security.rs`, `spikes/context/tests/group_d_session_identity.rs` |
| **D — Persistence** | Close & reopen SQLite; threads/entries survive; revoked grants stay denied | **PASS** | `NEEDS HUMAN VERIFICATION` (GUI) | `context_scenarios_a_h.rs::scenario_d_*` |
| **E — Multiple Features** | Multiple threads per workspace; never picks latest workspace-wide; ambiguity resolution | **PASS** | `NOT VERIFIED` | `context_scenarios_a_h.rs::scenario_e_*` |
| **F — Cross-Agent Knowledge** | Answers all 7 knowledge queries (Codex work, Agy files, Claude review, auth owner, decision, blockers, review fixed) | **PASS** | `NOT VERIFIED` | `context_scenarios_a_h.rs::scenario_f_*`, `context_search_summary.rs` |
| **G — Failure Recovery** | MCP `SIGKILL` crash, receipt replay, conflict block, DB corrupt quarantine, PTY survival | **PASS** | `NOT VERIFIED` | `stdio_recovery.rs`, `stdio_security.rs`, `context_concurrency.rs` |
| **H — Privacy & Security** | Zero cross-workspace/thread leak, secret canary blocked (incl. multi-match & ANSI-split), zero auto-Enter/PTY injection | **PASS** | `NOT VERIFIED` | `context_security.rs`, `context_audit_regressions.rs`, `stdio_security.rs` |

---

## 3. Performance Benchmarks (Real Release Measurements)

Measured on Linux x86_64 via `cargo test --release -p ct-core --test context_benchmark -- --include-ignored --nocapture`:

| Corpus / Workload | Pre-FTS5 (Linear Scan) | Post-FTS5 (SQLite FTS5 + Vietnamese Folding) | Speedup / Notes |
| --- | --- | --- | --- |
| **Normal (200 entries)** — `hand_tracking_v2` | `p50 = 4.22 ms`, `p95 = 5.17 ms` | **`p50 = 1.83 ms`, `p95 = 3.80 ms`** | **2.3x faster** (`total_bytes = 4.80 MB`) |
| **Normal (200 entries)** — `"dang nhap"` (Vietnamese folded) | 0 matches (unsupported) | **`p50 = 1.56 ms`, `p95 = 2.14 ms`** | Exact NFC/NFD + `Đ/đ -> d` match |
| **Extended (2,000 entries)** — `hand_tracking_v2` | `p50 = 40.07 ms`, `p95 = 47.32 ms` | **`p50 = 8.33 ms`, `p95 = 8.71 ms`** | **4.8x faster** (`total_bytes = 8.62 MB`) |
| **Extended (2,000 entries)** — `"dang nhap"` | 0 matches | **`p50 = 8.86 ms`, `p95 = 17.07 ms`** | Exact folded match |
| **Large (10,000 entries)** — `hand_tracking_v2` | `p50 = 179.33 ms`, `p95 = 179.70 ms` | **`p50 = 10.89 ms`, `p95 = 10.98 ms`** | **16.5x faster** (`total_bytes = 25.25 MB`) |
| **20 Concurrent Writers (60 commits)** | `274 ms` total (0 failures) | **`327 ms` total** (0 failures, live FTS5 upsert in TX) | `~5.45 ms/commit` under 20-thread contention |
| **Disabled Baseline** | 0 DB files opened, 0 workers spawned | **0 DB files opened, 0 workers spawned** | Zero runtime overhead when disabled |
| **100,000-entry long soak & GUI FPS/PTY throughput** | `NOT VERIFIED` | `NOT VERIFIED` | Requires interactive GPU Wayland session / extended soak run |

---

## 4. Build & Packaging Verification

| Artifact / Platform | Binary Sizes | Status | Verification Level |
| --- | --- | --- | --- |
| Linux Release (`ct-app` + `ct-context-mcp`) | `ct-app`: `55 MiB`, `ct-context-mcp`: `4.3 MiB` | **PASS** | Runtime verified (Fedora 44 x86_64) |
| Linux Tarball (`dist/ct-terminal-0.1.0-linux-x86_64.tar.gz`) | Bundles `ct-terminal` + `ct-context-mcp` (`0755`) + `install.sh` | **PASS** | Runtime verified (`tar -tzf`) |
| Linux RPM (`dist/ct-terminal-0.1.0-1.fc44.x86_64.rpm`) | Bundles `/usr/bin/ct-terminal` + `/usr/bin/ct-context-mcp` (`0755`) | **PASS** | Runtime verified (`rpmbuild` + `rpm -qlp`) |
| Linux DEB / Arch PKGBUILD | Updated to bundle `ct-context-mcp` | **Source reviewed** | `NOT VERIFIED` (host is Fedora RPM) |
| macOS (`build-macos.sh`) / Windows (`build-windows.ps1`, `.iss`) | Updated to bundle `ct-context-mcp` / `.exe` | **Source reviewed** | `NOT VERIFIED` (Linux host only) |
