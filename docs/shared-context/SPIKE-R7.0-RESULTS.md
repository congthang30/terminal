# R7.0 Technical Spike — Corrective Evidence & Gate Report

**Date:** 2026-12-31 (Corrective Round after Independent Code Review)  
**Spike Crate:** `spikes/context/` (`ct-context-spike`, binary `ct-context-spike-mcp`)  
**Policy Compliance:** Zero production crates modified (`crates/ct-core`, `crates/ct-terminal-view`, `crates/ct-app` untouched); zero new unapproved crates added; zero real CLI configs touched (`~/.codex`, `~/.claude`, `~/.gemini`, `~/.config`); zero external provider prompts or paid account calls executed.

---

## 1. Environment & Measured Artifacts

| Component | Measured Value | Source |
| --- | --- | --- |
| OS / Kernel | Fedora Linux 44 (Workstation Edition), `Linux 7.3.9-200.fc44.x86_64` | `uname -a`, `/etc/os-release` |
| Rust Toolchain | `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1` | `--version` |
| SQLite / Python | `sqlite3 3.51.2`, `Python 3.14.11` | `--version` |
| Installed CLIs (read-only `--version`/`--help`) | `codex 0.179.0`, `claude 2.1.348`, `agy 1.6.6`, `gemini 0.66.0` | read-only CLI check |
| Spike MCP Binary | `ct-context-spike-mcp` release build: **1.6 MiB** unstripped (pure Rust, zero Tokio, zero `rmcp`, includes temporary IPC Shared Oracle + MCP stdio) | `cargo build --release` |
| File-Length Audit | **39/39** `.rs` files in `spikes/context/` are strictly `<= 300` lines; **100%** of `crates/**/*.rs` `<= 300` lines | `scripts/check.sh` + spike audit |

---

## 2. Executive Gate Summary (Calibrated to Actual Evidence)

> **Strict Gate Rule:** Deterministic, in-process, and cross-process spike tests do **NOT** prove Native Interactive CLI E2E behavior. Recovery tested here holds **only while the temporary in-memory Shared Oracle IPC process stays alive**; durable recovery across full crash/reboot requires R7.1 SQLite. Security/isolation checks reflect our **synthetic canary fixture matrix**, not a formal proof of zero leaks in arbitrary environments.

