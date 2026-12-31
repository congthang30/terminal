# R7.0 Technical Spike — Evidence & Gate Report

**Date:** 2026-12-31  
**Baseline Commit:** `6472191` (`docs/shared-context/` V2) over `fb7f278`  
**Spike Crate:** `spikes/context/` (`ct-context-spike`, binary `ct-context-spike-mcp`)  
**Policy Compliance:** Zero real CLI configs modified (`~/.codex`, `~/.claude`, `~/.gemini`, `~/.config` untouched); zero external provider prompts or paid account calls executed without explicit user authorization; zero production crates (`crates/ct-core`, `crates/ct-terminal-view`, `crates/ct-app`) modified; zero new unapproved crates added.

---

## 1. Environment & Installed CLI Versions

| Component | Measured Value | Source |
| --- | --- | --- |
| OS / Kernel | Fedora Linux 44 (Workstation Edition), `Linux 7.3.9-200.fc44.x86_64` | `uname -a`, `/etc/os-release` |
| Rust Toolchain | `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1` | `rustc --version`, `cargo --version` |
| SQLite / Python | `sqlite3 3.51.2`, `Python 3.14.11` | `--version` |
| OpenAI Codex CLI | `codex-cli 0.179.0` (`/home/congthang/.local/bin/codex`) | `codex --version` |
| Claude Code | `2.1.348 (Claude Code)` (`/home/congthang/.local/bin/claude`) | `claude --version` |
| Antigravity CLI | `1.6.6` (`/home/congthang/.gemini/antigravity-cli/bin/agy`) | `agy --version` |
| Gemini CLI | `0.66.0` (`/home/congthang/.nvm/versions/node/v20.20.2/bin/gemini`) | `gemini --version` |
| Spike MCP Binary | `ct-context-spike-mcp` release build: **1.1 MiB** unstripped (pure Rust, zero Tokio, zero `rmcp`) | `cargo build --release` |

---

## 2. Executive Gate Summary

> **Important Distinction (`SPIKE-R7.0.md` Gate Rule):** Passing Fake CLI, real stdio protocol, OS bootstrap, and synthetic hook tests does **NOT** prove Native Interactive CLI E2E behavior. Every native LLM/TUI capability that requires external provider calls or account quota is explicitly reported as **`NOT VERIFIED`** below.

| Capability Layer | Verdict | Scope & Condition |
| --- | --- | --- |
| **Core Context Semantics (`R→A→I→V→F`, Ambiguity, Freshness, Quota, Isolation)** | **GO** | 100% deterministic pass (Group A + D); 0 cross-workspace/thread/session leaks; 0 PTY bytes injected. |
| **MCP Stdio Wire Protocol (`2025-11-25`, 3 Data Tools, Validation, Replay, CAS)** | **GO** | Real `ct-context-spike-mcp` binary verified over OS pipes (Group B); strict stdout JSON-RPC hygiene; inline schema (`5,277 B`) is smaller and safer than `$defs/$ref` (`5,454 B`). |
| **Linux Bootstrap IPC (`UDS 0700/0600` + `SO_PEERCRED` + `/proc` ancestry + 256-bit CAS nonce)** | **GO (OS Layer) / NOT VERIFIED (Host Forwarding)** | Kernel peer credentials, ancestry, TTL, concurrent barrier replay race (1 accept / 1 deny, 0 false accepts) passed on Linux. Host CLI child propagation remains `NOT VERIFIED` until authorized live pilot. |
| **Manual Pairing (`context_pair_info` + 128-bit fingerprint) & Unverified Single-Doc Grant** | **CONDITIONAL GO** | Works with stderr closed/ignored at protocol level; native host rendering of raw tool-result details remains `NOT VERIFIED`. |
| **Crash Recovery, Mid-Flight Revoke & Privacy Filtering** | **GO** | Real `SIGKILL` of adapter keeps `portable-pty` shell alive with 0 injected bytes; 0 secret canaries leaked in stdout/stderr/errors; 0 orphan processes or temp files. |
| **Native Interactive CLI E2E (`Codex → Agy → Claude → Agy`, Vietnamese Prompts, Tool Calling)** | **NOT VERIFIED** | Blocked pending explicit user approval for disposable account/quota usage & external provider calls. Disposable dry-run harness ready at `spikes/context/harness/native_pilot_dryrun.sh`. |
| **Level 3 Auto Publish — Codex / Claude / Gemini** | **NOT VERIFIED (Native) / CONDITIONAL (Classifier)** | Synthetic classifier achieved 100% precision (`3/3`) and 100% recall (`3/3`), blocked `11/11` negative cases & `1/1` duplicate; live native hook timing/finality remains `NOT VERIFIED`. |
| **Level 3 Auto Publish — Agy** | **NO-GO** | Documented `Agy Stop` hook exposes `conversationId`, `terminationReason`, `fullyIdle`, `continuationActive` without a verified final response text field (`MVP.md`, `AUDIT.md`). Must stay at Level 2 / Level 1. |
| **Overall R7.0 → R7.1 Readiness** | **CONDITIONAL GO** | Core storage, identity, policy, and protocol contracts (R7.1) are validated with zero blockers. Native pairing mode & instruction tuning (R7.3) remain gated on an authorized native CLI pilot. |

