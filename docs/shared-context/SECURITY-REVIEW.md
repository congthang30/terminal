# CT-Terminal Shared Context — Security Review (R7.0 → R10.1)

**Date:** 2026-12-31  
**Final Code Commit:** `496c594`  
**Independent Reviews Completed:** R10 Review (`d491a22`: 2 P0 + 13 P1 fixed) + **R10.1 7-Role Independent Review (`1330a2b` + `496c594`: 6 P0 + 11 P1 fixed, 0 unresolved P0/P1)**

## Core Security Invariants Verified

1. **Zero Unauthorized Default Binding:** Bare `ct-context-mcp` fails closed to `UNBOUND`. Managed auto-bind (`TryManagedBind`) requires same-UID `SO_PEERCRED`, Linux `/proc/<pid>/stat` process ancestry & start-time verification (failing closed if start time is unavailable and re-verifying after walk), single-claim per active pane, and explicit user authorization.
2. **Agy Shared-Server Isolation:** Shared-server `agy` (without `--no-server`) is explicitly blocked on `TryManagedBind` (including when a generic pane has `provider: None` and the adapter sends `provider_hint = "agy"`).
3. **Manual Pairing Binding:** 128-bit CSPRNG fingerprint, 120s window, `PollManualPair` locked to exact `(peer_uid, peer_pid, peer_start_time)`, compensating SQLite revoke on confirmation race, and restart-free recovery on reject/expiry.
4. **In-Transaction Scope, Single-Doc & Write-Capability Enforcement:** All task mutations (`accept`, `start`, `block_task_as`, `resume`, `complete`, `reject`) and file claim mutations (`acquire`, `release` with `AND thread_id=?`) run `verify_actor_thread_scope_tx` inside `BEGIN IMMEDIATE`, rejecting revoked, expired, cross-thread, single-doc, and read-only grants. Consumed single-doc grants are rejected centrally in `validate_grant_active` (eliminating post-read `context_search` oracles) using `BEGIN IMMEDIATE` CAS + `grant_consumed` notice.
5. **Pane-Close & Disable Revocation:** Closing any pane (`HomeView::close_pane_by_id` / `terminate_all`) revokes its managed registration and SQLite grant; `disable_workspace` commits SQLite disable & grant revocation and revokes live IPC connections before reporting disabled to the UI.
6. **Level 3 Auto-Publish Guards:** Disabled by default; `--ingest-hook` enforces bounded consent (`<= 16 KiB`), DB-side `grant.conversation_key.is_some()` for `EntrySource::Hook`, secret blocking, version allowlist, kill switch, and permanent `UNSUPPORTED` (exit `5`) for `agy`.
7. **Terminal & Privacy Protection:** Zero PTY injection, zero auto-Enter, zero raw terminal logging, zero credential persistence, secret-pattern & ANSI/bidi blocking on bodies, Git diffs, and task reasons, `0700`/`0600` local SQLite & UDS permissions, and zero auto-editing of user AI CLI configs.

## Explicit Threat-Model Boundaries

- **Same-UID OS Boundary:** Local UDS `SO_PEERCRED` and `/proc/<pid>/stat` defend against PID reuse and accidental cross-pane mixing within the user session, but do not provide kernel sandbox isolation against malicious same-UID code (documented honestly as application-level isolation).
- **Provider Conversation Memory:** Revoking a grant blocks all subsequent MCP tool calls immediately, but cannot erase text already loaded into a provider's active LLM context window.