| Capability | Verdict | Exact Verified Scope & Condition |
| --- | --- | --- |
| **Cross-Process Shared Context (`Codex → Agy → Claude → Agy`) via Temporary IPC Shared Oracle** | **PASS (Spike IPC) / NOT VERIFIED (Native CLI)** | 3 independent OS `ct-context-spike-mcp` processes + 1 harness-owned UDS oracle proved live `A → I → V → F` handoff with zero pre-seeded handoff entries (`cross_process_flow.rs`). Live native CLI TUI runs remain `NOT VERIFIED`. |
| **Authorized Atomic Supersede, Stale Enforcement & `STORAGE.md` Semantics** | **PASS (Spike Oracle)** | Enforces entry ACL, owner/explicit supersede permission, ACL preservation on `v2`, atomic pre-mutation validation (quota/receipt/conflict leave `v1` intact), unique `entry.id` per version row, actionable `StaleVersion` rejection on stale reads/parents, historical read separation (`regressions_store.rs`, `regressions_store_extra.rs`). |
| **MCP Stdio Wire Protocol (`2025-11-25`)** | **PASS (Real Binary)** | Bounded frame reader (`<= 64 KiB`, no unbounded `read_line`), `-32002` pre-initialize guard, version mismatch (`-32602`), inline schema (`5,277 B`) smaller than `$defs/$ref` (`5,454 B`), strict validation, UTF-8 pagination, clean EOF exit (`group_b_mcp_protocol.rs`). |
| **Cross-Process Idempotency & Adapter Restart Recovery** | **CONDITIONAL GO (Spike In-Memory Only)** | Verified across independent adapter restarts while temporary Shared Oracle lives: lost ACK + stable key returns `replayed=true` (`0` extra mutations), digest mismatch returns `CONFLICT`, lost adapter-local RAM key returns `POSSIBLE_DUPLICATE`, intentional repeat allowed after 5-min window (`cross_process_recovery.rs`). Full-crash durable recovery requires **R7.1 SQLite** (`NOT VERIFIED` in spike). |
| **Bootstrap Auth & Pairing Integration (No `--connection` Shortcut)** | **CONDITIONAL GO (Linux OS + Spike IPC) / NOT VERIFIED (Host CLIs)** | End-to-end inherited pipe FD (zero secret in `argv`/`env`) + UDS `0700`/`0600` `SO_PEERCRED` + `/proc/<pid>/stat` ancestry + 256-bit CAS nonce minting real scoped grants and enforcing `workspace_id`, `pane_generation`, `conversation_key`, TTL, revocation, and restart (`bootstrap_integration.rs`). Native CLI host forwarding & raw tool-result fingerprint UI rendering remain `NOT VERIFIED`. |
| **Session Identity (Policy vs Detection)** | **PASS (Policy) / NOT VERIFIED (Host Auto-Detection)** | Policy layer (`active_grant`) fails closed on conversation mismatch, pane generation change, fork, and TTL expiry without manual `revoked` hacks (`group_d_session_identity.rs`). Automatic host conversation-switch detection without trusted host hooks/signals is **`NOT VERIFIED`** and must fail closed. |
| **Clock Separation & Expiration** | **PASS (Spike)** | Separate `SpikeClock::Fake` (deterministic tests) and `SpikeClock::System` (`--real-clock` live harness) enforcing grant TTL, pair window TTL, nonce TTL, duplicate window, and cursor TTL + pruning (`regressions_store_extra.rs`). |
| **Native Interactive CLI E2E, Vietnamese Tool Calling & Native Overhead** | **NOT VERIFIED** | Blocked pending explicit user approval for disposable account/quota usage. Persistent lifecycle-managed harness (`--dry-run` / `--prepare <dir>` + `cleanup.sh`) wired to Shared Oracle is ready at `spikes/context/harness/native_pilot_dryrun.sh`. |
| **Level 3 Auto Publish — Codex / Claude / Gemini** | **NOT VERIFIED (Native) / PASS (Synthetic Classifier)** | Synthetic classifier: `TP=3`, `FP=0`, `FN=0`, `11/11` negative fixtures blocked, `1/1` duplicate blocked (`group_g_auto_publish.rs`). Live native hook finality remains `NOT VERIFIED`. |
| **Level 3 Auto Publish — Agy** | **NO-GO** | Documented `Agy Stop` hook lacks a verified final-response text field (`MVP.md`, `AUDIT.md`). Must stay at Level 2 / Level 1. |
| **Overall Gate Verdict for R7.1 (`Shared Context Core + SQLite`)** | **CONDITIONAL GO (Pending User Approval)** | All P0/P1/P2 corrective defects identified by independent review are fixed and regression-tested (`29/29` spike tests + `65/65` workspace tests pass). **Condition:** R7.1 delivers durable SQLite storage, identity, and policy core only; R7.3 native auto-pair and prompt tuning remain gated on an authorized native CLI pilot. |

---

## 3. Corrective Findings Resolution Matrix