---

## 3. Experiment Matrix Results (Groups A–H)

Command executed:
`cargo test --manifest-path spikes/context/Cargo.toml -- --nocapture` (`18 passed; 0 failed; 0 ignored`), `cargo clippy --all-targets -- -D warnings` (`0 warnings`), `cargo fmt --check` (`PASS`).

| Group | Test Cases Executed | Expected Result | Actual Result | Evidence & Metrics | Layer Verdict |
| --- | --- | --- | --- | --- | --- |
| **Unit (`digest`, `safety`)** | NIST SHA-256 vectors, canonical JSON key-order invariance, 256-bit CSPRNG nonces, 128-bit fingerprints, secret/escape/bidi/path-traversal filters, Vietnamese UTF-8 boundary slicing | 5/5 pass | **5/5 PASS** | 0 panics, exact NIST SHA-256 match, lossless UTF-8 reconstruction | **GO** |
| **A · Fake CLI Deterministic** | Full MN-MOCAP `R→A→I→V→F` across 2 workspaces (`W`, `X`), 2 threads (`Hand Tracking`, `Documentation`), 2 analyses ambiguity, superseded `v1→v2`, deleted tombstone, unverified claim, pin switch between search/read, quota limit, real `portable-pty` 0-byte injection canary | 100% exact ref/deny/stale/quota; 0 leaks; 0 PTY bytes | **2/2 PASS** | `Resolution::Ambiguous` on 2 analyses; `Resolution::Unique` via `related_to=R`; `V` flips to `Freshness::Stale` when `I` superseded; `STALE_CURSOR` on thread switch; `QUOTA` enforced; `0` injected PTY bytes | **GO** |
| **B · MCP Protocol (Real Binary)** | Spawned `ct-context-spike-mcp` via OS stdio pipes: `initialize` + version mismatch (`-32602`), `tools/list` (`DefsRef` & `--inline-schema`), 6 negative schema rejections (`request_id`, `thread`, `author`, `verification_status`, `version=0`, blank body), malformed JSON (`-32700`), unknown method (`-32601`), Vietnamese UTF-8 pagination + `STALE_CURSOR`, lost ACK replay (`replayed=true`, 0 extra mutations), same-key digest mismatch (`CONFLICT`), different-key 5-min dup (`POSSIBLE_DUPLICATE`), `supersedes` CAS (`STALE_VERSION`), clean EOF exit | Strict JSON-RPC stdout, clean stderr, exact error codes, 1 mutation on replay | **2/2 PASS** | Exit code `0` on EOF; `stderr` = `0 bytes`; 6/6 invalid model-claimed fields rejected with `INVALID` and no `structuredContent`; mutation delta = `1` across lost-ACK + replay + conflict + dup | **GO** |
| **C · Native Interactive CLI** | Read-only binary & flag audit (`codex 0.179.0`, `claude 2.1.348`, `agy 1.6.6`, `gemini 0.66.0`), disposable dry-run harness generation (`native_pilot_dryrun.sh`). Live interactive LLM turns NOT executed without user approval. | Distinguish verified flags from live TUI E2E | **Flags Verified / Live E2E NOT VERIFIED** | Verified session-only flags: `claude --mcp-config --strict-mcp-config`, `agy --no-server --settings`, `codex -c`. Live 4-turn MN-MOCAP runs = `0/0 (NOT VERIFIED)` | **NOT VERIFIED** |
| **D · Session Identity** | 2 Codex, 2 Agy, 2 Claude in same cwd; same-thread principal-restricted canary (`canary_codex1_only`); independent revoke; Agy shared-server multiplex tab switch; fork invalidation on 1st call; expired resume rejection; `pane_generation` mismatch on restart; cross-thread read denial | 0 wrong-session reads, 0 metadata leaks, fail closed on multiplex/fork/resume/restart | **2/2 PASS (Deterministic) / NOT VERIFIED (Native)** | `Codex 02` received `NOT_FOUND` and 0 search hits for `Codex 01`'s same-thread canary; revoking `Agy 01`/`Claude 01` preserved `Agy 02`/`Claude 02`; multiplex/fork/resume/restart all returned `DENIED`/`UNBOUND` | **GO (Policy) / NOT VERIFIED (Native)** |
| **E · Managed & Manual Pairing** | Linux UDS (`0700`/`0600`) + `SO_PEERCRED` + `/proc/<pid>/stat` ancestry + 256-bit CAS nonce; concurrent 2-client barrier race; wrong `app_run_id` (second app); expired nonce; wrong ancestor PID; inheritable vs `O_CLOEXEC` pipe FD; exclusive `0600` `O_NOFOLLOW` temp file + symlink attack; `context_pair_info` 128-bit fingerprint; Unverified single-doc one-shot grant | 1 accept / 1 deny on race, 0 false accepts, symlink rejected, one-shot grant consumed | **3/3 PASS (OS/Protocol) / NOT VERIFIED (Host UI)** | Barrier race: `1` accepted, `1` denied (`0` false accepts); wrong app/ancestor/expired: `0` false accepts; `O_NOFOLLOW` rejected symlink; pipe FD inherited only when `CLOEXEC` cleared; `context_pair_info` returned only fingerprint+expiry and denied after close | **CONDITIONAL GO** |
| **F · Tool Behavior & Byte Overhead** | Validated 12 benchmark cases (`fixtures/tool_benchmark_cases.json`, 10 contract + no-tool control + out-of-scope), deterministic oracle verification, exact UTF-8 byte measurements for Variants A/B/C/D and `DefsRef`/`Inline` | Exact schema/oracle validity and measured byte sizes; no fake token conversion | **1/1 PASS (Oracle/Bytes) / NOT VERIFIED (Live LLM)** | Measured `tools/list` UTF-8 bytes: `A_inline=3,483 B`, `B_inline=5,277 B`, `B_defs=5,454 B`; instruction bytes: `C_extra=108 B`, `D_codex=170 B`, `D_claude=182 B`, `D_agy=175 B`, `D_gemini=148 B`. Live LLM tool selection rates: `NOT VERIFIED` | **NOT VERIFIED (Live)** |
| **G · Auto-Publish Feasibility (Level 3)** | Synthetic hook classifier across Codex (`Stop`), Claude (`Stop`, `StopFailure`, `SubagentStop`), Agy (`Stop`), Gemini (`AfterAgent`, `AfterModel`): final canary, duplicate hook, error, subagent, continuation, interrupt, compaction, tool fake-final, null text, missing opt-in, secret canary | 100% synthetic precision/recall, 0 FP, Agy fail-closed | **1/1 PASS (Synthetic) / NOT VERIFIED (Native)** | Synthetic: `TP=3`, `FP=0`, `FN=0`, `Precision=1.00`, `Recall=1.00`, `duplicates_blocked=1`; Agy rejected (`non_terminal_hook`) due to missing verified final-text field | **NO-GO (Agy) / NOT VERIFIED (Codex, Claude, Gemini Native)** |
| **H · Recovery & Privacy** | Real `SIGKILL` of `ct-context-spike-mcp` while `portable-pty` shell runs; reconnect fresh `initialize`; mid-flight workspace disable; 6 secret/escape/bidi canaries (`CANARY_SECRET_`, `sk-`, `PRIVATE KEY`, `.env`, OSC escape, bidi override) in body & metadata; path traversal (`../../etc/passwd`); oversized frame (`>64 KiB`); post-run orphan/temp check | PTY unaffected, 0 secret leaks in stdout/stderr/errors, 0 orphans | **2/2 PASS** | Killed MCP exited non-zero while PTY echoed `PTY_SURVIVES_MCP_CRASH` & exited `0`; 6/6 secret/control canaries blocked (`SECRET_BLOCKED`/`INVALID`) with `0` bytes echoed; `>64 KiB` frame rejected (`-32600`); `0` orphans, `0` leftover temp files | **GO** |

