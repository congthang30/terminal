# CT-Terminal Shared Context — Security & Privacy Review

**Date:** 2026-12-31  
**Scope:** `crates/ct-core/src/context/`, `crates/ct-core/src/pty/platform_ipc.rs`, `crates/ct-context-mcp/`, `crates/ct-app/src/views/context*.rs`

---

## 1. Security Model & Boundaries

- **Application-level isolation (enforced):** Workspace-scoped SQLite databases (`0700`/`0600`), thread-scoped capability grants, per-entry audience ACLs, epoch/watermark-bound compact MAC cursors (`<= 256` chars), strict schema validation (`additionalProperties: false`), single-use 256-bit CSPRNG bootstrap nonces over inherited pipe FDs + `0700`/`0600` UDS `SO_PEERCRED` + Linux `/proc` ancestry verification.
- **OS-level same-UID boundary (explicit limitation):** Local processes running as the same OS user UID can read user-owned files under `~/.local/share/ct-terminal/` by OS design. Shared Context protects against accidental cross-scope bugs, prompt-injection escalation, and compliant MCP clients—not hostile same-UID malware.
- **Zero PTY Injection & Zero Auto-Execution:** No code path in Shared Context writes to PTYs or injects Enter. Shared context entries are sanitized plain text treated strictly as untrusted data.
- **Zero Secret Persistence:** `check_no_secrets` blocks known API key prefixes, private key headers, multi-occurrence credential assignments, ANSI/bidi-split secrets, and sensitive paths (`.env`, `.env.*`, `id_rsa*`, `id_ed25519*`, `.aws/credentials`, Windows drive letters, `..` traversal) across bodies, metadata, tags, and Git snapshot diffs.

---

## 2. Independent Audit Findings & Disposition

An independent read-only multi-role audit identified **2 P0** and **13 P1** defects. Every verified P0 and P1 defect was reproduced, fixed at root cause, and locked with regression tests (`crates/ct-core/tests/context_audit_regressions.rs`, `crates/ct-context-mcp/tests/stdio_*.rs`):

| ID | Severity | Finding | Root-Cause Fix & Evidence | Status |
| --- | --- | --- | --- | --- |
| AUD-01 | **P0** | `read_inherited_pipe_fd` took arbitrary `i32` in safe fn -> `from_raw_fd` | Marked `pub unsafe fn` with `# Safety` contract + `fstat` `S_ISFIFO` check + saturating cap + `pipe2(O_CLOEXEC)` + `SO_PEERCRED` len/PID check (`platform_ipc.rs`, `main.rs`) | **FIXED** |
| AUD-02 | **P0** | Hex-JSON cursors exceeded 256-char MCP schema cap & lacked filter binding | Replaced with compact 63-char SHA-256 MAC cursor (`r1:`/`s1:`) binding workspace, epochs, principal, thread, ref/filter, watermark, expiry (`cursor.rs`, `context_audit_regressions.rs`) | **FIXED** |
| AUD-03 | **P1** | `ContextWorker::shutdown` could deadlock when 64-slot channel was full | Added `AtomicBool` shutdown flag + `Option<SyncSender>::take()` before `handle.join()` (`worker.rs`, `context_audit_regressions.rs`) | **FIXED** |
| AUD-04 | **P1** | Secret scanner checked only first assignment match & ran before ANSI/bidi strip | Loop all occurrences of every marker; run `check_no_secrets` both before and after `sanitize_plain_text` (`safety.rs`, `context_audit_regressions.rs`) | **FIXED** |
| AUD-05 | **P1** | `.env.local`, `id_rsa.bak`, Windows drive paths bypassed `validate_safe_rel_path` | Normalized `\`, blocked drive letters `[A-Za-z]:`, blocked `.env*`, `id_rsa*`, `id_ed25519*` segments (`safety.rs`) | **FIXED** |
| AUD-06 | **P1** | `#[serde(transparent)]` ID types bypassed `validate_id_str` on deserialize | Implemented custom `Deserialize` calling `Self::parse` inside `define_id_type!` (`identity.rs`) | **FIXED** |
| AUD-07 | **P1** | `read:list`-only grant could probe body/metadata via search filters | Enforced `can_read_body` for `query` and `can_read_metadata` for `task_id`/`related_to` (`store_search_rank.rs`) | **FIXED** |
| AUD-08 | **P1** | Cross-audience existence/version oracles on read, parents, series history | Checked `is_visible_to_actor` before version checks (`store_read_row.rs`, `store_publish_validate.rs`) and enforced visibility/scope in `list_series_history` (`changes.rs`) | **FIXED** |
| AUD-09 | **P1** | Missing `verify_actor_scope` / ownership guards on handoff tasks, claims, summaries | Enforced `verify_actor_scope` across task mutations, actor ownership on `confirm_cancel_task`, `AND owner_principal=?4` + strict error propagation in `acquire_file_claim`, and `single_doc`/principal scope in `generate_thread_summary` | **FIXED** |
| AUD-10 | **P1** | Raw `git diff` could ingest secrets & subdir join broke worktree hashing | Joined `git status` paths onto `repo.worktree_root`; sanitized & secret-checked `diff_excerpt` with redaction fallback (`snapshot.rs`) | **FIXED** |
| AUD-11 | **P1** | `restore_verified_backup` unlinked live DB before rename; missing schema check | Atomic `fs::rename(&staged, target)` before cleaning WAL/SHM sidecars; verified `user_version <= CURRENT_SCHEMA_VERSION`; added `sync_all()` on backup (`maintenance.rs`) | **FIXED** |
| AUD-12 | **P1** | `single_doc` pagination broke `next <=> truncated` & consumed on page 1 | Emit `next` when `truncated` and consume single-doc grant only on final page (`!truncated`) (`store_read.rs`) | **FIXED** |
| AUD-13 | **P1** | `publish` didn't verify `task_id` existence; MCP lacked `outputSchema` & reused `--stable-op-key` | Verified `task_id` against `agent_task` (`store_publish.rs`); added `outputSchema` (`schema.rs`); consumed one-shot `stable_op_key.take()` & moved `UNBOUND` check first (`tools.rs`) | **FIXED** |
| AUD-14 | **P1** | GPUI Enable/Disable race could re-enable SQLite after Disable | Removed `set_workspace_enabled(true)` from `refresh_workspace_async`; dedicated `toggle_enabled` write + generation guards + full state reset (`context_actions.rs`) | **FIXED** |

---

## 3. Residual Risks & P2/P3 Backlog

- **P2 (Tracked for post-v0.1 hardening, non-blocking for local/MVP):**
  - Wire `ContextPanelView` through a long-lived per-workspace `ContextWorker` & host `BootstrapIpcServer` directly in `ct-app` (currently UI calls short-lived off-UI `ContextStore::open`, and managed launch bootstrap is verified via multi-process integration tests).
  - Add `.overflow_y_scroll()` to long timeline/preview containers and `show_archived` toggle button in sidebar.
  - Follow `next` cursors in `export_thread_markdown` for >20-entry threads and read-only `DEFERRED` transactions in `read_impl` for non-single-doc reads.
  - Wire `--ingest-hook` CLI to commit verified candidates directly once native Level 3 pilots pass (currently evaluates & exits fail-closed without writing to stdout/PTY).
- **Native Provider Risks:** Live interactive CLI behavior (`codex`, `agy`, `claude`, `gemini`) remains `NOT VERIFIED` until authorized user pilot runs.