| Finding | Reproduction Evidence (Before Fix) | Root Cause | Fix & Regression Test | Status |
| --- | --- | --- | --- | --- |
| **P0-01** | Process 1 Codex published `e_101` (`rev 8`); Process 2 Agy search returned `empty` (`watermark 7`). | Each `ct-context-spike-mcp` process initialized its own private in-memory `OracleStore`. | Added temporary harness-owned `SharedOracleServer` over `0700`/`0600` UDS + `IpcOracleClient` (`oracle_ipc.rs`, `oracle_client.rs`). Verified 3 independent OS processes (`Codex → Agy → Claude → Agy`) in `tests/cross_process_flow.rs`. | **PASS** |
| **P0-02** | Agy got `NOT_FOUND` reading `canary_codex1_only` v1, then succeeded superseding it to v2. | `prepare_supersede` lacked ACL visibility check, owner/permission check, and ACL inheritance. | Added `owner_principal`, `can_supersede_any`, visibility check (`NotFound`), owner/permission check (`Denied`), and ACL inheritance on v2 (`store_publish.rs`). Regression: `p0_02_*` in `regressions_store.rs` & `regressions_store_extra.rs`. | **PASS** |
| **P0-03** | Failed supersede (`Quota`) left v1 as `STALE_VERSION` and v2 as `NOT_FOUND`. | `prepare_supersede` mutated `entry.lifecycle = Superseded` before `check_quota` ran. | Split read-only `validate_supersede` from `commit_atomic`; all checks (ACL, parents, supersede, quota, simulated receipt failure) run before any mutation. Regression: `p0_03_*` in `regressions_store.rs` & `regressions_store_extra.rs`. | **PASS** |
| **P1-01** | Stale review (after `I v1 → v2`) still returned body on `context_read` and succeeded as parent of `context_publish`. | `read()` and `validate_parents()` did not block `Freshness::Stale`. | Actionable `read()` and `validate_parents()` reject `Freshness::Stale` with `StaleVersion`; added explicit `read_historical()` for UI/audit inspection (`store_read.rs`, `store_publish.rs`). Regression: `p1_01_*` in `regressions_store.rs`. | **PASS** |
| **P1-02** | Two adapter processes publishing with `--op-key stable_repro_key` both returned `replayed=false`. | Receipts lived in adapter-local RAM instead of a shared store. | Moved receipts into Shared Oracle IPC; verified lost-ACK + adapter restart replay (`replayed=true`, 0 extra mutations), `CONFLICT`, lost-key `POSSIBLE_DUPLICATE`, and post-window repeat (`tests/cross_process_recovery.rs`). Documented in-memory scope vs R7.1 SQLite. | **PASS (Spike Scope)** |
| **P1-03** | Group D tests manually set `grant.revoked = true` before asserting denial. | Tests simulated revocation manually instead of exercising policy evaluation & stating detection boundaries. | Moved conversation/pane-generation/TTL enforcement into `OracleStore::active_grant()` and refactored `tests/group_d_session_identity.rs` into explicit policy vs detection tests, leaving native host auto-detection `NOT VERIFIED`. | **PASS (Policy) / NOT VERIFIED (Native)** |
| **P1-04** | `--connection` CLI flag bypassed bootstrap authentication. | Bootstrap registry was tested standalone, not wired to MCP data path. | Connected inherited pipe FD (no secret in `argv`/`env`) + UDS `SO_PEERCRED` + `/proc` ancestry redeem to dynamic scoped grant creation in `SharedOracleServer`; enforced `workspace_id`, `pane_generation`, `conversation_key`, TTL, revocation, and restart (`tests/bootstrap_integration.rs`). | **PASS (Spike IPC) / NOT VERIFIED (Host CLIs)** |
| **P1-05** | Fixed timestamp `1_798_761_600_000` used everywhere, including CLI binary. | No separation between deterministic fake clock and real wall clock. | Added `SpikeClock::Fake` vs `SpikeClock::System` (`--real-clock` flag), plus cursor TTL (`CURSOR_TTL_MS`) and `prune_expired_cursors()`. Regression: `p1_05_*` in `regressions_store_extra.rs`. | **PASS** |
| **P1-06** | `native_pilot_dryrun.sh` deleted temp config dir immediately on script exit via `trap`. | Single-shot `mktemp` + `EXIT` trap broke session persistence for manual pilot execution. | Replaced with `--dry-run` (no disk writes) and `--prepare <dir>` creating persistent `0700` dir, `start-oracle.sh`, shared-oracle `claude-mcp.json` / `agy-settings.json` / `codex` command (`--real-clock`), and explicit `cleanup.sh`. | **PASS (Lifecycle Verified)** |
| **P2** | Files >300 lines, unbounded `read_line`, missing pre-init guard, failed delete bumped revision, reused `entry.id` on v2, thread `last_changed_revision` not updated. | Spike shortcuts diverged from `CODING_RULES.md`, MCP lifecycle, and `STORAGE.md`. | Split all spike `.rs` files (`39/39 <= 300` lines), added bounded `read_bounded_line`, enforced `-32002` before `initialize`, checked entry before allocating revision in `delete_entry`, updated `thread.last_changed_revision`, assigned unique `entry.id` per version row. | **PASS** |

---

## 4. Test Execution Summary (Actual Run)