---

## 4. Answers to All 20 Questions (`SPIKE-R7.0.md`)

| ID | Question | Group & Evidence | Verdict | Answer |
| --- | --- | --- | --- | --- |
| **01** | Codex interactive publish được không? | B (`group_b_mcp_protocol`), C (`codex 0.179.0` flags) | **GO (Protocol) / NOT VERIFIED (Native TUI)** | Protocol `context_publish` passes 100% over real stdio binary with receipt & CAS. Live interactive Codex TUI turn requires authorized pilot (`codex -c mcp_servers...`). |
| **02** | Agy đọc đúng không? | A (`group_a_fake_cli`), C (`agy 1.6.6 --settings`) | **GO (Oracle) / NOT VERIFIED (Native TUI)** | Deterministic Agy connection reads exact analysis `A` pinned to `R` and rejects ambiguous search. Live Agy TUI read requires authorized pilot. |
| **03** | Claude đọc nhiều ref không? | A (`group_a_fake_cli`), C (`claude 2.1.348 --mcp-config`) | **GO (Oracle) / NOT VERIFIED (Native TUI)** | Deterministic Claude connection traverses `I → A → R` via `parent_refs` cleanly and preserves `verification_status: reported`. Live multi-read in Claude TUI is `NOT VERIFIED`. |
| **04** | Agy quay lại đúng review? | A (`group_a_fake_cli`), C | **GO (Oracle) / NOT VERIFIED (Native TUI)** | Deterministic Agy searches `kind=review, provider=claude, related_to=I`, finds unique valid `V`, publishes `F` (`v2`), and detects `V` turning `Stale` post-supersede. Live TUI is `NOT VERIFIED`. |
| **05** | Agy server multiplex không? | D (`group_d_session_identity`), C (`agy --help`: `--server` vs `--no-server`) | **CONDITIONAL GO (Policy) / NOT VERIFIED (Native)** | `agy 1.6.6` explicitly ships both shared server (`--server`, default) and isolated (`--no-server`) modes. Policy fails closed if conversation changes without per-call proof. Live multiplex behavior between default vs `--no-server` is `NOT VERIFIED` — must treat `--no-server` as separate stratum. |
| **06** | Managed auto-pair an toàn không? | E (`group_e_pairing_bootstrap`) | **GO (OS Layer) / NOT VERIFIED (Host Propagation)** | Linux UDS (`0700`/`0600`) + `SO_PEERCRED` + `/proc` ancestry + 256-bit CAS nonce achieved `1` accept / `1` deny on concurrent race and `0` false accepts against wrong app, wrong ancestor, and expired nonce. Requires native verification of whether each host keeps ancestry/endpoint intact. |
| **07** | Bootstrap đi qua kênh nào? | E (`group_e_pairing_bootstrap`) | **GO (UDS Primary) / CONDITIONAL (FD/File)** | Verified on Linux: (1) **UDS + `SO_PEERCRED` + `/proc` ancestry** is the strongest primary channel; (2) **Inherited Pipe FD** works only for direct exec with `CLOEXEC` cleared and fails if host closes FDs; (3) **`0600` `O_NOFOLLOW` temp file** rejects symlinks but carries same-UID risk; (4) **Env vars** must carry only non-secret locator hints. Host-specific forwarding matrix is `NOT VERIFIED` natively. |
| **08** | Fingerprint hiển thị ở đâu? | E (`group_e_pairing_bootstrap`) | **CONDITIONAL GO (Protocol) / NOT VERIFIED (Host UI)** | `context_pair_info` delivers 128-bit hex fingerprint + expiry in MCP `structuredContent` + `content[0].text` while unbound with an open 60s window, independent of `stderr` (which hosts may discard). Whether each native CLI displays raw tool-result details verbatim without LLM paraphrasing is `NOT VERIFIED`. |
| **09** | Hai Codex cùng cwd phân biệt được không? | D (`group_d_session_identity`), `AUDIT.md` | **GO (Scoped Grant) / NO-GO (Monitor Heuristic)** | Independent `connection_id` + `principal` + `instance_id` + `conversation_key` completely isolates `Codex 01` and `Codex 02` even in the same cwd & same thread (`0` canary leaks). Confirmed existing `agents_records.rs` (`cwd + mtime`) collides and MUST NOT be used for auth. |
| **10** | Hai Agy cùng cwd phân biệt được không? | D (`group_d_session_identity`), C (`agy --no-server`) | **CONDITIONAL GO (Isolated) / NOT VERIFIED (Shared Server)** | Independent connections isolate `Agy 01` vs `Agy 02` (revoking `Agy 01` keeps `Agy 02` intact). Under Agy shared-server mode, changing conversation inside one PID without per-call proof forces fail-closed revocation; native `--no-server` vs default test is `NOT VERIFIED`. |
| **11** | Fork có vô hiệu binding? | D (`group_d_session_identity`) | **GO (Policy) / NOT VERIFIED (Native Hook)** | Policy binds grant to `conversation_key`; a forked conversation starts unbound (`UNBOUND`) on its first call and never inherits parent grants. Native CLI fork signal emission (`codex fork`, `claude --fork-session`, `agy /fork`) is `NOT VERIFIED`. |
| **12** | Resume có nhầm grant? | D (`group_d_session_identity`) | **GO (Policy) / NOT VERIFIED (Native CLI)** | Policy rejects `--last` as identity and denies expired or mismatched grants (`DENIED`). Native CLI `--resume` session ID propagation into MCP child is `NOT VERIFIED`. |
| **13** | MCP restart có phục hồi đúng? | B (`group_b_mcp_protocol`), H (`group_h_recovery_privacy`) | **GO** | Killed `ct-context-spike-mcp` reconnects with fresh `initialize` handshake; stable `operation_key` replays (`replayed=true`, 0 extra mutations); lost RAM key does not silently duplicate (triggers reconcile / `UNKNOWN_OUTCOME`). |
| **14** | Prompt tiếng Việt gọi tool đúng không? | F (`group_f_tool_benchmark`) | **NOT VERIFIED (Live LLM)** | All 12 Vietnamese prompt cases + A/B/C/D variants and byte budgets (`3,483 B`–`5,454 B`) are built and oracle-verified; live LLM accuracy rates per host require an authorized pilot. |
| **15** | Có xác định final đáng tin? | G (`group_g_auto_publish`) | **NO-GO (Agy) / NOT VERIFIED (Codex, Claude, Gemini Native)** | Synthetic classifier achieves `Precision=1.0`, `Recall=1.0`, `0 FP`, blocking `StopFailure`, `SubagentStop`, `continuation`, `interrupt`, `compaction`, `AfterModel`, tool fake-finals, null text, duplicates, and secrets. **Agy** is `NO-GO` for Level 3 because its documented `Stop` hook lacks a verified final-text field. Live native hook firing for Codex/Claude/Gemini is `NOT VERIFIED`. |
| **16** | Giữ TUI native không? | A, H (`portable-pty` live tests) | **GO (CT PTY Layer) / NOT VERIFIED (Live CLI TUI)** | Real `portable-pty` tests proved 0 CT-injected bytes during MCP workflow and confirmed interactive shell survives `SIGKILL` of the MCP adapter cleanly. Live TUI focus/IME/Ctrl+C with real AI CLIs inside CT-Terminal requires human/native verification. |
| **17** | Cần API riêng không? | C, `AUDIT.md` | **NOT VERIFIED** | Architecture requires **zero** extra provider API keys on CT's side (CT never calls provider APIs directly; each CLI uses its own account/entitlement). Actual per-account entitlement/cost for Codex/Claude/Agy/Gemini was not tested without authorization. |
| **18** | Bao nhiêu lần xác nhận? | `README.md`, C, E | **NOT VERIFIED (Native Count)** | Architecture target for Level 2: `1` CT batch grant approval (+ `1` optional requirement share), `0` extra CT prompts during the 4 turns. Native CLI tool-approval prompts per host (`codex`/`claude`/`agy`/`gemini`) remain `NOT VERIFIED`. |
| **19** | Bao nhiêu lần pairing? | E (`group_e_pairing_bootstrap`) | **CONDITIONAL GO** | Managed Launch with verified UDS+ancestry: `0` manual pairs per launch (`1` automatic CAS bind). Manual Launch fallback: `1` user fingerprint confirm per stable connection (60s window). Native auto-pair success rate per host is `NOT VERIFIED`. |
| **20** | Zero copy-paste đạt được không? | A (Deterministic), C (Native) | **GO (Deterministic Flow) / NOT VERIFIED (Native E2E)** | Achieved `0` copy-paste, `0` manual IDs, and `0` PTY-injected bytes across all 4 turns (`R→A→I→V→F`) in deterministic tests. Native CLI E2E 4-turn loop count is `0/0 (NOT VERIFIED)`. |

