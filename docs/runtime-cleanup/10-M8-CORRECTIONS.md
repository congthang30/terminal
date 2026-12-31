# 10 — M8 Corrective Implementation Details

## Commit `e10c3fe` — P0-01, P0-02, P1-01, P1-02, P1-04, P2-02
- **P0-01:** Added `ContextStore::revoke_all_active_grants()` in `store_grants_row.rs` and called it inside `SharedStateRuntime::set_mcp_enabled(false)` before clearing registry state.
- **P0-02:** Updated `runtime_session.last_seen_at` in both `conversations/store.rs` and `conversations/batch.rs`; added `ContextStore::reopen_verified_native_session()` in `session_ops.rs` and wired it into `session_sync_commit.rs` (never reopening `Rejected` sessions).
- **P1-01 & P1-02:** Removed the `unverified.len() == 1` heuristic from `resolve_sync_identity()` in `session_sync_commit.rs`.
- **P1-04:** Moved `is_mcp_enabled()` check inside `ipc_server` mutex in `host.rs::ensure_ipc_started()`.
- **P2-02:** Added in-TX `capture_receipt` duplicate skip in `conversations/batch.rs`.

## Commit `1102b65` — P1-03, P1-05, P1-06, P2-01, P2-05 (whitespace)
- **P1-03:** Added `ContextStore::register_grant_agent_instance()` (`AgentPermissionScope::ThreadShared`, bound to grant's `thread_id`) and wired into `host_managed.rs` and `host_pairing.rs`.
- **P1-05:** Added `mcp_enabled_workspaces: Mutex<HashSet<WorkspaceId>>` and `set_workspace_mcp_enabled()` / `is_workspace_mcp_enabled()` in `host.rs` and `host_health.rs`; updated `ContextPanelView` to isolate MCP per workspace without disturbing other workspaces.
- **P1-06:** Added `conversation_seq` and `selected_conversation_id` stale guards in `context_runtime_actions.rs`, unified reader identity with `selected_inspect_agent_id`, and cleared preview/messages on agent/conversation switches.
- **P2-01:** Added `NativeSyncReport` and `sync_workspace_native_sessions_report()` in `session_sync.rs`, wired into `context_actions_sync.rs`.
- **P2-05:** Cleaned 3 trailing whitespaces in `00-AUDIT-VALIDATION.md`.

## Commit P2-04 & M8 Docs
- **P2-04:** Added `crates/ct-context-mcp/src/schema_runtime.rs` exposing all 9 authenticated runtime tools in `build_tools_list()` so `tools/list` matches `tools/call` 1:1.
- Updated `PLAN.md` and finalized `09..12` M8 review handoff docs.