- `scripts/check.sh`: **PASS** (`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `65/65` workspace tests, `file-length <= 300`).
- `spikes/context`:
  - `cargo fmt --manifest-path spikes/context/Cargo.toml --check`: **PASS**
  - `cargo clippy --manifest-path spikes/context/Cargo.toml --all-targets -- -D warnings`: **PASS** (`0` warnings)
  - `cargo test --manifest-path spikes/context/Cargo.toml`: **PASS** (`29/29` passed across 16 test binaries: 5 unit + `bootstrap_integration` 1 + `cross_process_flow` 1 + `cross_process_recovery` 1 + `group_a_fake_cli` 1 + `group_a_isolation` 1 + `group_b_idempotency` 1 + `group_b_mcp_protocol` 1 + `group_d_session_identity` 3 + `group_e_manual_pairing` 1 + `group_e_pairing_bootstrap` 2 + `group_f_tool_benchmark` 1 + `group_g_auto_publish` 1 + `group_h_recovery_privacy` 2 + `regressions_store` 4 + `regressions_store_extra` 3)
  - `cargo build --release --manifest-path spikes/context/Cargo.toml --bin ct-context-spike-mcp`: **PASS** (`1.6 MiB`)
  - File-length audit (`spikes/context/**/*.rs`): **PASS** (`39/39` files `<= 300` lines, max `297` lines)
  - Native pilot harness lifecycle (`--dry-run`, `--prepare`, JSON/socket validation, `cleanup.sh`): **PASS**

---

## 5. Answers to All 20 Questions (`SPIKE-R7.0.md`)

| ID | Question | Layer Verdict | Concise Evidence |
| --- | --- | --- | --- |
| **01** | Codex interactive publish được không? | **PASS (Cross-Process MCP) / NOT VERIFIED (Native TUI)** | Independent Codex OS process published `A` to Shared Oracle (`cross_process_flow.rs`). Native Codex TUI is `NOT VERIFIED`. |
| **02** | Agy đọc đúng không? | **PASS (Cross-Process MCP) / NOT VERIFIED (Native TUI)** | Independent Agy OS process discovered & read exact `A` published by Codex (`cross_process_flow.rs`). Native Agy TUI is `NOT VERIFIED`. |
| **03** | Claude đọc nhiều ref không? | **PASS (Cross-Process MCP) / NOT VERIFIED (Native TUI)** | Independent Claude OS process read `I` and followed `parent_refs` to `A` (`cross_process_flow.rs`) and `R` (`group_a_fake_cli.rs`). Native Claude TUI is `NOT VERIFIED`. |
| **04** | Agy quay lại đúng review? | **PASS (Cross-Process MCP) / NOT VERIFIED (Native TUI)** | Independent Agy OS process queried `kind=review, provider=claude, related_to=I` and read exact `V`; stale `V` after supersede is blocked (`regressions_store.rs`). Native TUI is `NOT VERIFIED`. |
| **05** | Agy server multiplex không? | **CONDITIONAL (Policy) / NOT VERIFIED (Native)** | `agy 1.6.6` ships `--server` vs `--no-server`; policy fails closed when conversation mismatches (`group_d_session_identity.rs`). Live multiplex behavior is `NOT VERIFIED`. |
| **06** | Managed auto-pair an toàn không? | **PASS (Linux OS + Spike IPC) / NOT VERIFIED (Host CLIs)** | Inherited pipe FD + UDS `SO_PEERCRED` + `/proc` ancestry + 256-bit CAS nonce rejected replay, expiry, wrong workspace, wrong ancestor, wrong app (`bootstrap_integration.rs`, `group_e_pairing_bootstrap.rs`). Host forwarding is `NOT VERIFIED`. |
| **07** | Bootstrap đi qua kênh nào? | **PASS (Linux Channels) / NOT VERIFIED (Host Forwarding)** | Primary: UDS `0700`/`0600` + `SO_PEERCRED` + `/proc` ancestry. Nonce handoff tested via inherited pipe FD (no secret in `argv`/`env`) and `0600` `O_NOFOLLOW` temp file. Host-specific forwarding is `NOT VERIFIED`. |
| **08** | Fingerprint hiển thị ở đâu? | **CONDITIONAL (Protocol) / NOT VERIFIED (Host UI)** | `context_pair_info` returns 128-bit fingerprint + expiry in MCP tool result without relying on stderr (`group_e_manual_pairing.rs`). Native host raw result rendering is `NOT VERIFIED`. |
| **09** | Hai Codex cùng cwd phân biệt được không? | **PASS (Policy) / NO-GO (Monitor `cwd+mtime`)** | Separate scoped grants isolate `Codex 01` and `Codex 02` in same cwd & thread (`group_d_session_identity.rs`); `cwd+mtime` collides and must not be used for auth. |
| **10** | Hai Agy cùng cwd phân biệt được không? | **CONDITIONAL (Isolated) / NOT VERIFIED (Shared Server)** | Independent grants isolate `Agy 01` vs `Agy 02`; conversation mismatch in same instance fails closed (`group_d_session_identity.rs`). Native `--no-server` vs default is `NOT VERIFIED`. |
| **11** | Fork có vô hiệu binding? | **PASS (Policy) / NOT VERIFIED (Native Hook)** | Forked connection starts `UNBOUND` with 0 inherited grants (`group_d_session_identity.rs`). Native CLI fork signal emission is `NOT VERIFIED`. |
| **12** | Resume có nhầm grant? | **PASS (Policy) / NOT VERIFIED (Native CLI)** | Expired grants fail closed on clock advance (`group_d_session_identity.rs`); `--last` is never accepted as identity. Native `--resume` behavior is `NOT VERIFIED`. |
| **13** | MCP restart có phục hồi đúng? | **CONDITIONAL GO (Spike In-Memory) / NOT VERIFIED (Full Crash)** | Adapter restart while Shared Oracle lives replays stable key (`replayed=true`, 0 extra mutations) and blocks blind duplicates (`cross_process_recovery.rs`). Full-crash durable recovery requires R7.1 SQLite. |
| **14** | Prompt tiếng Việt gọi tool đúng không? | **NOT VERIFIED (Live LLM)** | 12 Vietnamese cases + A/B/C/D variants validated against deterministic oracle; measured `tools/list` UTF-8 bytes: `A_inline=3,483 B`, `B_inline=5,277 B`, `B_defs=5,454 B`. Live LLM rates are `NOT VERIFIED`. |
| **15** | Có xác định final đáng tin? | **NO-GO (Agy) / NOT VERIFIED (Codex, Claude, Gemini Native)** | Synthetic classifier: `Precision=1.0`, `Recall=1.0`, `0 FP`, `11/11` negatives blocked (`group_g_auto_publish.rs`). Agy Stop hook lacks verified final text → `NO-GO`. Native live hooks are `NOT VERIFIED`. |
| **16** | Giữ TUI native không? | **PASS (PTY Layer) / NOT VERIFIED (Live AI TUI)** | `portable-pty` tests confirmed 0 CT-injected bytes and shell survival after MCP `SIGKILL` (`group_a_isolation.rs`, `group_h_recovery_privacy.rs`). Live AI CLI TUI focus/IME/Ctrl+C is `NOT VERIFIED`. |
| **17** | Cần API riêng không? | **NOT VERIFIED** | Design requires 0 provider API keys in CT; real per-account CLI entitlement/cost was not tested without user authorization. |
| **18** | Bao nhiêu lần xác nhận? | **NOT VERIFIED (Native Count)** | Target: 1 CT batch approval (+1 optional requirement share). Native CLI approval prompts remain `NOT VERIFIED`. |
| **19** | Bao nhiêu lần pairing? | **CONDITIONAL (Spike IPC) / NOT VERIFIED (Native)** | Managed Launch via verified bootstrap: 0 manual pairs; manual fallback: 1 fingerprint confirmation per connection (`group_e_manual_pairing.rs`). Native host rate is `NOT VERIFIED`. |
| **20** | Zero copy-paste đạt được không? | **PASS (Cross-Process Spike) / NOT VERIFIED (Native E2E)** | 4-turn handoff achieved 0 copy-paste, 0 manual IDs, and 0 PTY bytes across independent OS adapter processes (`cross_process_flow.rs`). Native E2E loop count is `0/0 (NOT VERIFIED)`. |

---

## 6. Remaining Risks & Next Gate

- **Same-UID OS Boundary:** Application-level isolation + `0700`/`0600` UDS/files cannot isolate hostile processes running under the same OS UID.
- **In-Memory Spike Recovery Limit:** Spike Shared Oracle is intentionally volatile in RAM; durable crash recovery and two-process SQLite WAL contention belong to **R7.1**.
- **Native CLI Unverified Stratum:** Live interactive LLM tool calling, host FD/env propagation, raw tool-result fingerprint rendering, and `agy` default vs `--no-server` multiplexing remain **`NOT VERIFIED`** until an authorized native pilot is run using `spikes/context/harness/native_pilot_dryrun.sh --prepare <dir>`.
- **Stopped Here:** Awaiting user review of corrective R7.0 evidence before proceeding to **R7.1** (and before any R7.1 dependency approval such as `rusqlite`).