---

## 5. Compatibility Matrix (Current Verified State)

| Provider & Installed Version | Mode / Disposable Flags (Verified via `--help`) | Level 1 (Manual Share) | Level 2 (MCP Stdio Pull + Explicit Publish) | Managed Auto-Pair (UDS + Ancestry) | Level 3 (Auto Publish Hook) |
| --- | --- | --- | --- | --- | --- |
| **Codex** `0.179.0` | `codex -c mcp_servers...` (disposable override) | **GO** (design/UI) | **NOT VERIFIED** (Protocol **GO**) | **NOT VERIFIED** (OS IPC **GO**) | **NOT VERIFIED** (Synthetic **PASS**) |
| **Claude Code** `2.1.348` | `claude --mcp-config <file> --strict-mcp-config` | **GO** (design/UI) | **NOT VERIFIED** (Protocol **GO**) | **NOT VERIFIED** (OS IPC **GO**) | **NOT VERIFIED** (Synthetic **PASS**) |
| **Agy** `1.6.6` (Isolated) | `agy --no-server --settings <file>` | **GO** (design/UI) | **NOT VERIFIED** (Protocol **GO**) | **NOT VERIFIED** (OS IPC **GO**) | **NO-GO** (no verified final-text hook field) |
| **Agy** `1.6.6` (Shared Server) | `agy --settings <file>` (default `--server`) | **GO** (design/UI) | **NOT VERIFIED** (Multiplex risk — fail closed) | **NOT VERIFIED** (Multiplex risk) | **NO-GO** |
| **Gemini CLI** `0.66.0` | `gemini --allowed-mcp-server-names ...` (NVM PATH) | **GO** (design/UI) | **NOT VERIFIED** (Account/entitlement unknown) | **NOT VERIFIED** | **NOT VERIFIED** (Synthetic **PASS**) |

---

## 6. Key Technical & Security Findings

1. **Inline JSON Schema Beats `$defs/$ref`:** Measured `tools/list` payload for Variant B is **5,277 bytes** (`Inline`) vs **5,454 bytes** (`DefsRef`) — inline is **177 bytes smaller** AND eliminates host JSON Schema 2020-12 `$ref` compatibility risk. **Recommendation:** Emit inline schemas in R7.3.
2. **Pure-Rust MCP Stdio Binary Footprint:** `ct-context-spike-mcp` compiles to **1.1 MiB** release with zero Tokio runtime and zero `rmcp` dependency, keeping memory/startup footprint minimal. Evaluate in R7.3 whether `rmcp` is even needed versus a lean, audited stdio JSON-RPC 2.0 implementation.
3. **UDS + `SO_PEERCRED` + `/proc` Ancestry Is Superior to Pipe FD & Temp File:** Inherited FDs break whenever a host CLI spawns with `close_range`/`CLOEXEC`, and temp files carry same-UID race risk even with `0600` + `O_NOFOLLOW`. Kernel-verified `SO_PEERCRED` + `/proc/<pid>/stat` ancestry + 256-bit CAS one-time nonce had **0 false accepts** under concurrent barrier race and second-app attack.
4. **Confirmed Same-UID Security Boundary:** As documented in `AUDIT.md`, application-level isolation prevents accidental cross-workspace/thread/session leaks and constrains compliant MCP clients, but does not isolate hostile processes running under the same OS user.
5. **Agy Level 3 Auto-Publish Is `NO-GO`:** Without a verified final-response text field on `Agy Stop`, reading `transcriptPath` to guess final output violates MVP invariants; Agy must remain on Level 2 (Explicit Publish) or Level 1 (Manual Share).
6. **Zero Secret / Escape Leakage Confirmed:** Secret patterns (`sk-`, `PRIVATE KEY`, `Bearer `, `.env`, `CANARY_SECRET_`), ANSI/OSC escapes, bidi overrides (`U+202E`), and path traversals (`../../etc/passwd`) are blocked across both body and metadata with **0 bytes** echoed in stdout, stderr, or error payloads.

---

## 7. Recommendation for Next Step

- **Option 1 — Proceed to R7.1 (`Shared Context Core + SQLite`) under `CONDITIONAL GO`:** All storage, identity, policy, revision, CAS, receipt, and privacy contracts are proven with zero architectural blockers. R7.1 is strictly UI-agnostic and transport-agnostic (`crates/ct-core/src/context/`), so it does not depend on native CLI host quirks. Before starting R7.1, user approval is required for:
  1. Moving from R7.0 to R7.1.
  2. Adding pinned `rusqlite` (SQLite 3.51.3+ WAL-reset verified) and/or `sha2` / `getrandom` crates per `docs/CODING_RULES.md`.
- **Option 2 — Run Live Native Pilot Before R7.1:** If you want native `NOT VERIFIED` items (Questions 01–05, 08, 10, 14, 17–20) measured on live `codex`, `claude`, `agy`, and `gemini` TUI sessions first, authorize disposable account/quota usage and run the session-only commands generated by `bash spikes/context/harness/native_pilot_dryrun.sh`.
